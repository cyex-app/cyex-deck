//! Windows and overlap-add. The IMDCT is a DCT-IV and a fold: with M values
//! y of the DCT-IV, the 2M outputs of the standard are
//!   y[M/2..M], -reversed y[M/2..M], -reversed y[0..M/2], -y[0..M/2].
use crate::{dct::Dct4, simd::*, tables::RATES};
use std::{f64::consts::PI, sync::LazyLock};

pub const FRAME: usize = 1024;
const SHORT: usize = 128;
/// Where the first short window starts in the long one.
const FLAT: usize = (FRAME - SHORT) / 2;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Sequence {
    #[default]
    Long,
    Start,
    Short,
    Stop,
}

/// Rising halves of one window shape. The falling half is the mirror image.
struct Windows {
    long: Vec<f32>,
    /// The long window's half next to a short block: flat, short slope, one.
    edge: Vec<f32>,
    short: Vec<f32>,
}

impl Windows {
    fn new(slope: fn(usize) -> Vec<f64>) -> Self {
        let narrow = |v: Vec<f64>| v.into_iter().map(|x| x as f32).collect::<Vec<_>>();
        let short = narrow(slope(SHORT));
        let mut edge = vec![0.0; FLAT];
        edge.extend_from_slice(&short);
        edge.resize(FRAME, 1.0);
        Self {
            long: narrow(slope(FRAME)),
            edge,
            short,
        }
    }

    fn long(&self, edge: bool) -> &[f32] {
        if edge { &self.edge } else { &self.long }
    }
}

fn sine(m: usize) -> Vec<f64> {
    (0..m)
        .map(|n| (PI / (2 * m) as f64 * (n as f64 + 0.5)).sin())
        .collect()
}

/// Kaiser-Bessel derived window: alpha 4 for long blocks, 6 for short ones.
fn kbd(m: usize) -> Vec<f64> {
    let alpha = if m == SHORT { 6.0 } else { 4.0 };
    let bessel = |x: f64| {
        let (mut sum, mut term) = (1.0, 1.0);
        for k in 1..64 {
            let half = x / 2.0 / f64::from(k);
            term *= half * half;
            sum += term;
        }
        sum
    };
    let half = m as f64 / 2.0;
    let kaiser = |n: usize| {
        let at = (n as f64 - half) / half;
        bessel(PI * alpha * (1.0 - at * at).max(0.0).sqrt())
    };
    let total: f64 = (0..=m).map(kaiser).sum();
    let mut sum = 0.0;
    (0..m)
        .map(|n| {
            sum += kaiser(n);
            (sum / total).sqrt()
        })
        .collect()
}

/// Everything that is computed once and shared by all decoders.
pub struct Tables {
    /// n^(4/3) for every value a codeword can carry.
    pub power: Vec<f32>,
    /// Inverse quantised TNS coefficients for 3 and 4 bits, by the low 4 bits.
    pub tns: [[f32; 16]; 2],
    long: Dct4,
    short: Dct4,
    sine: Windows,
    kbd: Windows,
}

pub static TABLES: LazyLock<Tables> = LazyLock::new(|| Tables {
    power: (0..8192)
        .map(|n| f64::from(n).powf(4.0 / 3.0) as f32)
        .collect(),
    tns: [4.0, 8.0].map(|half: f64| {
        std::array::from_fn(|i| {
            // Two's complement in 4 bits.
            let c = if i < 8 { i as f64 } else { i as f64 - 16.0 };
            let step = if c < 0.0 { half + 0.5 } else { half - 0.5 };
            (c * PI / 2.0 / step).sin() as f32
        })
    }),
    // 2/N of the standard, and 16-bit full scale to 1.
    long: Dct4::new(FRAME, 1.0 / FRAME as f64 / 32768.0),
    short: Dct4::new(SHORT, 1.0 / SHORT as f64 / 32768.0),
    sine: Windows::new(sine),
    kbd: Windows::new(kbd),
});

/// Work space shared by the channels of one decoder.
pub struct Scratch {
    a: [C; FRAME / 8],
    b: [C; FRAME / 8],
    y: [f32; FRAME],
    /// Nine short slopes: eight blocks and the tail of the last one.
    blocks: [f32; 9 * SHORT],
}

