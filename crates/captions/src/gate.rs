//! The staged speech gate (spec 10.3).
//!
//! Stage 1, digital silence: a chunk whose every sample is within `silence_max_abs`
//! of zero never reaches the VAD or the recogniser. Stage 2, the VAD decides speech
//! for everything else. Pre-roll keeps the audio just before speech was detected (the
//! VAD needs a little speech before it says so); hangover keeps feeding briefly after
//! speech stops so word endings and the endpoint rules still see audio.
//!
//! The gate never looks at player volume or mute: it only sees the capture tap.

use std::collections::VecDeque;

use crate::backend::SpeechDetector;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateConfig {
    /// Samples at or below this magnitude (in i16 units) count as digital silence.
    pub silence_max_abs: f32,
    pub preroll_samples: usize,
    pub hangover_samples: usize,
}

impl GateConfig {
    /// 2 LSB, 600 ms pre-roll, 1.2 s hangover at 16 kHz (tuned on the FLEURS dev split:
    /// 300 ms lost the first word of 4 of 20 utterances after silence, 600 ms lost 1).
    pub const DEFAULT: GateConfig = GateConfig {
        silence_max_abs: 2.0,
        preroll_samples: 9_600,
        hangover_samples: 19_200,
    };
}

/// What the gate tells the session to do with one chunk.
#[derive(Debug, PartialEq)]
pub enum GateAction {
    /// Nothing to recognise.
    Skip,
    /// Feed these samples (pre-roll first when speech just started).
    Feed(Vec<f32>),
    /// Speech (and its hangover) is over: finish the utterance.
    End,
}

/// True when every sample is digital silence. `chunk` is f32 in -1..1.
pub fn is_digital_silence(chunk: &[f32], max_abs_i16: f32) -> bool {
    let lim = max_abs_i16 / 32_768.0;
    chunk.iter().all(|s| s.abs() <= lim)
}

/// Bounded pre-roll: keeps only the newest `cap` samples.
#[derive(Debug, Default)]
pub struct PreRoll {
    buf: VecDeque<f32>,
    cap: usize,
}

impl PreRoll {
    pub fn new(cap: usize) -> Self {
        Self {
            buf: VecDeque::with_capacity(cap),
            cap,
        }
    }

    pub fn push(&mut self, chunk: &[f32]) {
        if self.cap == 0 {
            return;
        }
        let skip = chunk.len().saturating_sub(self.cap);
        for &s in &chunk[skip..] {
            if self.buf.len() == self.cap {
                self.buf.pop_front();
            }
            self.buf.push_back(s);
        }
    }

    pub fn take(&mut self) -> Vec<f32> {
        self.buf.drain(..).collect()
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    Speech,
    Hangover(usize),
}

/// Per-session gate state.
pub struct SpeechGate {
    cfg: GateConfig,
    vad: Box<dyn SpeechDetector>,
    preroll: PreRoll,
    state: State,
    /// Chunks that never reached the VAD (digital silence), for metrics.
    pub silent_chunks: u64,
    pub vad_chunks: u64,
}

impl SpeechGate {
    pub fn new(cfg: GateConfig, vad: Box<dyn SpeechDetector>) -> Self {
        Self {
            preroll: PreRoll::new(cfg.preroll_samples),
            cfg,
            vad,
            state: State::Idle,
            silent_chunks: 0,
            vad_chunks: 0,
        }
    }

    pub fn in_speech(&self) -> bool {
        self.state != State::Idle
    }

    pub fn process(&mut self, chunk: &[f32]) -> GateAction {
        let speech = if is_digital_silence(chunk, self.cfg.silence_max_abs) {
            self.silent_chunks += 1;
            // The VAD keeps a little context; a long digital silence resets it.
            if self.state == State::Idle {
                self.vad.reset();
            }
            false
        } else {
            self.vad_chunks += 1;
            self.vad.accept(chunk)
        };
        match (self.state, speech) {
            (State::Idle, false) => {
                self.preroll.push(chunk);
                GateAction::Skip
            }
            (State::Idle, true) => {
                self.preroll.push(chunk);
                self.state = State::Speech;
                GateAction::Feed(self.preroll.take())
            }
            (State::Speech | State::Hangover(_), true) => {
                self.state = State::Speech;
                GateAction::Feed(chunk.to_vec())
            }
            (State::Speech, false) => {
                self.state = State::Hangover(chunk.len());
                self.hangover_or_end(chunk)
            }
            (State::Hangover(n), false) => {
                self.state = State::Hangover(n + chunk.len());
                self.hangover_or_end(chunk)
            }
        }
    }

