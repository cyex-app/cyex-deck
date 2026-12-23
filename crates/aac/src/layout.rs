//! Which channel elements a stream has and how they mix down to stereo.
use crate::{Error, bits::Bits};

const MAX_ELEMENTS: usize = 8;
const MAX_CHANNELS: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Position {
    Front,
    Rear,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Element {
    pair: bool,
    /// Only a program config element names the tags.
    tag: Option<u8>,
    position: Position,
}

/// The channel elements in the order in which they may appear. LFE is left out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Layout {
    elements: [Option<Element>; MAX_ELEMENTS],
}

impl Layout {
    fn untagged(items: &[(bool, Position)]) -> Self {
        let mut layout = Self::default();
        for (slot, &(pair, position)) in layout.elements.iter_mut().zip(items) {
            *slot = Some(Element {
                pair,
                tag: None,
                position,
            });
        }
        layout
    }

    /// The channel configurations of the ADTS header. 0 has no layout yet.
    pub fn fixed(config: u8) -> Self {
        use Position::*;
        let items: &[_] = match config {
            0 => &[],
            1 => &[(false, Front)],
            2 => &[(true, Front)],
            3 => &[(false, Front), (true, Front)],
            4 => &[(false, Front), (true, Front), (false, Rear)],
            5 | 6 => &[(false, Front), (true, Front), (true, Rear)],
            _ => &[(false, Front), (true, Front), (true, Front), (true, Rear)],
        };
        Self::untagged(items)
    }

    /// Configuration 0 without a program config element: take what comes.
    pub fn guess(pair: bool) -> Self {
        Self::untagged(&[(pair, Position::Front)])
    }

    /// program_config_element()
    pub fn parse(bits: &mut Bits) -> Result<Self, Error> {
        // Tag, object type and sampling rate. The ADTS header decides on these.
        bits.skip(4 + 2 + 4);
        let front = bits.read(4);
        let side = bits.read(4);
        let back = bits.read(4);
        let lfe = bits.read(2);
        let data = bits.read(3);
        let coupling = bits.read(4);
        for width in [4, 4, 3] {
            // Mono, stereo and matrix mixdown.
            if bits.bit() {
                bits.skip(width);
            }
        }
        let mut layout = Self::default();
        let mut slots = layout.elements.iter_mut();
        let groups = [
            (front, Position::Front),
            (side, Position::Rear),
            (back, Position::Rear),
        ];
        for (count, position) in groups {
            for _ in 0..count {
                let pair = bits.bit();
                let tag = Some(bits.read(4) as u8);
                *slots
                    .next()
                    .ok_or(Error::Unsupported("too many channels"))? = Some(Element {
                    pair,
                    tag,
                    position,
                });
            }
        }
        bits.skip(4 * lfe + 4 * data + 5 * coupling);
        bits.align();
        let comment = bits.read(8);
        bits.skip(8 * comment);
        if bits.overrun() {
            return Err(Error::Invalid("frame too short"));
        }
        if layout.channels() > MAX_CHANNELS {
            return Err(Error::Unsupported("too many channels"));
        }
        Ok(layout)
    }

    pub fn is_empty(&self) -> bool {
        self.elements.iter().all(Option::is_none)
    }

    pub fn channels(&self) -> usize {
        let elements = self.elements.iter().flatten();
        elements.map(|e| 1 + usize::from(e.pair)).sum()
    }

    /// First channel of the element that fits, which is then marked in `used`.
    pub fn claim(&self, pair: bool, tag: u8, used: &mut u32) -> Option<usize> {
        let mut channel = 0;
        for (i, element) in self.elements.iter().flatten().enumerate() {
            let fits = element.pair == pair && element.tag.is_none_or(|t| t == tag);
            if fits && *used >> i & 1 == 0 {
                *used |= 1 << i;
                return Some(channel);
            }
            channel += 1 + usize::from(element.pair);
        }
        None
    }

    /// Every element of the layout was in the frame.
    pub fn complete(&self, used: u32) -> bool {
        !self.is_empty() && used.count_ones() as usize == self.elements.iter().flatten().count()
    }

    /// Gain of each channel to left and right. Centre and surrounds go in 3 dB
    /// lower and the sum is scaled so that it can't clip.
    pub fn mix(&self) -> Vec<[f32; 2]> {
        const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
        let mut mix = Vec::with_capacity(MAX_CHANNELS);
        for element in self.elements.iter().flatten() {
            let level = match element.position {
                Position::Front => 1.0,
                Position::Rear => HALF,
            };
            if element.pair {
                mix.extend([[level, 0.0], [0.0, level]]);
            } else {
                mix.push([level * HALF; 2]);
            }
        }
        let total = mix.iter().map(|[left, _]| left).sum::<f32>();
        if total > 0.0 {
            for gain in mix.iter_mut().flatten() {
                *gain /= total;
            }
        }
        mix
    }
}
