//! Text to pieces: the split with the best total score, as SentencePiece's unigram models do it.

use crate::pack::{Pack, WORDS};

const SLOTS: usize = 1 << 16;
/// Ends every sentence.
pub const END: u16 = 0;
pub const UNKNOWN: u16 = 1;
const SPACE: &str = "▁";

pub struct Index {
    /// Finds a piece's number by its text; 0 is free. Half full, so every search ends.
    slots: Vec<u16>,
    unknown: f32,
    // Per line, kept for the next one: the text, and for each place in it the best way there.
    text: String,
    best: Vec<f32>,
    from: Vec<u32>,
    piece: Vec<u16>,
}

const START: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a, one byte at a time, so a longer piece continues the hash of a shorter one.
fn hash(h: u64, byte: u8) -> u64 {
    (h ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
}

/// Where the text is, or the free place where it would be.
fn slot(slots: &[u16], pack: &Pack, hash: u64, text: &[u8]) -> usize {
    let mut i = (hash ^ (hash >> 32)) as usize % SLOTS;
    while slots[i] != 0 && pack.piece(slots[i].into()) != text {
        i = (i + 1) % SLOTS;
    }
    i
}

impl Index {
    pub fn new(pack: &Pack) -> Self {
        let mut slots = vec![0; SLOTS];
        for i in 2..WORDS as u16 {
            let text = pack.piece(i.into());
            let at = slot(&slots, pack, text.iter().copied().fold(START, hash), text);
            slots[at] = i;
        }
        let unknown = pack.layout.lowest_score - 10.0;
        Self {
            slots,
            unknown,
            text: String::new(),
            best: vec![],
            from: vec![],
            piece: vec![],
        }
    }

    /// The pieces of the text and [`END`]. A run of unknown characters is one [`UNKNOWN`].
    pub fn split(&mut self, pack: &Pack, text: &str) -> Vec<u16> {
        self.text.clear();
        // The C locale's spaces. `split_ascii_whitespace` leaves out \x0b.
        for word in text
            .split([' ', '\t', '\n', '\x0b', '\x0c', '\r'])
            .filter(|w| !w.is_empty())
        {
            self.text.push_str(SPACE);
            self.text.push_str(word);
        }
        let (text, n) = (self.text.as_bytes(), self.text.len());
        self.best.clear();
        self.best.resize(n + 1, f32::NEG_INFINITY);
        self.best[0] = 0.0;
        self.from.clear();
        self.from.resize(n + 1, 0);
        self.piece.clear();
        self.piece.resize(n + 1, UNKNOWN);
        for (i, c) in self.text.char_indices() {
            let before = self.best[i];
            let mut put = |end: usize, piece: u16, score: f32| {
                if before + score > self.best[end] {
                    self.best[end] = before + score;
                    self.from[end] = i as u32;
                    self.piece[end] = piece;
                }
            };
            put(i + c.len_utf8(), UNKNOWN, self.unknown);
            let mut h = START;
            for end in i + 1..=n.min(i + pack.layout.longest) {
                h = hash(h, text[end - 1]);
                if self.text.is_char_boundary(end) {
                    let found = self.slots[slot(&self.slots, pack, h, &text[i..end])];
                    if found != 0 {
                        put(end, found, pack.score(found.into()));
                    }
                }
            }
        }
        let mut pieces = vec![END];
        let mut at = n;
        while at > 0 {
            let piece = self.piece[at];
            if piece != UNKNOWN || pieces.last() != Some(&UNKNOWN) {
                pieces.push(piece);
            }
            // Always smaller: only an earlier place writes here.
            at = self.from[at] as usize;
        }
        pieces.reverse();
        pieces
    }
}

/// Pieces in a row, as plain text.
pub fn join(pieces: &str) -> String {
    let text = pieces.replace(SPACE, " ");
    text.strip_prefix(' ').map(str::to_owned).unwrap_or(text)
}
