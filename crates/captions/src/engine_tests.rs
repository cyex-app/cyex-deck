//! E1-E9 of tests/captions/engine-tests-v1.md, over a deterministic mock backend.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::*;
use crate::backend::SpeechDetector;

#[derive(Default)]
struct Log {
    loads: u32,
    batches: Vec<usize>,
    /// Language of every stream made (RT4).
    langs: Vec<Option<String>>,
}

struct Mock(Rc<RefCell<Log>>);

#[derive(Default)]
struct MStream {
    pending: Vec<f32>,
    finished: bool,
    words: Vec<String>,
    lang: Option<String>,
}

struct Peak;
impl SpeechDetector for Peak {
    fn accept(&mut self, s: &[f32]) -> bool {
        s.iter().any(|x| x.abs() > 0.05)
    }
    fn reset(&mut self) {}
}

impl RecognitionBackend for Mock {
    type Stream = MStream;
    fn sample_rate(&self) -> u32 {
        16_000
    }
    fn new_stream(&self) -> Result<MStream, BackendError> {
        self.new_stream_for(None)
    }
    fn new_stream_for(&self, lang: Option<&str>) -> Result<MStream, BackendError> {
        self.0.borrow_mut().langs.push(lang.map(str::to_owned));
        Ok(MStream {
            lang: lang.map(str::to_owned),
            ..MStream::default()
        })
    }
    fn accept(&self, s: &mut MStream, x: &[f32]) {
        s.pending.extend_from_slice(x);
    }
    fn input_finished(&self, s: &mut MStream) {
        s.finished = true;
    }
    fn is_ready(&self, s: &MStream) -> bool {
        s.pending.len() >= 1_600 || (s.finished && !s.pending.is_empty())
    }
    fn decode(&self, streams: &mut [&mut MStream]) {
        self.0.borrow_mut().batches.push(streams.len());
        for s in streams.iter_mut() {
            let n = s.pending.len().min(1_600);
            let chunk: Vec<f32> = s.pending.drain(..n).collect();
            let mean = chunk.iter().sum::<f32>() / n as f32;
            if mean.abs() > 0.05 {
                s.words.push(format!("w{}", (mean * 100.0).round() as i32));
            }
        }
    }
    fn text(&self, s: &MStream) -> String {
        s.words.join(" ")
    }
    fn is_endpoint(&self, _: &MStream) -> bool {
        false
    }
    fn reset(&self, s: &mut MStream) {
        // Like the online backend: the stream's own options survive a reset.
        *s = MStream {
            lang: s.lang.take(),
            ..MStream::default()
        };
    }
    fn speech_detector(&self) -> Result<Box<dyn SpeechDetector>, BackendError> {
        Ok(Box::new(Peak))
    }
}

fn engine(pipeline: Pipeline) -> (Engine<Mock>, Rc<RefCell<Log>>) {
    let log = Rc::new(RefCell::new(Log::default()));
    let l = log.clone();
    let cfg = EngineConfig {
        pipeline,
        max_batch: 4,
        queue_cap: 8_000,
        max_frame: 16_000,
        idle_unload: Duration::from_secs(10),
        commit_after: 2,
        agc: false,
        tail_pad: 0,
    };
    let e = Engine::new(
        cfg,
        Box::new(move || {
            l.borrow_mut().loads += 1;
            Ok(Mock(l.clone()))
        }),
    );
    (e, log)
}

const S1: SessionId = SessionId(1);
const S2: SessionId = SessionId(2);
const G0: Generation = Generation(0);

fn tone(v: f32) -> Vec<f32> {
    vec![v; 1_600]
}

#[test]
fn no_backend_until_first_session() {
    let (mut e, log) = engine(Pipeline::Raw);
    assert!(e.step(Instant::now()).is_empty());
    assert!(!e.is_loaded());
    assert_eq!(log.borrow().loads, 0);
    e.add_session(S1, G0).unwrap();
    assert!(e.is_loaded());
    assert_eq!(log.borrow().loads, 1);
}

#[test]
fn stale_generation_rejected() {
    let (mut e, _) = engine(Pipeline::Raw);
    e.add_session(S1, Generation(5)).unwrap();
    e.add_session(S2, Generation(5)).unwrap();
    e.push(S2, Generation(5), 0.0, &tone(0.3)).unwrap();
    assert!(matches!(
        e.push(S1, Generation(4), 0.0, &tone(0.3)),
        Err(EngineError::Stale)
    ));
    assert_eq!(e.stats.stale_frames, 1);
    // A newer generation resets S1 only.
    e.push(S1, Generation(6), 0.0, &tone(0.3)).unwrap();
    let ev = e.step(Instant::now());
    assert!(
        ev.iter()
            .any(|x| x.session == S1 && x.generation == Generation(6))
    );
    assert!(
        ev.iter()
            .any(|x| x.session == S2 && x.generation == Generation(5))
    );
}

#[test]
fn sessions_are_isolated() {
    let (mut e, _) = engine(Pipeline::Raw);
    e.add_session(S1, G0).unwrap();
    e.add_session(S2, G0).unwrap();
    for i in 0..5 {
        e.push(S1, G0, f64::from(i) * 0.1, &tone(0.3)).unwrap();
        e.push(S2, G0, f64::from(i) * 0.1, &tone(0.7)).unwrap();
        for ev in e.step(Instant::now()) {
            let bad = if ev.session == S1 { "w70" } else { "w30" };
            assert!(!ev.text.contains(bad), "{ev:?}");
        }
    }
}