    fn hangover_or_end(&mut self, chunk: &[f32]) -> GateAction {
        match self.state {
            State::Hangover(n) if n > self.cfg.hangover_samples => {
                self.state = State::Idle;
                self.preroll.clear();
                self.preroll.push(chunk);
                GateAction::End
            }
            _ => GateAction::Feed(chunk.to_vec()),
        }
    }

    pub fn reset(&mut self) {
        self.state = State::Idle;
        self.preroll.clear();
        self.vad.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Says "speech" whenever the chunk's peak is above 0.1.
    struct Peak;
    impl SpeechDetector for Peak {
        fn accept(&mut self, s: &[f32]) -> bool {
            s.iter().any(|x| x.abs() > 0.1)
        }
        fn reset(&mut self) {}
    }

    fn cfg() -> GateConfig {
        GateConfig {
            silence_max_abs: 2.0,
            preroll_samples: 300,
            hangover_samples: 250,
        }
    }

    #[test]
    fn digital_silence_is_exact() {
        assert!(is_digital_silence(&[0.0; 160], 2.0));
        assert!(is_digital_silence(&[2.0 / 32_768.0, -2.0 / 32_768.0], 2.0));
        assert!(!is_digital_silence(&[0.0, 3.0 / 32_768.0], 2.0));
    }

    #[test]
    fn digital_silence_never_reaches_the_vad() {
        let mut g = SpeechGate::new(cfg(), Box::new(Peak));
        for _ in 0..50 {
            assert_eq!(g.process(&[0.0; 100]), GateAction::Skip);
        }
        assert_eq!(g.silent_chunks, 50);
        assert_eq!(g.vad_chunks, 0);
    }

    #[test]
    fn preroll_is_bounded_and_fed_first() {
        let mut g = SpeechGate::new(cfg(), Box::new(Peak));
        // 5 quiet (non-digital) chunks of 100: only the newest 300 samples are kept.
        for i in 0..5 {
            assert_eq!(g.process(&[0.001 * (i + 1) as f32; 100]), GateAction::Skip);
        }
        match g.process(&[0.5; 100]) {
            GateAction::Feed(v) => {
                assert_eq!(v.len(), 300);
                assert_eq!(v[0], 0.004);
                assert_eq!(v[299], 0.5);
            }
            a => panic!("{a:?}"),
        }
    }

    #[test]
    fn hangover_then_end() {
        let mut g = SpeechGate::new(cfg(), Box::new(Peak));
        assert!(matches!(g.process(&[0.5; 100]), GateAction::Feed(_)));
        // 100, 200 within hangover (250); 300 ends.
        assert!(matches!(g.process(&[0.01; 100]), GateAction::Feed(_)));
        assert!(matches!(g.process(&[0.01; 100]), GateAction::Feed(_)));
        assert_eq!(g.process(&[0.01; 100]), GateAction::End);
        assert!(!g.in_speech());
        assert_eq!(g.process(&[0.01; 100]), GateAction::Skip);
    }

    #[test]
    fn speech_during_hangover_continues() {
        let mut g = SpeechGate::new(cfg(), Box::new(Peak));
        g.process(&[0.5; 100]);
        g.process(&[0.01; 100]);
        g.process(&[0.01; 100]);
        assert!(matches!(g.process(&[0.5; 100]), GateAction::Feed(_)));
        assert!(matches!(g.process(&[0.01; 100]), GateAction::Feed(_)));
        assert!(matches!(g.process(&[0.01; 100]), GateAction::Feed(_)));
        assert_eq!(g.process(&[0.01; 100]), GateAction::End);
    }

    #[test]
    fn digital_silence_inside_speech_counts_as_hangover() {
        let mut g = SpeechGate::new(cfg(), Box::new(Peak));
        g.process(&[0.5; 100]);
        assert!(matches!(g.process(&[0.0; 100]), GateAction::Feed(_)));
        assert!(matches!(g.process(&[0.0; 100]), GateAction::Feed(_)));
        assert_eq!(g.process(&[0.0; 100]), GateAction::End);
    }
}
