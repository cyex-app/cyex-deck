//! Deterministic DSP and synthetic signals for fixtures (benchmark-v1.md 2.4). Frozen:
//! changing any number here changes fixture hashes and needs a new suite version.

use std::f32::consts::PI;

pub const SR: f32 = 16_000.0;

/// xorshift64* PRNG.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform in [-1, 1).
    pub fn bi(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

/// RBJ biquad.
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    fn from(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    pub fn lowpass(f: f32, q: f32) -> Self {
        let w = 2.0 * PI * f / SR;
        let (c, a) = (w.cos(), w.sin() / (2.0 * q));
        Self::from(
            (1.0 - c) / 2.0,
            1.0 - c,
            (1.0 - c) / 2.0,
            1.0 + a,
            -2.0 * c,
            1.0 - a,
        )
    }

    pub fn highpass(f: f32, q: f32) -> Self {
        let w = 2.0 * PI * f / SR;
        let (c, a) = (w.cos(), w.sin() / (2.0 * q));
        Self::from(
            (1.0 + c) / 2.0,
            -(1.0 + c),
            (1.0 + c) / 2.0,
            1.0 + a,
            -2.0 * c,
            1.0 - a,
        )
    }

    pub fn bandpass(f: f32, q: f32) -> Self {
        let w = 2.0 * PI * f / SR;
        let (c, a) = (w.cos(), w.sin() / (2.0 * q));
        Self::from(a, 0.0, -a, 1.0 + a, -2.0 * c, 1.0 - a)
    }

    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }

    pub fn apply(&mut self, v: &mut [f32]) {
        for s in v {
            *s = self.run(*s);
        }
    }
}

pub fn db(g: f32) -> f32 {
    10f32.powf(g / 20.0)
}

pub fn gain(v: &mut [f32], g_db: f32) {
    let g = db(g_db);
    for s in v {
        *s *= g;
    }
}

pub fn peak(v: &[f32]) -> f32 {
    v.iter().fold(0.0, |m, s| m.max(s.abs()))
}

/// Level (dBFS) of each 10 ms frame.
pub fn frame_db(v: &[f32]) -> Vec<f32> {
    v.chunks(160)
        .map(|f| {
            let ms = f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32;
            10.0 * ms.max(1e-20).log10()
        })
        .collect()
}

/// RMS over 10 ms frames above -45 dBFS (all frames if none are).
pub fn active_rms(v: &[f32]) -> f32 {
    let lv = frame_db(v);
    let (mut sum, mut n) = (0f64, 0usize);
    for (f, l) in v.chunks(160).zip(&lv) {
        if *l > -45.0 {
            sum += f.iter().map(|s| f64::from(s * s)).sum::<f64>();
            n += f.len();
        }
    }
    if n == 0 {
        let all = v.iter().map(|s| f64::from(s * s)).sum::<f64>();
        return (all / v.len().max(1) as f64).sqrt() as f32;
    }
    (sum / n as f64).sqrt() as f32
}

pub fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|s| f64::from(s * s)).sum::<f64>() / v.len().max(1) as f64).sqrt() as f32
}

/// Speech onset/offset (s): first/last 10 ms frame within 30 dB of the loudest frame
/// (and above -90 dBFS, so digital silence has none).
pub fn speech_bounds(v: &[f32]) -> Option<(f64, f64)> {
    let lv = frame_db(v);
    let top = lv.iter().copied().fold(f32::MIN, f32::max);
    if top <= -90.0 {
        return None;
    }
    let th = top - 30.0;
    let first = lv.iter().position(|l| *l > th)?;
    let last = lv.iter().rposition(|l| *l > th)?;
    Some((
        first as f64 * 0.01,
        ((last + 1) as f64 * 0.01).min(v.len() as f64 / 16_000.0),
    ))
}

/// Adds `noise` (looped) under `speech` so that speech active RMS / noise RMS = `snr` dB.
pub fn mix_at_snr(speech: &[f32], noise: &[f32], snr: f32) -> Vec<f32> {
    let s = active_rms(speech);
    let n = rms(noise).max(1e-9);
    let g = s / (n * db(snr));
    speech
        .iter()
        .enumerate()
        .map(|(i, x)| x + noise[i % noise.len()] * g)
        .collect()
}

pub fn soft_clip(v: &mut [f32], drive: f32) {
    let norm = drive.tanh();
    for s in v {
        *s = (*s * drive).tanh() / norm;
    }
}

