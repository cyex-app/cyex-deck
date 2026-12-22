//! U6 The mention chime, made from its numbers: 880 Hz, 1.320 Hz after 90 ms; the level
//! rises from 0,0001 to 0,12 in 10 ms and falls back to 0,0001 at 300 ms (exponential
//! ramps, as Web Audio drew it before V1051-01); 320 ms long.

use super::RATE;

pub fn chime() -> Vec<f32> {
    let frames = (RATE as f32 * 0.32) as usize;
    let mut out = Vec::with_capacity(frames * 2);
    let mut phase = 0f32;
    for i in 0..frames {
        let t = i as f32 / RATE as f32;
        let freq = if t < 0.09 { 880.0 } else { 1320.0 };
        phase += std::f32::consts::TAU * freq / RATE as f32;
        let level = if t < 0.01 {
            0.0001 * (0.12f32 / 0.0001).powf(t / 0.01)
        } else if t < 0.3 {
            0.12 * (0.0001f32 / 0.12).powf((t - 0.01) / 0.29)
        } else {
            0.0
        };
        let s = phase.sin() * level;
        out.extend([s, s]);
    }
    out
}

/// V117-20 The live-alert chime: two separate soft notes, E5 then B5 (a rising fifth, 170 ms
/// apart), each with its own quick attack and fall, a little second harmonic for a rounder tone;
/// 560 ms long. A ping is one run on one level, so the two can't be mixed up by ear. Its
/// level is set so its RMS matches the ping's (the test pins it).
pub fn live_chime() -> Vec<f32> {
    const NOTES: [(f32, f32, f32); 2] = [(659.25, 0.0, 0.2), (987.77, 0.17, 0.39)];
    const GAIN: f32 = 0.1035;
    let frames = (RATE as f32 * 0.56) as usize;
    let mut out = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let t = i as f32 / RATE as f32;
        let mut s = 0.0;
        for (freq, start, len) in NOTES {
            let n = t - start;
            if !(0.0..len).contains(&n) {
                continue;
            }
            // 8 ms rise, then an exponential fall to near silence at the note's end.
            let level = if n < 0.008 {
                n / 0.008
            } else {
                (0.001f32).powf((n - 0.008) / (len - 0.008))
            };
            let w = std::f32::consts::TAU * freq * n;
            s += (w.sin() + 0.25 * (2.0 * w).sin()) * level;
        }
        // Fade the very last 10 ms so it ends on zero.
        let tail = ((0.56 - t) / 0.01).clamp(0.0, 1.0);
        let s = s * GAIN * tail;
        out.extend([s, s]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|s| s * s).sum::<f32>() / v.len() as f32).sqrt()
    }

    fn peak(v: &[f32]) -> f32 {
        v.iter().fold(0.0, |m, s| s.abs().max(m))
    }

    /// V117-20 Short, soft, as loud as the ping, and not the ping.
    #[test]
    fn live_chime_is_short_soft_and_matches_the_ping_level() {
        let (ping, live) = (chime(), live_chime());
        assert_ne!(ping, live);
        assert!(live.len() / 2 <= (RATE as usize * 6) / 10, "600 ms at most");
        assert!(peak(&live) <= 0.2, "soft");
        let (a, b) = (rms(&ping), rms(&live));
        assert!((a - b).abs() / a < 0.1, "ping rms {a}, live rms {b}");
        assert!(live[live.len() - 1].abs() < 0.001 && live[0].abs() < 0.001);
        eprintln!("ping: {} ms peak {} rms {}", ping.len() / 2 * 1000 / RATE as usize, peak(&ping), a);
        eprintln!("live: {} ms peak {} rms {}", live.len() / 2 * 1000 / RATE as usize, peak(&live), b);
    }

    #[test]
    fn is_320_ms_of_quiet_stereo() {
        let c = chime();
        assert_eq!(c.len(), 15_360 * 2);
        assert!(c.iter().all(|s| s.abs() <= 0.1201));
        assert!(c[0].abs() < 0.001 && c[c.len() - 1] == 0.0);
    }
}