impl Default for Scratch {
    fn default() -> Self {
        Self {
            a: [C::default(); FRAME / 8],
            b: [C::default(); FRAME / 8],
            y: [0.0; FRAME],
            blocks: [0.0; 9 * SHORT],
        }
    }
}

/// Finishes one block: `out` = `tail` + rising half, `tail` = falling half.
/// All slices hold M values. `fall` is given as its rising mirror image.
fn lap(y: &[f32], rise: &[f32], fall: &[f32], tail: &mut [f32], out: &mut [f32]) {
    let half = y.len() / 8;
    let y = y.as_chunks::<4>().0;
    let rise = rise.as_chunks::<4>().0;
    let fall = fall.as_chunks::<4>().0;
    let tail = tail.as_chunks_mut::<4>().0;
    let out = out.as_chunks_mut::<4>().0;
    let (
        Some((y_lo, y_hi)),
        Some((r_lo, r_hi)),
        Some((f_lo, f_hi)),
        Some((t_lo, t_hi)),
        Some((o_lo, o_hi)),
    ) = (
        y.split_at_checked(half),
        rise.split_at_checked(half),
        fall.split_at_checked(half),
        tail.split_at_mut_checked(half),
        out.split_at_mut_checked(half),
    )
    else {
        return;
    };
    let window = r_lo.iter().zip(r_hi.iter().rev());
    let tails = t_lo.iter().zip(t_hi.iter().rev());
    let outs = o_lo.iter_mut().zip(o_hi.iter_mut().rev());
    for ((y, (w_lo, w_hi)), ((t_lo, t_hi), (o_lo, o_hi))) in
        y_hi.iter().zip(window).zip(tails.zip(outs))
    {
        *o_lo = add(*t_lo, mul(*y, *w_lo));
        *o_hi = sub(*t_hi, mul(rev(*y), *w_hi));
    }
    let window = f_lo.iter().zip(f_hi.iter().rev());
    let tails = t_lo.iter_mut().zip(t_hi.iter_mut().rev());
    for ((y, (w_lo, w_hi)), (t_lo, t_hi)) in y_lo.iter().rev().zip(window).zip(tails) {
        *t_lo = neg(rev(mul(*y, *w_hi)));
        *t_hi = neg(mul(*y, rev(*w_lo)));
    }
}

impl Tables {
    fn windows(&self, kbd: bool) -> &Windows {
        if kbd { &self.kbd } else { &self.sine }
    }

    /// Spectrum to samples. `was_kbd` is the shape of the block before.
    #[allow(clippy::too_many_arguments)]
    pub fn synthesize(
        &self,
        spec: &[f32; FRAME],
        sequence: Sequence,
        kbd: bool,
        was_kbd: bool,
        work: &mut Scratch,
        overlap: &mut [f32; FRAME],
        out: &mut [f32; FRAME],
    ) {
        let (before, now) = (self.windows(was_kbd), self.windows(kbd));
        if sequence != Sequence::Short {
            self.long.run(spec, &mut work.y, &mut work.a, &mut work.b);
            let rise = before.long(sequence == Sequence::Stop);
            let fall = now.long(sequence == Sequence::Start);
            lap(&work.y, rise, fall, overlap, out);
            return;
        }
        let mut tail = [0.0; SHORT];
        let (y, _) = work.y.as_chunks_mut::<SHORT>();
        let (blocks, _) = work.blocks.as_chunks_mut::<SHORT>();
        let (Some(y), Some((last, blocks))) = (y.first_mut(), blocks.split_last_mut()) else {
            return;
        };
        let mut rise = &before.short;
        for (x, block) in spec.as_chunks::<SHORT>().0.iter().zip(blocks) {
            self.short.run(x, y, &mut work.a, &mut work.b);
            lap(y, rise, &now.short, &mut tail, block);
            rise = &now.short;
        }
        *last = tail;
        let split = work.blocks.split_at_checked(FRAME - FLAT);
        let Some((early, late)) = split else { return };
        *out = *overlap;
        for (o, b) in out.iter_mut().skip(FLAT).zip(early) {
            *o += b;
        }
        overlap.fill(0.0);
        for (o, b) in overlap.iter_mut().zip(late) {
            *o = *b;
        }
    }
}

/// The rate of an ADTS sampling frequency index.
pub fn rate(index: u8) -> Option<u32> {
    RATES.get(usize::from(index)).copied()
}