pub fn white(seed: u64, n: usize) -> Vec<f32> {
    let mut r = Rng::new(seed);
    (0..n).map(|_| r.bi()).collect()
}

fn add(out: &mut [f32], at: usize, v: &[f32]) {
    for (i, s) in v.iter().enumerate() {
        if let Some(o) = out.get_mut(at + i) {
            *o += s;
        }
    }
}

fn normalize_rms(v: &mut [f32], target_db: f32) {
    let r = rms(v).max(1e-9);
    let g = db(target_db) / r;
    for s in v.iter_mut() {
        *s *= g;
    }
}

/// 120 BPM, I-V-vi-IV in C: 3 voices (sine + 2 harmonics, ADSR), bass, kick, hi-hat.
pub fn music(seed: u64, secs: f32) -> Vec<f32> {
    let n = (secs * SR) as usize;
    let mut out = vec![0.0f32; n];
    let mut r = Rng::new(seed);
    let chords: [[f32; 3]; 4] = [
        [261.63, 329.63, 392.00],
        [196.00, 246.94, 293.66],
        [220.00, 261.63, 329.63],
        [174.61, 220.00, 261.63],
    ];
    let bar = (2.0 * SR) as usize;
    let beat = (0.5 * SR) as usize;
    let mut t0 = 0;
    let mut k = 0;
    while t0 < n {
        let ch = chords[k % 4];
        let len = bar.min(n - t0);
        let mut seg = vec![0.0f32; len];
        for (i, s) in seg.iter_mut().enumerate() {
            let t = i as f32 / SR;
            let env = (t / 0.02).min(1.0) * (-(t * 1.2)).exp().max(0.35);
            let mut v = 0.0;
            for f in ch {
                for (h, a) in [(1.0, 1.0), (2.0, 0.35), (3.0, 0.15)] {
                    v += a * (2.0 * PI * f * h * t).sin();
                }
            }
            v += 0.8 * (2.0 * PI * ch[0] / 2.0 * t).sin();
            *s = v * env * 0.12;
        }
        add(&mut out, t0, &seg);
        t0 += bar;
        k += 1;
    }
    let mut hat = Biquad::highpass(6_000.0, 0.707);
    let mut b = 0;
    while b < n {
        let kick: Vec<f32> = (0..(0.25 * SR) as usize)
            .map(|i| {
                let t = i as f32 / SR;
                (2.0 * PI * (60.0 + 60.0 * (-t * 30.0).exp()) * t).sin() * (-t * 12.0).exp() * 0.6
            })
            .collect();
        add(&mut out, b, &kick);
        for off in [0, beat / 2] {
            let h: Vec<f32> = (0..(0.04 * SR) as usize)
                .map(|i| hat.run(r.bi()) * (-(i as f32) / (0.01 * SR)).exp() * 0.25)
                .collect();
            add(&mut out, b + off, &h);
        }
        b += beat;
    }
    normalize_rms(&mut out, -20.0);
    out
}

/// Game bed: rumble, explosions every 1.7-3.1 s, laser chirps, 80 Hz engine hum.
pub fn game(seed: u64, secs: f32) -> Vec<f32> {
    let n = (secs * SR) as usize;
    let mut r = Rng::new(seed);
    let mut lp = Biquad::lowpass(200.0, 0.707);
    let mut out: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / SR;
            let hum = ((2.0 * PI * 80.0 * t) % (2.0 * PI)) / PI - 1.0;
            lp.run(r.bi()) * 0.6 + hum * 0.05 * (1.0 + 0.3 * (2.0 * PI * 0.5 * t).sin())
        })
        .collect();
    let mut t = r.range(0.5, 1.5);
    while t < secs {
        let at = (t * SR) as usize;
        let mut boom_lp = Biquad::lowpass(r.range(300.0, 900.0), 0.707);
        let boom: Vec<f32> = (0..(1.2 * SR) as usize)
            .map(|i| boom_lp.run(r.bi()) * (-(i as f32) / (0.25 * SR)).exp() * 1.5)
            .collect();
        add(&mut out, at, &boom);
        if r.unit() < 0.6 {
            let la = at + (r.range(0.2, 0.9) * SR) as usize;
            let len = (0.15 * SR) as usize;
            let mut ph = 0.0f32;
            let laser: Vec<f32> = (0..len)
                .map(|i| {
                    let f = 2_000.0 - 1_700.0 * i as f32 / len as f32;
                    ph += 2.0 * PI * f / SR;
                    ph.sin() * 0.3
                })
                .collect();
            add(&mut out, la, &laser);
        }
        t += r.range(1.7, 3.1);
    }
    normalize_rms(&mut out, -20.0);
    out
}

