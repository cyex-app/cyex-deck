//! Codebooks as a 9-bit lookup with a canonical fallback for longer codes. The
//! books of the standard are canonical: codes of one length are consecutive.
use crate::tables::*;

const FAST: u32 = 9;
const LONG: u16 = u16::MAX;
/// Longest code (scalefactors) plus one.
const LENGTHS: usize = 20;
/// Largest book.
const SYMBOLS: usize = 289;

pub struct Book {
    /// symbol << 4 | length, or `LONG`.
    fast: [u16; 1 << FAST],
    /// First code, number of codes and index of the first symbol, by length.
    by_length: [(u32, u32, u32); LENGTHS],
    symbols: [u16; SYMBOLS],
}

// Runs in the compiler only: a wrong index is a build error, never a panic.
#[allow(clippy::indexing_slicing)]
const fn book<const N: usize>(lengths: &[u8; N], codes: &[u32; N]) -> Book {
    let mut out = Book {
        fast: [LONG; 1 << FAST],
        by_length: [(u32::MAX, 0, 0); LENGTHS],
        symbols: [0; SYMBOLS],
    };
    let mut i = 0;
    while i < N {
        let length = lengths[i] as usize;
        if codes[i] < out.by_length[length].0 {
            out.by_length[length].0 = codes[i];
        }
        out.by_length[length].1 += 1;
        i += 1;
    }
    let mut length = 1;
    while length < LENGTHS {
        out.by_length[length].2 = out.by_length[length - 1].2 + out.by_length[length - 1].1;
        length += 1;
    }
    i = 0;
    while i < N {
        let length = lengths[i] as u32;
        let (first, _, offset) = out.by_length[length as usize];
        out.symbols[(offset + codes[i] - first) as usize] = i as u16;
        if length <= FAST {
            let spare = FAST - length;
            let mut low = 0;
            while low < 1 << spare {
                out.fast[((codes[i] << spare) | low) as usize] = (i as u16) << 4 | length as u16;
                low += 1;
            }
        }
        i += 1;
    }
    out
}

impl Book {
    /// Symbol and code length for the 32 bits in `window`, first bit on top.
    #[inline(always)]
    pub fn decode(&self, window: u32) -> (usize, u32) {
        match self.fast.get((window >> (32 - FAST)) as usize) {
            Some(&entry) if entry != LONG => (usize::from(entry >> 4), u32::from(entry & 15)),
            _ => self.long(window),
        }
    }

    #[inline(never)]
    fn long(&self, window: u32) -> (usize, u32) {
        for (length, &(first, count, offset)) in (0..).zip(&self.by_length).skip(FAST as usize + 1)
        {
            let rank = (window >> (32 - length)).wrapping_sub(first);
            if rank < count {
                let symbol = self.symbols.get(offset.saturating_add(rank) as usize);
                return (symbol.map_or(0, |s| usize::from(*s)), length);
            }
        }
        // Never reached: every book is complete (see tests). Reading on would overrun.
        (0, 32)
    }
}

pub static SCALEFACTOR: Book = book(&SCALEFACTOR_LENGTHS, &SCALEFACTOR_CODES);
pub static BOOK1: Book = book(&BOOK1_LENGTHS, &BOOK1_CODES);
pub static BOOK2: Book = book(&BOOK2_LENGTHS, &BOOK2_CODES);
pub static BOOK3: Book = book(&BOOK3_LENGTHS, &BOOK3_CODES);
pub static BOOK4: Book = book(&BOOK4_LENGTHS, &BOOK4_CODES);
pub static BOOK5: Book = book(&BOOK5_LENGTHS, &BOOK5_CODES);
pub static BOOK6: Book = book(&BOOK6_LENGTHS, &BOOK6_CODES);
pub static BOOK7: Book = book(&BOOK7_LENGTHS, &BOOK7_CODES);
pub static BOOK8: Book = book(&BOOK8_LENGTHS, &BOOK8_CODES);
pub static BOOK9: Book = book(&BOOK9_LENGTHS, &BOOK9_CODES);
pub static BOOK10: Book = book(&BOOK10_LENGTHS, &BOOK10_CODES);
pub static BOOK11: Book = book(&BOOK11_LENGTHS, &BOOK11_CODES);
