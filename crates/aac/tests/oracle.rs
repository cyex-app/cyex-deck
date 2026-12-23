//! Compares whole files with ffmpeg. `tests/make-samples.sh <folder>` writes
//! pairs of `name.aac` (ADTS) and `name.f32` (ffmpeg's output, two channels,
//! little endian). Then:
//!
//!   LENS_AAC_SAMPLES=<folder> cargo test --release --test oracle -- --ignored --nocapture
//!
//! Pass: RMS error <= 1/32768 and largest error <= 1/8192 of full scale after
//! aligning. Files with noise substitution (`pns` in the name) carry random
//! values, so there each third of an octave must have the same power within
//! 1 dB, per second and side, as far as it is above -70 dBFS.
//!
//! Known difference, shown but not counted: `tools-is-mask2`. When the mask
//! says "all bands" (2) without sending flags, the standard leaves the phase
//! of intensity bands alone, as faad2 does. ffmpeg flips it.
use cyex_aac::Decoder;
use std::{f64::consts::PI, fs, path::Path, time::Instant};

const RMS: f64 = 1.0 / 32768.0;
const PEAK: f64 = 1.0 / 8192.0;
/// ffmpeg may start up to two blocks earlier or later than we do.
const LAG: usize = 2048;

struct Decoded {
    samples: Vec<f32>,
    rate: u32,
    micros: f64,
}

fn decode(data: &[u8]) -> Decoded {
    let mut decoder = Decoder::new();
    let (mut samples, mut out, mut rate) = (Vec::new(), Vec::new(), 0);
    let (mut rest, mut frames, mut micros) = (data, 0, 0.0);
    let mut pts = 0;
    while rest.len() >= 7 {
        // One ADTS frame at a time, as the demuxer sends them.
        let size =
            usize::from(rest[3] & 3) << 11 | usize::from(rest[4]) << 3 | usize::from(rest[5] >> 5);
        assert!(size > 7 && size <= rest.len(), "sample file is cut");
        let (frame, next) = rest.split_at(size);
        let start = Instant::now();
        decoder.push(frame, pts, &mut out).unwrap();
        micros += start.elapsed().as_secs_f64() * 1e6;
        for block in out.drain(..) {
            assert_eq!(block.pts, pts);
            pts += 92_160_000 / i64::from(block.rate);
            rate = block.rate;
            samples.extend_from_slice(&block.samples);
            decoder.recycle(block.samples);
        }
        frames += 1;
        rest = next;
    }
    assert_eq!(decoder.errors(), 0, "a whole file has no damaged frame");
    Decoded {
        samples,
        rate,
        micros: micros / f64::from(frames),
    }
}

fn error(ours: &[f32], theirs: &[f32]) -> (f64, f64) {
    let (mut sum, mut peak) = (0.0, 0.0_f64);
    let mut count = 0_u32;
    for (a, b) in ours.iter().zip(theirs) {
        let d = f64::from(a - b).abs();
        sum += d * d;
        peak = peak.max(d);
        count += 1;
    }
    ((sum / f64::from(count.max(1))).sqrt(), peak)
}

/// Both sides cut to the same start. The usual offsets come first, and the
/// search over all of them runs on a part from the middle.
fn align<'a>(ours: &'a [f32], theirs: &'a [f32]) -> (&'a [f32], &'a [f32], i64) {
    let cut = |lag: i64| {
        let skip = 2 * lag.unsigned_abs() as usize;
        if lag >= 0 {
            (&ours[skip.min(ours.len())..], theirs)
        } else {
            (ours, &theirs[skip.min(theirs.len())..])
        }
    };
    let part = |lag: i64| {
        let (a, b) = cut(lag);
        let n = a.len().min(b.len());
        let range = n / 3 / 2 * 2..(n / 3 / 2 * 2 + 32768).min(n);
        error(&a[range.clone()], &b[range]).0
    };
    let lags = [0, 1024, -1024, 2048, -2048].into_iter();
    let near = lags
        .map(|l| (part(l), l))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let mut best = near.unwrap();
    if best.0 > 10.0 * RMS {
        for lag in -(LAG as i64)..=LAG as i64 {
            let score = part(lag);
            if score < best.0 {
                best = (score, lag);
            }
        }
    }
    let (a, b) = cut(best.1);
    (a, b, best.1)
}

