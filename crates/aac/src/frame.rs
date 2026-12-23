//! raw_data_block(): the elements of one frame, stereo tools and synthesis.
use crate::{
    Error,
    bits::Bits,
    filterbank::{FRAME, Scratch, Sequence, TABLES},
    ics::{INTENSITY, Info, MAX_BANDS, NOISE, Side},
    layout::Layout,
};

/// Far above full scale, which is about 2^25 in a long block. A frame that
/// passes it is damaged, and stopping here keeps every sample finite.
const LOUDEST: f32 = 1e10;
/// Frames in a row that may be called damaged only because bytes are left over.
/// A stream that goes on like this pads its frames, so it is believed.
const TIDY: u32 = 8;
/// Limit of the output. A sound stream may pass 1 a little.
const PEAK: f32 = 1.5;

pub struct Channel {
    pub spec: [f32; FRAME],
    overlap: [f32; FRAME],
    pub pcm: [f32; FRAME],
    sequence: Sequence,
    kbd: bool,
    was_kbd: bool,
}

impl Channel {
    fn new() -> Self {
        Self {
            spec: [0.0; FRAME],
            overlap: [0.0; FRAME],
            pcm: [0.0; FRAME],
            sequence: Sequence::Long,
            kbd: false,
            was_kbd: false,
        }
    }

    fn set(&mut self, info: &Info) {
        self.sequence = info.sequence;
        self.kbd = info.kbd;
    }

    fn sane(&self) -> bool {
        // NaN compares false, so it counts as bad too.
        self.spec
            .iter()
            .fold(true, |good, x| good & (x.abs() <= LOUDEST))
    }

    fn synthesize(&mut self, work: &mut Scratch) {
        TABLES.synthesize(
            &self.spec,
            self.sequence,
            self.kbd,
            self.was_kbd,
            work,
            &mut self.overlap,
            &mut self.pcm,
        );
        self.was_kbd = self.kbd;
    }
}

/// Buffers that hold nothing from one frame to the next, but for the noise.
pub struct Work {
    pub sides: [Side; 2],
    /// Spectrum of an LFE channel, which is not played.
    spare: [f32; FRAME],
    scratch: Scratch,
    random: u32,
}

impl Default for Work {
    fn default() -> Self {
        Self {
            sides: Default::default(),
            spare: [0.0; FRAME],
            scratch: Scratch::default(),
            random: 1,
        }
    }
}

/// The state of one channel set-up at one rate.
pub struct Core {
    pub rate_index: u8,
    pub config: u8,
    pub rate: u32,
    /// An SBR extension was seen: the stream is HE-AAC.
    pub sbr: bool,
    /// Frames in a row with bytes left over, up to `TIDY`.
    loose: u32,
    layout: Layout,
    mix: Vec<[f32; 2]>,
    pub channels: Vec<Channel>,
}

impl Core {
    pub fn new(rate_index: u8, rate: u32, config: u8) -> Self {
        let mut core = Self {
            rate_index,
            config,
            rate,
            sbr: false,
            loose: TIDY,
            layout: Layout::default(),
            mix: Vec::new(),
            channels: Vec::new(),
        };
        core.set_layout(Layout::fixed(config));
        core
    }

    fn set_layout(&mut self, layout: Layout) {
        if layout != self.layout {
            self.layout = layout;
            self.mix = layout.mix();
            self.channels.clear();
            self.channels.resize_with(layout.channels(), Channel::new);
        }
    }

    pub fn reset(&mut self) {
        for channel in &mut self.channels {
            *channel = Channel::new();
        }
    }

    /// Decodes one block up to its end mark. Nothing of an invalid block
    /// reaches the overlap. `after` is the number of bytes that follow the
    /// block in its frame, when known. More of them mean that damage led to a
    /// wrong end mark.
    pub fn block(
        &mut self,
        bits: &mut Bits,
        after: Option<usize>,
        work: &mut Work,
    ) -> Result<(), Error> {
        let mut used = 0;
        let mut sbr = false;
        loop {
            if bits.overrun() {
                return Err(Error::Invalid("frame too short"));
            }
            match bits.read(3) {
                kind @ (0 | 1) => {
                    let pair = kind == 1;
                    let tag = bits.read(4) as u8;
                    if self.layout.is_empty() {
                        self.set_layout(Layout::guess(pair));
                    }
                    let first = self
                        .layout
                        .claim(pair, tag, &mut used)
                        .ok_or(Error::Invalid("channel element"))?;
                    let end = first + 1 + usize::from(pair);
                    match self.channels.get_mut(first..end) {
                        Some([one]) => single(bits, self.rate_index, one, work)?,
                        Some([left, right]) => {
                            channel_pair(bits, self.rate_index, left, right, work)?;
                        }
                        _ => return Err(Error::Invalid("channel element")),
                    }
                }
                2 => return Err(Error::Unsupported("coupling channel")),
                3 => {
                    bits.skip(4);
                    let [side, _] = &mut work.sides;
                    side.parse(
                        bits,
                        self.rate_index,
                        false,
                        false,
                        &mut work.spare,
                        &mut work.random,
                    )?;
                }
                4 => {
                    bits.skip(4);
                    let align = bits.bit();
                    let mut count = bits.read(8);
                    if count == 255 {
                        count += bits.read(8);
                    }
                    if align {
                        bits.align();
                    }
                    bits.skip(8 * count);
                }
                5 => {
                    let layout = Layout::parse(bits)?;
                    // The header's configuration wins when it names one.
                    if self.config == 0 && layout != self.layout {
                        if used != 0 {
                            return Err(Error::Invalid("late program config"));
                        }
                        self.set_layout(layout);
                    }
                }
                6 => {
                    let mut count = bits.read(4);
                    if count == 15 {
                        count = (count + bits.read(8)).saturating_sub(1);
                    }
                    // Extension types SBR and SBR with CRC.
                    sbr |= count > 0 && matches!(bits.window() >> 28, 13 | 14);
                    bits.skip(8 * count);
                }
                _ => break,
            }
        }
        if bits.overrun() {
            return Err(Error::Invalid("frame too short"));
        }
        if !self.layout.complete(used) {
            return Err(Error::Invalid("missing channel"));
        }
        if !self.channels.iter().all(Channel::sane) {
            return Err(Error::Invalid("level"));
        }
        if let Some(after) = after {
            if bits.left() <= after {
                self.loose = 0;
            } else if self.loose < TIDY {
                self.loose += 1;
                return Err(Error::Invalid("bytes after the end mark"));
            }
        }
        for channel in &mut self.channels {
            channel.synthesize(&mut work.scratch);
        }
        self.sbr |= sbr;
        Ok(())
    }

