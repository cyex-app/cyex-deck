//! MSB-first bit reader. Reading past the end gives zeros and is reported by
//! `overrun`, so callers check once per loop and not once per read.
pub struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// The next 32 bits, first bit on top.
    #[inline(always)]
    pub fn window(&self) -> u32 {
        let at = self.pos >> 3;
        let word = match self.data.get(at..).and_then(|d| d.first_chunk::<8>()) {
            Some(b) => u64::from_be_bytes(*b),
            None => self.tail(at),
        };
        ((word << (self.pos & 7)) >> 32) as u32
    }

    #[cold]
    fn tail(&self, at: usize) -> u64 {
        let rest = self.data.get(at..).unwrap_or(&[]);
        rest.iter()
            .chain(std::iter::repeat(&0))
            .take(8)
            .fold(0, |word, b| (word << 8) | u64::from(*b))
    }

    #[inline(always)]
    pub fn skip(&mut self, bits: u32) {
        self.pos = self.pos.saturating_add(bits as usize);
    }

    /// Up to 32 bits.
    #[inline(always)]
    pub fn read(&mut self, bits: u32) -> u32 {
        let value = self.window().checked_shr(32 - bits.min(32)).unwrap_or(0);
        self.skip(bits);
        value
    }

    #[inline(always)]
    pub fn bit(&mut self) -> bool {
        self.read(1) == 1
    }

    pub fn align(&mut self) {
        self.pos = self.pos.saturating_add(7) & !7;
    }

    /// Whole bytes that were not read yet.
    pub fn left(&self) -> usize {
        self.data.len().saturating_sub(self.pos.div_ceil(8))
    }

    #[inline]
    pub fn overrun(&self) -> bool {
        self.pos > self.data.len().saturating_mul(8)
    }
}