/// Power by third of an octave of one side of one second, in dBFS.
fn bands(samples: impl Iterator<Item = f32>, rate: u32) -> Vec<f64> {
    const N: usize = 2048;
    let x: Vec<f64> = samples.map(f64::from).collect();
    let mut power = vec![0.0; N / 2];
    let mut windows = 0.0;
    for block in x.windows(N).step_by(N / 2) {
        let mut z: Vec<(f64, f64)> = (block.iter().enumerate())
            .map(|(n, x)| {
                (
                    x * (0.5 - 0.5 * (2.0 * PI * n as f64 / N as f64).cos()),
                    0.0,
                )
            })
            .collect();
        fft(&mut z);
        for (p, (r, i)) in power.iter_mut().zip(&z) {
            *p += (r * r + i * i) * 2.0 / (N * N) as f64 / 0.375;
        }
        windows += 1.0;
    }
    let mut out = vec![];
    let mut low = 200.0;
    while low < f64::from(rate) / 2.0 {
        let high = low * 2f64.powf(1.0 / 3.0);
        let bin = |f: f64| ((f * N as f64 / f64::from(rate)) as usize).min(N / 2);
        let sum: f64 = power[bin(low)..bin(high)].iter().sum();
        out.push(10.0 * (sum / f64::max(windows, 1.0) + 1e-20).log10());
        low = high;
    }
    out
}

/// Plain recursive radix-2 FFT.
fn fft(z: &mut [(f64, f64)]) {
    let n = z.len();
    if n < 2 {
        return;
    }
    let mut even: Vec<_> = z.iter().step_by(2).copied().collect();
    let mut odd: Vec<_> = z.iter().skip(1).step_by(2).copied().collect();
    fft(&mut even);
    fft(&mut odd);
    for k in 0..n / 2 {
        let (s, c) = (-2.0 * PI * k as f64 / n as f64).sin_cos();
        let (r, i) = odd[k];
        let t = (r * c - i * s, r * s + i * c);
        z[k] = (even[k].0 + t.0, even[k].1 + t.1);
        z[k + n / 2] = (even[k].0 - t.0, even[k].1 - t.1);
    }
}

fn compare(path: &Path) -> Result<String, String> {
    let name = path.file_stem().unwrap().to_string_lossy().into_owned();
    let ours = decode(&fs::read(path).unwrap());
    let theirs: Vec<f32> = fs::read(path.with_extension("f32"))
        .map_err(|e| format!("{name}: no .f32 file: {e}"))?
        .as_chunks()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    let missing = ours.samples.len().abs_diff(theirs.len()) / 2;
    if missing > LAG {
        return Err(format!("{name}: lengths differ by {missing} samples"));
    }
    if name.contains("pns") {
        let second = 2 * ours.rate as usize;
        let mut worst = 0.0_f64;
        let (a, b, _) = align(&ours.samples, &theirs);
        for (a, b) in a.chunks_exact(second).zip(b.chunks_exact(second)) {
            for side in 0..2 {
                let ours_db = bands(a.iter().skip(side).step_by(2).copied(), ours.rate);
                let theirs_db = bands(b.iter().skip(side).step_by(2).copied(), ours.rate);
                for (x, y) in ours_db.iter().zip(&theirs_db) {
                    if x.max(*y) > -70.0 {
                        worst = worst.max((x - y).abs());
                    }
                }
            }
        }
        let line = format!("{name}: worst band {worst:.2} dB, {:.2} us", ours.micros);
        return if worst <= 1.0 { Ok(line) } else { Err(line) };
    }
    let (a, b, lag) = align(&ours.samples, &theirs);
    let (rms, peak) = error(a, b);
    let line = format!(
        "{name}: lag {lag}, RMS {:.3} and peak {:.3} of the limit, {:.2} us per frame",
        rms / RMS,
        peak / PEAK,
        ours.micros
    );
    if rms <= RMS && peak <= PEAK {
        Ok(line)
    } else {
        Err(line)
    }
}

#[test]
#[ignore = "needs LENS_AAC_SAMPLES, see make-samples.sh"]
fn matches_ffmpeg() {
    let folder = std::env::var("LENS_AAC_SAMPLES").expect("LENS_AAC_SAMPLES");
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "aac"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no .aac files");
    let mut failed = 0;
    for file in &files {
        match compare(file) {
            Ok(line) => println!("ok    {line}"),
            Err(line) if line.starts_with("tools-is-mask2") => println!("KNOWN {line}"),
            Err(line) => {
                println!("WRONG {line}");
                failed += 1;
            }
        }
    }
    assert_eq!(failed, 0, "of {} files", files.len());
}
