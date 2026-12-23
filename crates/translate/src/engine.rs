//! The model: six encoder layers over the source, then two decoder layers per output token,
//! always taking the most likely one.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::Error;
use crate::kernel::{Cpu, Kernel};
use crate::math::{add, affine, attend, largest, normalize, relu};
use crate::pack::{D, Fc, Feed, POSITIONS, Pack, WORDS};
use crate::tokens::{END, Index, UNKNOWN, join};

/// The longest text the engine takes, in bytes.
pub const MAX_TEXT_BYTES: usize = 4088;
/// The most tokens in a translation.
pub const MAX_TOKENS: usize = 128;
const DECODER_SCALE: f32 = 0.420_448_2;

/// Bounds for one text.
#[derive(Debug, Clone, Copy)]
pub struct Limits<'a> {
    /// Gives up after this many tokens. Never more than [`MAX_TOKENS`], nor than twice the
    /// source's tokens and twelve.
    pub max_tokens: usize,
    /// Stops at the next step once this is true: an encoder layer or an output token.
    pub cancel: Option<&'a AtomicBool>,
}

impl Default for Limits<'_> {
    fn default() -> Self {
        Self {
            max_tokens: MAX_TOKENS,
            cancel: None,
        }
    }
}

impl Limits<'_> {
    fn check(&self) -> Result<(), Error> {
        match self.cancel {
            Some(c) if c.load(Ordering::Relaxed) => Err(Error::Cancelled),
            _ => Ok(()),
        }
    }
}

/// Rows of numbers in between, kept from one text to the next.
#[derive(Default)]
struct Buffers {
    x: Vec<f32>,
    residual: Vec<f32>,
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    mixed: Vec<f32>,
    wide: Vec<f32>,
    delta: Vec<f32>,
    /// Keys and values per decoder layer: of the output so far, and of the source.
    own: [(Vec<f32>, Vec<f32>); 2],
    source: [(Vec<f32>, Vec<f32>); 2],
    scores: Vec<f32>,
}

/// One model, ready to translate. Uses the calling thread only.
pub struct Translator {
    pack: Pack,
    cpu: Cpu,
    index: Index,
    buffers: Buffers,
}

impl Translator {
    /// Uses the fastest kernel this CPU has.
    pub fn new(pack: Pack) -> Self {
        Self::build(pack, Cpu::best())
    }

    pub fn with_kernel(pack: Pack, kernel: Kernel) -> Result<Self, Error> {
        Ok(Self::build(pack, Cpu::new(kernel).ok_or(Error::Unsupported)?))
    }