#[test]
fn unknown_session_rejected() {
    let (mut e, _) = engine(Pipeline::Raw);
    assert!(matches!(
        e.push(S1, G0, 0.0, &tone(0.1)),
        Err(EngineError::UnknownSession)
    ));
    assert!(matches!(e.finish(S1), Err(EngineError::UnknownSession)));
}

#[test]
fn oversized_frame_rejected() {
    let (mut e, _) = engine(Pipeline::Raw);
    e.add_session(S1, G0).unwrap();
    assert!(matches!(
        e.push(S1, G0, 0.0, &vec![0.0; 16_001]),
        Err(EngineError::FrameTooLarge)
    ));
    assert!(e.add_session(S1, G0).is_err());
}

#[test]
fn unloads_after_idle_with_zero_sessions() {
    let (mut e, log) = engine(Pipeline::Raw);
    let t0 = Instant::now();
    e.add_session(S1, G0).unwrap();
    e.remove_session(S1);
    e.step(t0);
    assert!(e.is_loaded());
    e.step(t0 + Duration::from_secs(9));
    assert!(e.is_loaded(), "unloaded before the idle timeout");
    e.step(t0 + Duration::from_secs(10));
    assert!(!e.is_loaded());
    assert_eq!(e.stats.unloads, 1);
    e.add_session(S2, G0).unwrap();
    assert_eq!(log.borrow().loads, 2);
}

#[test]
fn backlog_bounded() {
    let (mut e, _) = engine(Pipeline::Raw);
    e.add_session(S1, G0).unwrap();
    for i in 0..100 {
        e.push(S1, G0, f64::from(i) * 0.1, &tone(0.3)).unwrap();
        let (len, _) = e.backlog(S1).unwrap();
        assert!(len <= 8_000);
    }
    let (len, dropped) = e.backlog(S1).unwrap();
    assert_eq!(len, 8_000);
    assert_eq!(dropped, 160_000 - 8_000);
}

#[test]
fn batch_decode_used_for_ready_sessions() {
    let (mut e, log) = engine(Pipeline::Raw);
    for id in 1..=3 {
        e.add_session(SessionId(id), G0).unwrap();
        e.push(SessionId(id), G0, 0.0, &tone(0.2)).unwrap();
    }
    e.step(Instant::now());
    assert_eq!(log.borrow().batches, vec![3]);
}

#[test]
fn gated_silence_never_decodes() {
    let (mut e, log) = engine(Pipeline::Gated(GateConfig::DEFAULT));
    e.add_session(S1, G0).unwrap();
    for i in 0..50 {
        e.push(S1, G0, f64::from(i) * 0.1, &[0.0; 1_600]).unwrap();
        assert!(e.step(Instant::now()).is_empty());
    }
    assert!(log.borrow().batches.is_empty());
    assert_eq!(e.stats.silent_chunks, 50);
    assert_eq!(e.stats.vad_chunks, 0);
}

#[test]
fn final_on_end_of_input() {
    let (mut e, _) = engine(Pipeline::Raw);
    e.add_session(S1, G0).unwrap();
    e.push(S1, G0, 0.0, &tone(0.4)).unwrap();
    e.push(S1, G0, 0.1, &vec![0.4; 800]).unwrap();
    e.finish(S1).unwrap();
    let ev = e.step(Instant::now());
    let last = ev.last().unwrap();
    assert_eq!(last.kind, CueKind::Final);
    assert_eq!(last.text, "w40 w40");
    assert_eq!(last.cue, 0);
}

#[test]
fn finish_resets_gate_and_level() {
    let (mut e, log) = engine(Pipeline::Gated(GateConfig {
        silence_max_abs: 2.0,
        preroll_samples: 0,
        hangover_samples: 16_000,
    }));
    e.add_session(S1, G0).unwrap();
    e.push(S1, G0, 0.0, &tone(0.4)).unwrap();
    e.finish(S1).unwrap();
    e.step(Instant::now());
    let before = log.borrow().batches.len();
    e.push(S1, G0, 0.1, &tone(0.01)).unwrap();
    e.step(Instant::now());
    assert_eq!(
        log.borrow().batches.len(),
        before,
        "non-speech after finish was decoded"
    );
}

/// RT4 (pass 4): the session's language reaches every stream it gets: the first one, the fresh
/// one after an utterance ends (gate), after a reset, and after a generation bump.
#[test]
fn rt4_language_reaches_every_stream() {
    let (mut e, log) = engine(Pipeline::Gated(GateConfig {
        silence_max_abs: 2.0,
        preroll_samples: 0,
        hangover_samples: 1_600,
    }));
    e.add_session_in(S1, G0, Some("es")).unwrap();
    e.add_session(S2, G0).unwrap();
    let mut t = 0.0;
    // Speech, then a long pause: the gate ends the utterance and a fresh stream is made.
    for v in [0.3, 0.3, 0.3, 0.01, 0.01, 0.01, 0.01] {
        e.push(S1, G0, t, &tone(v)).unwrap();
        t += 0.1;
        e.step(Instant::now());
    }
    // New timeline for S1.
    e.push(S1, Generation(1), t, &tone(0.3)).unwrap();
    e.step(Instant::now());
    let langs = log.borrow().langs.clone();
    let es = langs.iter().filter(|l| l.as_deref() == Some("es")).count();
    let none = langs.iter().filter(|l| l.is_none()).count();
    assert!(es >= 3, "first, after the end, after the bump: {langs:?}");
    assert_eq!(none, 1, "S2 has no language: {langs:?}");
}
