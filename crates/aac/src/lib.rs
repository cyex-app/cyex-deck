//! AAC-LC decoder after ISO/IEC 14496-3: ADTS frames in, stereo floats out.
//!
//! - Mono is played on both sides. Up to 8 channels are mixed down to stereo
//!   (centre and surrounds 3 dB lower, scaled so that the sum can't clip). LFE
//!   is decoded and dropped.
//! - HE-AAC plays its LC core at the core's rate; `Decoder::he_aac` tells.
//! - A damaged frame gives silence of its length and one count in
//!   `Decoder::errors`. The block before fades out, the next one fades in.
//! - After the first frame `push` allocates only output vectors, and not even
//!   those when they come back through `Decoder::recycle`.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

mod adts;
mod bits;
mod dct;
mod filterbank;
mod frame;
mod huffman;
mod ics;
mod layout;
mod simd;
mod tables;
#[cfg(test)]
mod tests;

use adts::Header;
use bits::Bits;
use filterbank::FRAME;
use frame::{Core, Work};
use std::fmt;

const SAMPLES: usize = 2 * FRAME;
/// More ADTS frames than this in one `push` are dropped as damage.
const MAX_FRAMES: usize = 256;
/// Output vectors kept for reuse.
const SPARES: usize = 8;
/// Frames of an unsupported kind in a running stream before it is an error.
/// Fewer are taken for damaged headers.
const PATIENCE: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The stream needs another decoder.
    Unsupported(&'static str),
    /// Nothing could be played, not even silence, as no rate is known yet.
    Invalid(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "unsupported AAC: {what}"),
            Self::Invalid(what) => write!(f, "invalid AAC: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// 1024 samples per side, left and right in turn.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// 90 kHz ticks.
    pub pts: i64,
    pub rate: u32,
    pub samples: Vec<f32>,
}

/// Sample counts to ticks. Counts from the start, so roundings never add up.
struct Clock {
    start: i64,
    samples: i64,
    rate: u32,
}

impl Clock {
    fn new(start: i64) -> Self {
        Self {
            start,
            samples: 0,
            rate: 48000,
        }
    }

    fn now(&self) -> i64 {
        let rate = i64::from(self.rate.max(1));
        let ticks = self.samples.saturating_mul(90000).saturating_add(rate / 2) / rate;
        self.start.saturating_add(ticks)
    }

    /// The time of the next block, which has `samples` samples.
    fn step(&mut self, rate: u32, samples: usize) -> i64 {
        if rate != self.rate {
            *self = Self {
                start: self.now(),
                samples: 0,
                rate,
            };
        }
        let pts = self.now();
        self.samples = self.samples.saturating_add(samples as i64);
        pts
    }
}

#[derive(Default)]
pub struct Decoder {
    core: Option<Core>,
    work: Box<Work>,
    spare: Vec<Vec<f32>>,
    errors: u64,
    unsupported: u32,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Decodes all ADTS frames in `adts`, normally one. `pts` belongs to the
    /// first, in 90 kHz ticks. A damaged frame is not an `Err`: it becomes
    /// silence and is counted. Blocks already in `out` stay valid on `Err`.
    pub fn push(&mut self, adts: &[u8], pts: i64, out: &mut Vec<Block>) -> Result<(), Error> {
        let mut clock = Clock::new(pts);
        let mut data = adts;
        let mut frames = 0;
        let mut damaged = false;
        while !data.is_empty() {
            let header = Header::parse(data).filter(|h| !damaged || h.plausible(data));
            let Some(header) = header else {
                if !damaged {
                    damaged = true;
                    self.errors += 1;
                }
                // On to the next byte that can start a header.
                let next = data.iter().skip(1).position(|b| *b == 0xff);
                data = next.and_then(|n| data.get(n + 1..)).unwrap_or(&[]);
                continue;
            };
            if frames == MAX_FRAMES {
                self.errors += 1;
                return Ok(());
            }
            frames += 1;
            match data.split_at_checked(header.size) {
                Some((frame, rest)) => {
                    data = rest;
                    // What follows a lost frame may still be a part of it.
                    damaged = !self.frame(&header, frame, &mut clock, out)?;
                }
                None => {
                    self.lose(header.rate, header.blocks, &mut clock, out);
                    return Ok(());
                }
            }
        }
        if frames > 0 || !damaged {
            return Ok(());
        }
        // No header at all. The caller sends one frame at a time, so one is
        // missing. Its error is already counted.
        let Some(rate) = self.core.as_ref().map(|c| c.rate) else {
            return Err(Error::Invalid("no ADTS header"));
        };
        self.silence(rate, 1, &mut clock, out);
        Ok(())
    }

    /// Forgets the last block, as after a seek or a gap.
    pub fn reset(&mut self) {
        if let Some(core) = &mut self.core {
            core.reset();
        }
        self.unsupported = 0;
    }

    /// Damaged frames so far.
    pub fn errors(&self) -> u64 {
        self.errors
    }

    /// The stream is HE-AAC and only its lower half of the band is played.
    pub fn he_aac(&self) -> bool {
        self.core.as_ref().is_some_and(|c| c.sbr)
    }

    /// Gives a played `Block::samples` back, so that `push` needn't allocate.
    pub fn recycle(&mut self, samples: Vec<f32>) {
        let fits = (SAMPLES..=4 * SAMPLES).contains(&samples.capacity());
        if fits && self.spare.len() < SPARES {
            self.spare.push(samples);
        }
    }

    /// False when the frame, or a part of it, was lost.
    fn frame(
        &mut self,
        header: &Header,
        frame: &[u8],
        clock: &mut Clock,
        out: &mut Vec<Block>,
    ) -> Result<bool, Error> {
        let mut bits = Bits::new(frame.get(header.skip..).unwrap_or(&[]));
        // A changed header may be a damaged one: the running stream is only
        // given up when a frame of the new kind decodes.
        let set_up = (header.rate_index, header.config);
        let same = |c: &Core| (c.rate_index, c.config) == set_up;
        let mut next = (!self.core.as_ref().is_some_and(same))
            .then(|| Core::new(header.rate_index, header.rate, header.config));
        for block in 0..header.blocks {
            let last = block + 1 == header.blocks;
            let after = last.then_some(if header.block_crc { 2 } else { 0 });
            let result = match next.as_mut().or(self.core.as_mut()) {
                _ if header.profile != 1 => Err(Error::Unsupported("not AAC-LC")),
                Some(core) => core.block(&mut bits, after, &mut self.work),
                None => Err(Error::Invalid("no set-up")),
            };
            if let Err(error) = result {
                if let Error::Unsupported(_) = error {
                    self.unsupported += 1;
                    if self.core.is_none() || self.unsupported >= PATIENCE {
                        return Err(error);
                    }
                }
                self.lose(header.rate, header.blocks - block, clock, out);
                return Ok(false);
            }
            self.unsupported = 0;
            if next.is_some() {
                self.core = next.take();
            }
            bits.align();
            if header.block_crc {
                bits.skip(16);
            }
            self.emit(clock, out, header.rate);
        }
        Ok(true)
    }

    fn lose(&mut self, rate: u32, blocks: usize, clock: &mut Clock, out: &mut Vec<Block>) {
        self.errors += 1;
        let rate = self.core.as_ref().map_or(rate, |c| c.rate);
        self.silence(rate, blocks, clock, out);
    }

    fn silence(&mut self, rate: u32, blocks: usize, clock: &mut Clock, out: &mut Vec<Block>) {
        for _ in 0..blocks {
            if let Some(core) = &mut self.core {
                core.conceal();
            }
            self.emit(clock, out, rate);
        }
    }

    fn emit(&mut self, clock: &mut Clock, out: &mut Vec<Block>, rate: u32) {
        let mut samples = self.spare.pop().unwrap_or_default();
        samples.clear();
        samples.resize(SAMPLES, 0.0);
        if let Some(core) = &self.core {
            core.render(&mut samples);
        }
        out.push(Block {
            pts: clock.step(rate, FRAME),
            rate,
            samples,
        });
    }
}
