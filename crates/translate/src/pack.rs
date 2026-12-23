//! The pack file: where everything is, and whether it is safe to use.
//!
//! Little-endian, no header. First the weights in the order the model runs them, then the
//! vocabulary up to the end of the file: score (f32), length (i32), UTF-8 bytes. A dense layer
//! is its weights (i8, `outputs * inputs`), then one scale and one bias per output (f32). The
//! weights of each full group of sixteen outputs are interleaved by output.

use std::ops::Range;
use std::path::Path;

use crate::Error;
use crate::kernel::Dense;
use crate::map::Map;

/// The width of the model.
pub const D: usize = 256;
/// Pieces in the vocabulary. The output layer has one more row, which starts a sentence.
pub const WORDS: usize = 32_000;
/// Rows in the position tables, so the most tokens in and out.
pub const POSITIONS: usize = 256;
const WIDE: usize = 1536;
/// Where the vocabulary starts.
pub const WEIGHTS_END: usize = 18_119_944;
/// The longest piece is 20 bytes in the known packs. Bounds the work per character.
const MAX_PIECE: usize = 64;
const MAX_SIZE: u64 = 32 << 20;
/// Far beyond any real score, and small enough that sums stay in range.
const MAX_SCORE: f32 = 1e6;

#[derive(Clone, Copy)]
pub struct Fc {
    at: usize,
    n: usize,
    d: usize,
}

/// Gain and offset per column, `D` each.
#[derive(Clone, Copy)]
pub struct Affine(usize);

#[derive(Clone, Copy)]
pub struct Attention {
    pub q: Fc,
    pub k: Fc,
    pub v: Fc,
    pub out: Fc,
    pub after: Affine,
}

#[derive(Clone, Copy)]
pub struct Feed {
    pub up: Fc,
    pub down: Fc,
    pub after: Affine,
}

pub struct Layout {
    pub words: Fc,
    decoder_positions: usize,
    encoder_positions: usize,
    pub encoder: [(Attention, Feed); 6],
    /// Attention to the output so far, attention to the source, feed-forward.
    pub decoder: [(Attention, Attention, Feed); 2],
    /// Where each piece's entry starts, and the end of the last one.
    pieces: Vec<u32>,
    pub longest: usize,
    pub lowest_score: f32,
}

/// Walks the weights and checks each range before handing out its place.
struct Walk<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Walk<'_> {
    fn skip(&mut self, len: usize) -> Result<Range<usize>, Error> {
        let end = self.at.checked_add(len).filter(|e| *e <= self.bytes.len());
        let end = end.ok_or(Error::Damaged("it ends inside the weights"))?;
        Ok(std::mem::replace(&mut self.at, end)..end)
    }

    fn floats(&mut self, n: usize) -> Result<usize, Error> {
        let range = self.skip(4 * n)?;
        let at = range.start;
        let floats: &[f32] = bytemuck::try_cast_slice(&self.bytes[range])
            .map_err(|_| Error::Damaged("the weights are misaligned"))?;
        if floats.iter().any(|f| !f.is_finite()) {
            return Err(Error::Damaged("a weight isn't a number"));
        }
        Ok(at)
    }

    fn fc(&mut self, n: usize, d: usize) -> Result<Fc, Error> {
        let at = self.skip(n * d)?.start;
        self.floats(2 * n)?;
        Ok(Fc { at, n, d })
    }

    fn square(&mut self) -> Result<Fc, Error> {
        self.fc(D, D)
    }

    fn affine(&mut self) -> Result<Affine, Error> {
        self.floats(2 * D).map(Affine)
    }

    fn encoder_attention(&mut self) -> Result<Attention, Error> {
        let (v, q, k, out) = (self.square()?, self.square()?, self.square()?, self.square()?);
        Ok(Attention {
            q,
            k,
            v,
            out,
            after: self.affine()?,
        })
    }

    fn decoder_attention(&mut self) -> Result<Attention, Error> {
        let (k, v, q, out) = (self.square()?, self.square()?, self.square()?, self.square()?);
        Ok(Attention {
            q,
            k,
            v,
            out,
            after: self.affine()?,
        })
    }

    fn feed(&mut self) -> Result<Feed, Error> {
        Ok(Feed {
            up: self.fc(WIDE, D)?,
            down: self.fc(D, WIDE)?,
            after: self.affine()?,
        })
    }
}

impl Layout {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        if cfg!(target_endian = "big") {
            return Err(Error::Unsupported);
        }
        let mut w = Walk { bytes, at: 0 };
        let words = w.fc(WORDS + 1, D)?;
        let decoder_positions = w.floats(POSITIONS * D)?;
        let encoder_positions = w.floats(POSITIONS * D)?;
        let mut encoder = Vec::with_capacity(6);
        for _ in 0..6 {
            encoder.push((w.encoder_attention()?, w.feed()?));
        }
        // 256 numbers between the halves that the model never reads.
        w.skip(4 * D)?;
        let mut decoder = Vec::with_capacity(2);
        for _ in 0..2 {
            decoder.push((w.decoder_attention()?, w.decoder_attention()?, w.feed()?));
        }
        let (Ok(encoder), Ok(decoder), WEIGHTS_END) = (encoder.try_into(), decoder.try_into(), w.at) else {
            return Err(Error::Damaged("the weights have another shape"));
        };
        let (pieces, longest, lowest_score) = read_pieces(bytes, w.at)?;
        Ok(Self {
            words,
            decoder_positions,
            encoder_positions,
            encoder,
            decoder,
            pieces,
            longest,
            lowest_score,
        })
    }
}

