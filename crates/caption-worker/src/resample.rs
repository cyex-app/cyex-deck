//! 16 kHz mono from decoded stereo: the page's resampler (`ui/src/features/captions/resample.ts`)
//! in Rust, so both ways into the recogniser sound the same to it.

/// The recogniser's rate.
pub const OUT_RATE: u32 = 16_000;
const PHASES: usize = 256;
/// Stopband attenuation of the anti-alias filter, dB.
const ATTENUATION: f64 = 70.0;

fn bessel0(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..50 {
        term *= (x / (2.0 * f64::from(k))).powi(2);
        sum += term;
        if term < 1e-12 * sum {
            break;
        }
    }
    sum
}

/// Anti-aliased conversion to 16 kHz (Kaiser-windowed sinc, polyphase). Streams: the output does
/// not depend on how the input is split.
pub struct Resampler {
    rate: u32,
    half: usize,
    table: Vec<f32>,
    buf: Vec<f32>,
    /// Position of the next output sample in `buf`, in 1/16.000 input samples.
    t: u64,
}

impl Resampler {
    pub fn new(rate: u32) -> Self {
        let rate = rate.max(1);
        let ratio = (f64::from(rate) / f64::from(OUT_RATE)).max(1.0);
        // Pass to 7 kHz, stop from 9 kHz.
        let (cutoff, transition) = (0.5 / ratio, 0.125 / ratio);
        let taps = ((ATTENUATION - 7.95) / (2.285 * 2.0 * std::f64::consts::PI * transition)).ceil();
        let half = ((taps / 2.0).ceil() as usize).max(2);
        let beta = 0.1102 * (ATTENUATION - 8.7);
        let (width, norm) = (2 * half, bessel0(beta));
        let mut table = Vec::with_capacity((PHASES + 1) * width);
        for p in 0..=PHASES {
            let frac = p as f64 / PHASES as f64;
            let row: Vec<f64> = (0..width)
                .map(|j| {
                    // Tap j weighs input sample (i0 - half + 1 + j) for an output at i0 + frac.
                    let x = j as f64 - half as f64 + 1.0 - frac;
                    let a = std::f64::consts::PI * 2.0 * cutoff * x;
                    let sinc = if a == 0.0 { 1.0 } else { a.sin() / a };
                    let r = x / half as f64;
                    let win = if r.abs() >= 1.0 { 0.0 } else { bessel0(beta * (1.0 - r * r).sqrt()) / norm };
                    2.0 * cutoff * sinc * win
                })
                .collect();
            // Unity gain at DC for every phase.
            let sum: f64 = row.iter().sum();
            table.extend(row.iter().map(|h| (h / sum) as f32));
        }
        // Zeros before the first sample, which sits at index `half`.
        Self { rate, half, table, buf: vec![0.0; half], t: half as u64 * u64::from(OUT_RATE) }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Adds mono samples at the input rate, appends what is ready to `out`.
    pub fn push(&mut self, input: impl Iterator<Item = f32>, out: &mut Vec<i16>) {
        self.buf.extend(input);
        let (out_rate, width) = (u64::from(OUT_RATE), 2 * self.half);
        loop {
            let i0 = (self.t / out_rate) as usize;
            if i0 + self.half >= self.buf.len() {
                break;
            }
            let pos = (self.t % out_rate) as f32 / out_rate as f32 * PHASES as f32;
            let (p, mix) = (pos as usize, pos.fract());
            let window = &self.buf[i0 + 1 - self.half..][..width];
            let (a, b) = (&self.table[p * width..][..width], &self.table[(p + 1).min(PHASES) * width..][..width]);
            let acc: f32 = window.iter().zip(a.iter().zip(b)).map(|(s, (a, b))| s * (a + mix * (b - a))).sum();
            out.push(pcm16(acc));
            self.t += u64::from(self.rate);
        }
        // Only the history the next outputs need stays.
        let drop = ((self.t / out_rate) as usize + 1).saturating_sub(self.half).min(self.buf.len());
        self.buf.drain(..drop);
        self.t -= drop as u64 * out_rate;
    }
}

/// -1..1 to signed 16-bit, clamped; NaN is 0 (`as` does both).
fn pcm16(x: f32) -> i16 {
    (x * 32_767.0).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| (0.5 * (std::f64::consts::TAU * hz * i as f64 / f64::from(rate)).sin()) as f32).collect()
    }

    fn run(rate: u32, input: &[f32], block: usize) -> Vec<i16> {
        let (mut r, mut out) = (Resampler::new(rate), Vec::new());
        for c in input.chunks(block) {
            r.push(c.iter().copied(), &mut out);
        }
        out
    }

    #[test]
    fn the_result_does_not_depend_on_the_split() {
        for rate in [48_000, 44_100, 22_050, 16_000] {
            let x = tone(rate, 440.0, rate as usize);
            let whole = run(rate, &x, x.len());
            assert_eq!(whole, run(rate, &x, 1_024), "{rate}");
            assert_eq!(whole, run(rate, &x, 77), "{rate}");
            assert!((15_900..=16_000).contains(&whole.len()), "{rate}: {}", whole.len());
        }
    }

    // A sample comes out at its own time: 440 Hz stays in phase.
    #[test]
    fn speech_band_passes_in_place_and_the_rest_is_gone() {
        let rms = |x: &[i16]| (x.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
        for rate in [48_000u32, 44_100] {
            let got = run(rate, &tone(rate, 440.0, rate as usize), 1_024);
            for (i, s) in got.iter().enumerate().skip(200) {
                let want = 0.5 * (std::f64::consts::TAU * 440.0 * i as f64 / 16_000.0).sin() * 32_767.0;
                assert!((f64::from(*s) - want).abs() < 40.0, "{rate} sample {i}: {s} for {want:.0}");
            }
            // 10 kHz would fold to 6 kHz.
            assert!(rms(&run(rate, &tone(rate, 10_000.0, rate as usize), 1_024)[200..]) < 10.0);
        }
    }
}