/// Typing bursts of 3 ms band-passed clicks (80-250 ms apart) and mouse double clicks.
pub fn keyboard(seed: u64, secs: f32) -> Vec<f32> {
    let n = (secs * SR) as usize;
    let mut out = vec![0.0f32; n];
    let mut r = Rng::new(seed);
    let mut t = 0.3f32;
    while t < secs {
        let keys = 3 + (r.unit() * 12.0) as usize;
        for _ in 0..keys {
            let mut bp = Biquad::bandpass(r.range(2_000.0, 4_000.0), 2.0);
            let amp = r.range(0.3, 0.8);
            let click: Vec<f32> = (0..48)
                .map(|i| bp.run(r.bi()) * amp * (-(i as f32) / 12.0).exp())
                .collect();
            add(&mut out, (t * SR) as usize, &click);
            t += r.range(0.08, 0.25);
        }
        if r.unit() < 0.4 {
            for d in [0.0, 0.09] {
                let mut bp = Biquad::bandpass(1_200.0, 3.0);
                let c: Vec<f32> = (0..64)
                    .map(|i| bp.run(r.bi()) * 0.7 * (-(i as f32) / 16.0).exp())
                    .collect();
                add(&mut out, ((t + d) * SR) as usize, &c);
            }
        }
        t += r.range(0.6, 2.5);
    }
    normalize_rms(&mut out, -30.0);
    out
}

/// Two-tone chimes, whooshes and coin blips every 3-8 s.
pub fn notifications(seed: u64, secs: f32) -> Vec<f32> {
    let n = (secs * SR) as usize;
    let mut out = vec![0.0f32; n];
    let mut r = Rng::new(seed);
    let mut t = 0.5f32;
    while t < secs {
        let at = (t * SR) as usize;
        match (r.unit() * 3.0) as u32 {
            0 => {
                for (k, f) in [880.0f32, 1_320.0].into_iter().enumerate() {
                    let c: Vec<f32> = (0..(0.3 * SR) as usize)
                        .map(|i| {
                            let tt = i as f32 / SR;
                            (2.0 * PI * f * tt).sin() * (-tt * 10.0).exp() * 0.4
                        })
                        .collect();
                    add(&mut out, at + k * (0.12 * SR) as usize, &c);
                }
            }
            1 => {
                let len = (0.5 * SR) as usize;
                let mut bp = Biquad::bandpass(800.0, 0.8);
                let w: Vec<f32> = (0..len)
                    .map(|i| {
                        let x = i as f32 / len as f32;
                        bp.run(r.bi()) * (PI * x).sin() * 0.8
                    })
                    .collect();
                add(&mut out, at, &w);
            }
            _ => {
                for (k, f) in [987.77f32, 1_318.51].into_iter().enumerate() {
                    let c: Vec<f32> = (0..(0.08 * SR) as usize)
                        .map(|i| {
                            let tt = i as f32 / SR;
                            let sq = if (2.0 * PI * f * tt).sin() >= 0.0 {
                                1.0
                            } else {
                                -1.0
                            };
                            sq * 0.2 * (-tt * 20.0).exp()
                        })
                        .collect();
                    add(&mut out, at + k * (0.08 * SR) as usize, &c);
                }
            }
        }
        t += r.range(3.0, 8.0);
    }
    normalize_rms(&mut out, -24.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snr_mix_hits_target() {
        let speech: Vec<f32> = (0..32_000).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect();
        let noise = white(7, 32_000);
        let mixed = mix_at_snr(&speech, &noise, 10.0);
        let added: Vec<f32> = mixed.iter().zip(&speech).map(|(m, s)| m - s).collect();
        let snr = 20.0 * (active_rms(&speech) / rms(&added)).log10();
        assert!((snr - 10.0).abs() < 0.01, "{snr}");
    }

    #[test]
    fn synth_is_deterministic() {
        assert_eq!(music(11, 3.0), music(11, 3.0));
        assert_ne!(game(9, 3.0), game(10, 3.0));
        assert_eq!(keyboard(13, 3.0), keyboard(13, 3.0));
        assert_eq!(notifications(14, 9.0), notifications(14, 9.0));
    }
}
