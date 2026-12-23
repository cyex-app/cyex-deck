//! ADTS frame header. The CRC itself is skipped, not checked: it covers only
//! part of the frame, and transport streams have their own checks.
use crate::filterbank::rate;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// Whole frame, header included.
    pub size: usize,
    /// Bytes before the first raw data block.
    pub skip: usize,
    /// 0 Main, 1 LC, 2 SSR, 3 LTP.
    pub profile: u8,
    pub rate_index: u8,
    pub rate: u32,
    pub config: u8,
    /// Raw data blocks of 1024 samples, 1 to 4.
    pub blocks: usize,
    /// A checksum follows every block. (With one block it is in the header.)
    pub block_crc: bool,
}

impl Header {
    pub fn parse(data: &[u8]) -> Option<Self> {
        let &[sync, b1, b2, b3, b4, b5, b6] = data.first_chunk::<7>()?;
        if sync != 0xff || b1 & 0xf6 != 0xf0 {
            return None;
        }
        let crc = b1 & 1 == 0;
        let blocks = usize::from(b6 & 3) + 1;
        let skip = match (crc, blocks) {
            (false, _) => 7,
            // The checksum, and before it the position of each further block.
            (true, n) => 7 + 2 * n,
        };
        let size = usize::from(b3 & 3) << 11 | usize::from(b4) << 3 | usize::from(b5 >> 5);
        let rate_index = b2 >> 2 & 15;
        let rate = rate(rate_index)?;
        (size > skip).then_some(Self {
            size,
            skip,
            profile: b2 >> 6,
            rate_index,
            rate,
            config: (b2 & 1) << 2 | b3 >> 6,
            blocks,
            block_crc: crc && blocks > 1,
        })
    }

    /// A header found inside damaged data is only believed when the frame fits
    /// and the next one, if any, starts right behind it.
    pub fn plausible(&self, data: &[u8]) -> bool {
        match data.get(self.size..) {
            Some([]) => true,
            Some([0xff]) => true,
            Some([0xff, next, ..]) => next & 0xf6 == 0xf0,
            _ => false,
        }
    }
}