    fn build(pack: Pack, cpu: Cpu) -> Self {
        Self {
            index: Index::new(&pack),
            pack,
            cpu,
            buffers: Buffers::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn into_pack(self) -> Pack {
        self.pack
    }

    /// Translates one line. The result can be empty: the model sometimes has nothing to say.
    ///
    /// The model was trained on NFKC text. Other text is safe, but its characters may count as
    /// unknown.
    pub fn translate(&mut self, text: &str, limits: &Limits<'_>) -> Result<String, Error> {
        if text.len() > MAX_TEXT_BYTES {
            return Err(Error::TooLong);
        }
        let source = self.index.split(&self.pack, text);
        let pieces = &source[..source.len() - 1];
        if pieces.is_empty() {
            return Err(Error::Empty);
        }
        if source.len() > POSITIONS {
            return Err(Error::TooLong);
        }
        if pieces.iter().all(|p| *p == UNKNOWN) {
            return Err(Error::Unknown);
        }
        self.encode(&source, limits)?;
        self.decode(source.len(), limits)
    }

    /// Leaves the encoded source in `residual`.
    fn encode(&mut self, source: &[u16], limits: &Limits<'_>) -> Result<(), Error> {
        let Self {
            pack,
            cpu,
            buffers: b,
            ..
        } = self;
        let run = |fc, x: &[f32], out: &mut Vec<f32>| run(pack, *cpu, fc, x, out);
        b.x.clear();
        b.x.resize(source.len() * D, 0.0);
        for (i, (row, token)) in b.x.as_chunks_mut::<D>().0.iter_mut().zip(source).enumerate() {
            embed(pack, (*token).into(), pack.encoder_position(i), row);
        }
        b.residual.clone_from(&b.x);
        for (attention, feed) in &pack.layout.encoder {
            limits.check()?;
            run(attention.v, &b.x, &mut b.v);
            run(attention.q, &b.x, &mut b.q);
            run(attention.k, &b.x, &mut b.k);
            attend(&b.q, &b.k, &b.v, 1.0, &mut b.mixed);
            run(attention.out, &b.mixed, &mut b.delta);
            add(&mut b.residual, &b.delta);
            normalize(&mut b.residual);
            // The next layers take the rows as they are here; gain and offset only go into the sum.
            b.x.clone_from(&b.residual);
            affine(&mut b.residual, pack.affine(attention.after));
            feed_forward(pack, *cpu, feed, &b.x, &mut b.wide, &mut b.delta);
            add(&mut b.residual, &b.delta);
            normalize(&mut b.residual);
            b.x.clone_from(&b.residual);
            affine(&mut b.residual, pack.affine(feed.after));
        }
        Ok(())
    }

    fn decode(&mut self, source_len: usize, limits: &Limits<'_>) -> Result<String, Error> {
        let Self {
            pack,
            cpu,
            buffers: b,
            ..
        } = self;
        let run = |fc, x: &[f32], out: &mut Vec<f32>| run(pack, *cpu, fc, x, out);
        for (i, (_, attention, _)) in pack.layout.decoder.iter().enumerate() {
            run(attention.k, &b.residual, &mut b.source[i].0);
            run(attention.v, &b.residual, &mut b.source[i].1);
            b.own[i].0.clear();
            b.own[i].1.clear();
        }
        let y = &mut b.x;
        let mut out = String::new();
        let mut last = WORDS;
        for step in 0..limits.max_tokens.min(MAX_TOKENS).min(2 * source_len + 12) {
            limits.check()?;
            y.clear();
            y.resize(D, 0.0);
            embed(pack, last, pack.decoder_position(step), y);
            for (i, (own, source, feed)) in pack.layout.decoder.iter().enumerate() {
                run(own.k, y, &mut b.k);
                run(own.v, y, &mut b.v);
                b.own[i].0.extend_from_slice(&b.k);
                b.own[i].1.extend_from_slice(&b.v);
                for (attention, (k, v)) in [(own, &b.own[i]), (source, &b.source[i])] {
                    run(attention.q, y, &mut b.q);
                    attend(&b.q, k, v, DECODER_SCALE, &mut b.mixed);
                    run(attention.out, &b.mixed, &mut b.delta);
                    add(y, &b.delta);
                    normalize(y);
                    affine(y, pack.affine(attention.after));
                }
                feed_forward(pack, *cpu, feed, y, &mut b.wide, &mut b.delta);
                add(y, &b.delta);
                normalize(y);
                affine(y, pack.affine(feed.after));
            }
            run(pack.layout.words, y, &mut b.scores);
            last = largest(&b.scores);
            if !b.scores[last].is_finite() {
                return Err(Error::Damaged("the weights don't work"));
            }
            if last == usize::from(END) {
                return Ok(join(&out));
            }
            if last == usize::from(UNKNOWN) || last >= WORDS {
                return Err(Error::Unknown);
            }
            let piece = std::str::from_utf8(pack.piece(last));
            out.push_str(piece.map_err(|_| Error::Damaged("a piece isn't text"))?);
        }
        Err(Error::Unfinished)
    }
}

fn run(pack: &Pack, cpu: Cpu, fc: Fc, x: &[f32], out: &mut Vec<f32>) {
    let layer = pack.dense(fc);
    out.clear();
    out.resize(layer.outputs(x), 0.0);
    layer.run(cpu, x, out);
}

fn feed_forward(pack: &Pack, cpu: Cpu, feed: &Feed, x: &[f32], wide: &mut Vec<f32>, out: &mut Vec<f32>) {
    run(pack, cpu, feed.up, x, wide);
    relu(wide);
    run(pack, cpu, feed.down, wide, out);
}

fn embed(pack: &Pack, token: usize, position: &[f32], out: &mut [f32]) {
    pack.dense(pack.layout.words).row(token, 16.0, out);
    add(out, position);
}