/// The score and length of the entry at `at`.
fn entry(bytes: &[u8], at: usize) -> Option<(f32, usize)> {
    let head: [u8; 8] = bytes.get(at..at.checked_add(8)?)?.try_into().ok()?;
    let [a, b, c, d, len @ ..] = head;
    let len = usize::try_from(i32::from_le_bytes(len)).ok()?;
    Some((f32::from_le_bytes([a, b, c, d]), len))
}

fn read_pieces(bytes: &[u8], mut at: usize) -> Result<(Vec<u32>, usize, f32), Error> {
    let place = |at: usize| u32::try_from(at).map_err(|_| Error::Damaged("it is too large"));
    let (mut pieces, mut longest, mut lowest) = (Vec::with_capacity(WORDS + 1), 0, f32::MAX);
    for _ in 0..WORDS {
        let (score, len) = entry(bytes, at).ok_or(Error::Damaged("the vocabulary is cut off"))?;
        if !(1..=MAX_PIECE).contains(&len) {
            return Err(Error::Damaged("a piece has a wrong length"));
        }
        if !score.is_finite() || score.abs() > MAX_SCORE {
            return Err(Error::Damaged("a score is out of range"));
        }
        let text = bytes
            .get(at + 8..at + 8 + len)
            .ok_or(Error::Damaged("the vocabulary is cut off"))?;
        if std::str::from_utf8(text).is_err() {
            return Err(Error::Damaged("a piece isn't text"));
        }
        pieces.push(place(at)?);
        at += 8 + len;
        longest = longest.max(len);
        lowest = lowest.min(score);
    }
    if at != bytes.len() {
        return Err(Error::Damaged("something follows the vocabulary"));
    }
    pieces.push(place(at)?);
    Ok((pieces, longest, lowest))
}

enum Bytes {
    Map(Map),
    /// The range lines the numbers up.
    #[cfg(test)]
    Owned(Vec<u8>, Range<usize>),
}

/// A model file, mapped read-only and checked.
pub struct Pack {
    bytes: Bytes,
    pub(crate) layout: Layout,
}

impl std::fmt::Debug for Pack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pack")
            .field("size", &self.as_bytes().len())
            .finish_non_exhaustive()
    }
}

impl Pack {
    /// Maps the file and checks every place, size and number that is used later. The weights
    /// themselves can still be wrong: compare the SHA-256 of [`Pack::as_bytes`] with
    /// [`crate::PACKS`]. Nobody may change or cut the file while it is open; Windows enforces
    /// that, Linux doesn't.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let map = Map::open(path, |len| (WEIGHTS_END as u64..=MAX_SIZE).contains(&len))?;
        let map = map.ok_or(Error::Damaged("the file has a wrong size"))?;
        let layout = Layout::read(map.bytes())?;
        map.release();
        Ok(Self {
            bytes: Bytes::Map(map),
            layout,
        })
    }

    /// The whole file, to check its hash without reading it a second time.
    pub fn as_bytes(&self) -> &[u8] {
        match &self.bytes {
            Bytes::Map(m) => m.bytes(),
            #[cfg(test)]
            Bytes::Owned(b, range) => &b[range.clone()],
        }
    }

    #[cfg(test)]
    pub(crate) fn owned(bytes: Vec<u8>, range: Range<usize>, layout: Layout) -> Self {
        Self {
            bytes: Bytes::Owned(bytes, range),
            layout,
        }
    }

    #[cfg(test)]
    pub(crate) fn into_owned(self) -> Vec<u8> {
        match self.bytes {
            Bytes::Owned(b, _) => b,
            Bytes::Map(m) => m.bytes().to_vec(),
        }
    }

    /// `at` comes from the layout, so it was checked when the pack was opened.
    fn floats(&self, at: usize, n: usize) -> &[f32] {
        bytemuck::cast_slice(&self.as_bytes()[at..at + 4 * n])
    }

    pub(crate) fn dense(&self, fc: Fc) -> Dense<'_> {
        let scale = fc.at + fc.n * fc.d;
        Dense::new(
            bytemuck::cast_slice(&self.as_bytes()[fc.at..scale]),
            self.floats(scale, fc.n),
            self.floats(scale + 4 * fc.n, fc.n),
            fc.d,
        )
    }

    pub(crate) fn affine(&self, a: Affine) -> (&[f32], &[f32]) {
        self.floats(a.0, 2 * D).split_at(D)
    }

    pub(crate) fn encoder_position(&self, i: usize) -> &[f32] {
        self.floats(self.layout.encoder_positions + 4 * D * i, D)
    }

    pub(crate) fn decoder_position(&self, i: usize) -> &[f32] {
        self.floats(self.layout.decoder_positions + 4 * D * i, D)
    }

    pub(crate) fn piece(&self, i: usize) -> &[u8] {
        let pieces = &self.layout.pieces;
        &self.as_bytes()[pieces[i] as usize + 8..pieces[i + 1] as usize]
    }

    pub(crate) fn score(&self, i: usize) -> f32 {
        entry(self.as_bytes(), self.layout.pieces[i] as usize).map_or(0.0, |e| e.0)
    }
}
