//! Level normaliser (part of the AudioPreprocessor, spec 9). Stream audio arrives at
//! whatever level the broadcaster mixed; some models lose quiet speech entirely. The
//! normaliser raises speech towards -23 dBFS (never lowers it), at most +30 dB, with the
//! gain moving at most 3 dB per chunk so it never pumps. Digital silence passes
//! untouched so the silence gate still recognises it. It runs only on the capture copy:
//! playback volume is never affected.

use crate::gate::is_digital_silence;

const TARGET: f32 = 0.070_8; // -23 dBFS
const MAX_GAIN: f32 = 31.62; // +30 dB
const FLOOR: f32 = 0.000_178; // -75 dBFS: below this the level estimate is not updated
const STEP: f32 = 1.412_5; // 3 dB per chunk

#[derive(Debug, Clone)]
pub struct Agc {
    level: Option<f32>,
    gain: f32,
    /// Last gain applied (for tests and metrics).
    pub last_gain: f32,
}

impl Default for Agc {
    fn default() -> Self {
        Self {
            level: None,
            gain: 1.0,
            last_gain: 1.0,
        }
    }
}

fn rms(v: &[f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
}

fn limit(v: f32) -> f32 {
    let a = v.abs();
    if a <= 0.9 {
        v
    } else {
        v.signum() * (0.9 + 0.1 * ((a - 0.9) / 0.1).tanh())
    }
}

impl Agc {
    /// Processes one chunk in place.
    pub fn process(&mut self, chunk: &mut [f32], silence_max_abs: f32) {
        if is_digital_silence(chunk, silence_max_abs) {
            return;
        }
        let r = rms(chunk);
        if r > FLOOR {
            self.level = Some(match self.level {
                None => r,
                Some(l) if r > l => l + 0.5 * (r - l),
                // Only speech-like chunks (within 26 dB of the level) pull it down, so
                // pauses between words do not make the noise floor loud.
                Some(l) if r > l * 0.05 => l + 0.15 * (r - l),
                Some(l) => l,
            });
        }
        let want = self.level.map_or(1.0, |l| (TARGET / l).clamp(1.0, MAX_GAIN));
        let next = want.clamp(self.gain / STEP, self.gain * STEP);
        let (g0, g1) = (self.gain, next);
        let n = chunk.len().max(1) as f32;
        for (i, s) in chunk.iter_mut().enumerate() {
            let g = g0 + (g1 - g0) * (i as f32 + 1.0) / n;
            *s = limit(*s * g);
        }
        self.gain = next;
        self.last_gain = next;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(x: f32) -> f32 {
        20.0 * x.max(1e-12).log10()
    }

    fn sine(level_db: f32, n: usize, phase0: usize) -> Vec<f32> {
        let a = 10f32.powf(level_db / 20.0) * std::f32::consts::SQRT_2;
        (0..n).map(|i| a * ((i + phase0) as f32 * 0.07).sin()).collect()
    }

    #[test]
    fn digital_silence_untouched() {
        let mut a = Agc::default();
        let mut c = vec![0.0f32; 1_600];
        c[3] = 2.0 / 32_768.0;
        let orig = c.clone();
        a.process(&mut c, 2.0);
        assert_eq!(c, orig);
    }

    #[test]
    fn quiet_speech_is_raised() {
        let mut a = Agc::default();
        let mut out = 0.0;
        for k in 0..20 {
            let mut c = sine(-50.0, 1_600, k * 1_600);
            a.process(&mut c, 2.0);
            out = db(rms(&c));
        }
        assert!((out + 23.0).abs() <= 3.0, "{out}");
    }

    #[test]
    fn gain_is_capped() {
        let mut a = Agc::default();
        for k in 0..100 {
            let mut c = sine(-80.0, 1_600, k * 1_600);
            a.process(&mut c, 0.0);
            assert!(a.last_gain <= MAX_GAIN + 1e-3);
        }
    }

    #[test]
    fn loud_is_not_raised_and_never_clips() {
        let mut a = Agc::default();
        for _ in 0..30 {
            let mut c: Vec<f32> = (0..1_600)
                .map(|i| if (i / 40) % 2 == 0 { 1.0 } else { -1.0 })
                .collect();
            a.process(&mut c, 2.0);
            assert!(c.iter().all(|x| x.abs() <= 1.0));
            assert!(a.last_gain <= 1.0 + 1e-6);
        }
    }

    #[test]
    fn drop_is_followed_without_pumping() {
        let mut a = Agc::default();
        let mut prev = 1.0f32;
        let mut k = 0;
        for _ in 0..30 {
            let mut c = sine(-20.0, 1_600, k);
            k += 1_600;
            a.process(&mut c, 2.0);
            assert!(db(a.last_gain / prev).abs() <= 6.0);
            prev = a.last_gain;
        }
        let mut out = 0.0;
        for _ in 0..30 {
            let mut c = sine(-40.0, 1_600, k);
            k += 1_600;
            a.process(&mut c, 2.0);
            assert!(db(a.last_gain / prev).abs() <= 6.0);
            prev = a.last_gain;
            out = db(rms(&c));
        }
        assert!((out + 23.0).abs() <= 4.0, "{out}");
    }
}