    /// Replaces a lost block: the last one fades out under its own window and
    /// the next good one fades in.
    pub fn conceal(&mut self) {
        for channel in &mut self.channels {
            channel.pcm = channel.overlap;
            channel.overlap.fill(0.0);
        }
    }

    /// Interleaves the current block into `out`, which holds 2 * FRAME zeros.
    pub fn render(&self, out: &mut [f32]) {
        let limit = |x: f32| x.clamp(-PEAK, PEAK);
        let out = out.as_chunks_mut::<2>().0;
        match (self.channels.as_slice(), self.mix.as_slice()) {
            ([one], _) => {
                for (o, x) in out.iter_mut().zip(&one.pcm) {
                    *o = [limit(*x); 2];
                }
            }
            ([left, right], [[1.0, 0.0], [0.0, 1.0]]) => {
                for (o, (l, r)) in out.iter_mut().zip(left.pcm.iter().zip(&right.pcm)) {
                    *o = [limit(*l), limit(*r)];
                }
            }
            (channels, mix) => {
                for (channel, [left, right]) in channels.iter().zip(mix) {
                    for ([l, r], x) in out.iter_mut().zip(&channel.pcm) {
                        *l += x * left;
                        *r += x * right;
                    }
                }
                for [l, r] in out {
                    *l = limit(*l);
                    *r = limit(*r);
                }
            }
        }
    }
}

fn single(bits: &mut Bits, rate: u8, one: &mut Channel, work: &mut Work) -> Result<(), Error> {
    let [side, _] = &mut work.sides;
    side.parse(bits, rate, false, false, &mut one.spec, &mut work.random)?;
    side.apply_tns(&mut one.spec);
    one.set(&side.info);
    Ok(())
}

fn channel_pair(
    bits: &mut Bits,
    rate: u8,
    left: &mut Channel,
    right: &mut Channel,
    work: &mut Work,
) -> Result<(), Error> {
    let [a, b] = &mut work.sides;
    let mut mask = [false; MAX_BANDS];
    let mut mask_present = 0;
    let common = bits.bit();
    if common {
        a.info = Info::parse(bits, rate)?;
        b.info = a.info;
        mask_present = bits.read(2);
        match mask_present {
            0 => {}
            1 => {
                let count = a.info.groups() * a.info.max_sfb();
                for used in mask.iter_mut().take(count) {
                    *used = bits.bit();
                }
            }
            2 => mask.fill(true),
            _ => return Err(Error::Invalid("stereo mask")),
        }
    }
    a.parse(bits, rate, common, false, &mut left.spec, &mut work.random)?;
    b.parse(bits, rate, common, true, &mut right.spec, &mut work.random)?;
    stereo(a, b, &mask, mask_present == 1, left, right)?;
    a.apply_tns(&mut left.spec);
    b.apply_tns(&mut right.spec);
    left.set(&a.info);
    right.set(&b.info);
    Ok(())
}

/// Intensity, mid/side and shared noise. `inverts` is set when the mask was
/// sent band by band: only then does it flip the phase of intensity bands.
/// (ffmpeg also flips them when the mask says "all bands".)
fn stereo(
    a: &Side,
    b: &Side,
    mask: &[bool; MAX_BANDS],
    inverts: bool,
    left: &mut Channel,
    right: &mut Channel,
) -> Result<(), Error> {
    let same = a.info.same_bands(&b.info);
    b.info.each_run(|band, run| {
        let (Some(&book_a), Some(&book_b), Some(&used)) =
            (a.book.get(band), b.book.get(band), mask.get(band))
        else {
            return Err(Error::Invalid("band"));
        };
        let intensity = book_b >= INTENSITY;
        if !used && !intensity {
            return Ok(());
        }
        if intensity && !same {
            return Err(Error::Invalid("intensity without a shared window"));
        }
        let (Some(l), Some(r), Some(&gain_a), Some(&gain_b)) = (
            left.spec.get_mut(run.clone()),
            right.spec.get_mut(run),
            a.gain.get(band),
            b.gain.get(band),
        ) else {
            return Err(Error::Invalid("band"));
        };
        if intensity {
            let flip = (book_b == INTENSITY) != (used && inverts);
            let gain = if flip { -gain_b } else { gain_b };
            for (l, r) in l.iter().zip(r) {
                *r = l * gain;
            }
        } else if book_a == NOISE && book_b == NOISE {
            // The mask means the same noise in both channels.
            let gain = gain_b / gain_a;
            for (l, r) in l.iter().zip(r) {
                *r = l * gain;
            }
        } else if book_a < NOISE && book_b < NOISE {
            for (l, r) in l.iter_mut().zip(r) {
                (*l, *r) = (*l + *r, *l - *r);
            }
        }
        Ok(())
    })
}
