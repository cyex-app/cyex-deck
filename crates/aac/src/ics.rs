//! One individual_channel_stream: side information, Huffman decoding, inverse
//! quantisation and noise, and the TNS filter that runs after stereo.
use crate::{
    Error,
    bits::Bits,
    filterbank::{FRAME, Sequence, TABLES},
    huffman::*,
    simd::*,
    tables::{BANDS, Bands},
};

type Result<T> = std::result::Result<T, Error>;

/// 8 groups of 15 short bands is the most there can be.
pub const MAX_BANDS: usize = 128;
pub const NOISE: u8 = 13;
/// Out of phase; 15 is in phase.
pub const INTENSITY: u8 = 14;
const TNS_ORDER: usize = 12;

#[derive(Clone, Copy)]
pub struct Info {
    pub sequence: Sequence,
    pub kbd: bool,
    bands: &'static Bands,
    max_sfb: usize,
    groups: [usize; 8],
}

impl Default for Info {
    fn default() -> Self {
        Self {
            sequence: Sequence::Long,
            kbd: false,
            bands: &BANDS[0],
            max_sfb: 0,
            groups: [0; 8],
        }
    }
}

impl Info {
    /// ics_info(). `rate` is the sampling frequency index.
    pub fn parse(bits: &mut Bits, rate: u8) -> Result<Self> {
        let bands = BANDS
            .get(usize::from(rate))
            .ok_or(Error::Invalid("sampling rate"))?;
        bits.skip(1);
        let sequence = match bits.read(2) {
            0 => Sequence::Long,
            1 => Sequence::Start,
            2 => Sequence::Short,
            _ => Sequence::Stop,
        };
        let kbd = bits.bit();
        let mut groups = [0; 8];
        let max_sfb;
        if sequence == Sequence::Short {
            max_sfb = bits.read(4) as usize;
            let grouping = bits.read(7);
            let mut slots = groups.iter_mut();
            let mut length = 1;
            for window in (0..7).rev() {
                if grouping >> window & 1 == 1 {
                    length += 1;
                    continue;
                }
                if let Some(slot) = slots.next() {
                    *slot = length;
                }
                length = 1;
            }
            if let Some(slot) = slots.next() {
                *slot = length;
            }
        } else {
            max_sfb = bits.read(6) as usize;
            if bits.bit() {
                return Err(Error::Invalid("prediction in AAC-LC"));
            }
            groups = [1, 0, 0, 0, 0, 0, 0, 0];
        }
        let info = Self {
            sequence,
            kbd,
            bands,
            max_sfb,
            groups,
        };
        if max_sfb >= info.borders().len() {
            return Err(Error::Invalid("band count"));
        }
        Ok(info)
    }

    fn short(&self) -> bool {
        self.sequence == Sequence::Short
    }

    fn borders(&self) -> &'static [u16] {
        if self.short() {
            self.bands.short
        } else {
            self.bands.long
        }
    }

    pub fn groups(&self) -> usize {
        self.groups.iter().filter(|g| **g > 0).count()
    }

    pub fn max_sfb(&self) -> usize {
        self.max_sfb
    }

    /// Both channels cut the spectrum the same way.
    pub fn same_bands(&self, other: &Info) -> bool {
        self.short() == other.short()
            && self.max_sfb == other.max_sfb
            && self.groups == other.groups
    }

    /// Calls `f` with the band number (counted over the groups) and the
    /// coefficients, once per window of the group. This is bitstream order.
    #[inline(always)]
    pub fn each_run(
        &self,
        mut f: impl FnMut(usize, std::ops::Range<usize>) -> Result<()>,
    ) -> Result<()> {
        let (mut band, mut base) = (0, 0);
        for &windows in self.groups.iter().take_while(|g| **g > 0) {
            for borders in self.borders().windows(2).take(self.max_sfb) {
                let [low, high] = borders else { continue };
                for window in 0..windows {
                    let at = base + window * 128;
                    f(band, at + usize::from(*low)..at + usize::from(*high))?;
                }
                band += 1;
            }
            base += windows * 128;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
struct Filter {
    window: usize,
    low_sfb: usize,
    high_sfb: usize,
    backward: bool,
    lpc: [V; TNS_ORDER / 4],
}

/// Side information of one channel for one frame.
pub struct Side {
    pub info: Info,
    /// Codebook by band number.
    pub book: [u8; MAX_BANDS],
    /// Linear gain by band number: scalefactor, noise level or intensity.
    pub gain: [f32; MAX_BANDS],
    filters: [Filter; 8],
    filter_count: usize,
}

impl Default for Side {
    fn default() -> Self {
        Self {
            info: Info::default(),
            book: [0; MAX_BANDS],
            gain: [0.0; MAX_BANDS],
            filters: [Filter::default(); 8],
            filter_count: 0,
        }
    }
}

/// 2^(e/4), limited to what an f32 holds without becoming zero or infinite.
fn quarter_power(e: i32) -> f32 {
    let e = e.clamp(-480, 480);
    let whole = (127 + (e >> 2)).clamp(1, 254) as u32;
    let part = match e & 3 {
        0 => 1.0,
        1 => 1.189_207_1,
        2 => std::f32::consts::SQRT_2,
        _ => 1.681_792_8,
    };
    f32::from_bits(whole << 23) * part
}

impl Side {
    /// individual_channel_stream() into `spec`. `info` is already set when the
    /// channel pair shares one window. `right` allows the intensity books.
    pub fn parse(
        &mut self,
        bits: &mut Bits,
        rate: u8,
        common: bool,
        right: bool,
        spec: &mut [f32; FRAME],
        random: &mut u32,
    ) -> Result<()> {
        let global = bits.read(8) as i32;
        if !common {
            self.info = Info::parse(bits, rate)?;
        }
        self.sections(bits, right)?;
        self.scalefactors(bits, global)?;
        let pulse = if bits.bit() {
            if self.info.short() {
                return Err(Error::Invalid("pulses in a short block"));
            }
            Some(Pulse::parse(bits, self.info.borders())?)
        } else {
            None
        };
        self.filter_count = 0;
        if bits.bit() {
            self.tns(bits)?;
        }
        if bits.bit() {
            return Err(Error::Invalid("gain control in AAC-LC"));
        }
        if bits.overrun() {
            return Err(Error::Invalid("frame too short"));
        }
        self.spectrum(bits, spec, random)?;
        if let Some(pulse) = pulse {
            self.add_pulses(&pulse, spec);
        }
        if bits.overrun() {
            return Err(Error::Invalid("frame too short"));
        }
        Ok(())
    }

    fn sections(&mut self, bits: &mut Bits, right: bool) -> Result<()> {
        let width = if self.info.short() { 3 } else { 5 };
        let escape = (1 << width) - 1;
        let bands = self.info.max_sfb;
        for group in 0..self.info.groups() {
            let mut at = 0;
            while at < bands {
                let book = bits.read(4) as u8;
                if book == 12 || (book >= INTENSITY && !right) {
                    return Err(Error::Invalid("codebook"));
                }
                let mut length = 0;
                loop {
                    let part = bits.read(width) as usize;
                    length += part;
                    if part != escape || length > bands {
                        break;
                    }
                }
                if bits.overrun() {
                    return Err(Error::Invalid("frame too short"));
                }
                let first = group * bands + at;
                at += length;
                if at > bands {
                    return Err(Error::Invalid("section length"));
                }
                self.book
                    .get_mut(first..first + length)
                    .ok_or(Error::Invalid("section length"))?
                    .fill(book);
            }
        }
        Ok(())
    }

    fn scalefactors(&mut self, bits: &mut Bits, global: i32) -> Result<()> {
        let mut scale = global;
        let mut noise = global - 90;
        let mut noise_started = false;
        let mut position = 0;
        let count = self.info.groups() * self.info.max_sfb;
        for (book, gain) in self.book.iter().zip(&mut self.gain).take(count) {
            let mut delta = || {
                let (symbol, length) = SCALEFACTOR.decode(bits.window());
                bits.skip(length);
                symbol as i32 - 60
            };
            let exponent = match *book {
                0 => {
                    *gain = 0.0;
                    continue;
                }
                NOISE if !noise_started => {
                    noise_started = true;
                    noise += bits.read(9) as i32 - 256;
                    noise
                }
                NOISE => {
                    noise += delta();
                    noise
                }
                INTENSITY.. => {
                    position += delta();
                    -position
                }
                _ => {
                    scale += delta();
                    if !(0..256).contains(&scale) {
                        return Err(Error::Invalid("scalefactor"));
                    }
                    scale - 100
                }
            };
            *gain = quarter_power(exponent);
        }
        Ok(())
    }

    fn tns(&mut self, bits: &mut Bits) -> Result<()> {
        let short = self.info.short();
        let (count_bits, length_bits, order_bits, max_order, windows, limit) = if short {
            (1, 4, 3, 7, 8, self.info.bands.tns_short)
        } else {
            (2, 6, 5, TNS_ORDER, 1, self.info.bands.tns_long)
        };
        let limit = limit.min(self.info.max_sfb);
        let mut slots = self.filters.iter_mut();
        for window in 0..windows {
            let count = bits.read(count_bits);
            if count == 0 {
                continue;
            }
            let fine = bits.bit();
            let mut bottom = self.info.borders().len() - 1;
            for _ in 0..count {
                let top = bottom;
                bottom = top.saturating_sub(bits.read(length_bits) as usize);
                let order = bits.read(order_bits) as usize;
                if order == 0 {
                    continue;
                }
                if order > max_order {
                    return Err(Error::Invalid("TNS order"));
                }
                let backward = bits.bit();
                let width = 3 + u32::from(fine) - u32::from(bits.bit());
                let table = if fine { &TABLES.tns[1] } else { &TABLES.tns[0] };
                // Reflection coefficients to a direct form filter.
                let mut lpc = [0.0; TNS_ORDER];
                for m in 0..order {
                    let raw = bits.read(width);
                    let sign = 1 << (width - 1);
                    let index = ((raw ^ sign).wrapping_sub(sign) & 15) as usize;
                    let k = table.get(index).copied().unwrap_or(0.0);
                    let old = lpc;
                    for (a, b) in lpc.iter_mut().zip(old.iter().take(m).rev()) {
                        *a += k * b;
                    }
                    if let Some(a) = lpc.get_mut(m) {
                        *a = k;
                    }
                }
                let slot = slots.next().ok_or(Error::Invalid("TNS filters"))?;
                let mut filter = Filter {
                    window,
                    low_sfb: bottom.min(limit),
                    high_sfb: top.min(limit),
                    backward,
                    lpc: Default::default(),
                };
                for (v, part) in filter.lpc.iter_mut().zip(lpc.as_chunks::<4>().0) {
                    *v = *part;
                }
                *slot = filter;
                self.filter_count += 1;
            }
        }
        Ok(())
    }

    fn spectrum(&self, bits: &mut Bits, spec: &mut [f32; FRAME], random: &mut u32) -> Result<()> {
        spec.fill(0.0);
        let power = TABLES.power.as_slice();
        self.info.each_run(|band, run| {
            let (Some(out), Some(&book), Some(&gain)) =
                (spec.get_mut(run), self.book.get(band), self.gain.get(band))
            else {
                return Err(Error::Invalid("band"));
            };
            match book {
                1 => signed_fours(bits, &BOOK1, gain, out),
                2 => signed_fours(bits, &BOOK2, gain, out),
                3 => fours(bits, &BOOK3, gain, out),
                4 => fours(bits, &BOOK4, gain, out),
                5 => signed_pairs(bits, &BOOK5, gain, out),
                6 => signed_pairs(bits, &BOOK6, gain, out),
                7 => pairs::<8>(bits, &BOOK7, gain, power, out),
                8 => pairs::<8>(bits, &BOOK8, gain, power, out),
                9 => pairs::<13>(bits, &BOOK9, gain, power, out),
                10 => pairs::<13>(bits, &BOOK10, gain, power, out),
                11 => return escaped_pairs(bits, gain, power, out),
                NOISE => noise(random, gain, out),
                // Zero, and intensity, which the stereo step fills in.
                _ => {}
            }
            Ok(())
        })
    }

    fn add_pulses(&self, pulse: &Pulse, spec: &mut [f32; FRAME]) {
        for &(at, amplitude) in pulse.items.iter().take(pulse.count) {
            let band = self
                .info
                .borders()
                .iter()
                .skip(1)
                .position(|b| at < usize::from(*b));
            let Some(band) = band.filter(|b| *b < self.info.max_sfb) else {
                continue;
            };
            let (Some(1..=11), Some(&gain), Some(x)) =
                (self.book.get(band), self.gain.get(band), spec.get_mut(at))
            else {
                continue;
            };
            // Back to the quantised value, which is exact after rounding.
            let level = (x.abs() / gain).powf(0.75).round() as i32;
            let level = if *x > 0.0 {
                level + amplitude
            } else {
                -level - amplitude
            };
            let power = TABLES.power.get(level.unsigned_abs() as usize);
            *x = power.copied().unwrap_or(0.0) * gain * level.signum() as f32;
        }
    }

    /// The all-pole filters over the finished spectrum.
    pub fn apply_tns(&self, spec: &mut [f32; FRAME]) {
        let borders = self.info.borders();
        for filter in self.filters.iter().take(self.filter_count) {
            let border =
                |sfb: usize| filter.window * 128 + borders.get(sfb).map_or(0, |b| usize::from(*b));
            let run = border(filter.low_sfb)..border(filter.high_sfb);
            let Some(run) = spec.get_mut(run) else {
                continue;
            };
            let mut state = [[0.0; 4]; 3];
            if filter.backward {
                for x in run.iter_mut().rev() {
                    all_pole(x, &filter.lpc, &mut state);
                }
            } else {
                for x in run {
                    all_pole(x, &filter.lpc, &mut state);
                }
            }
        }
    }
}

/// y = x - sum of a[i] * y[-1-i], in transposed form.
#[inline(always)]
fn all_pole(x: &mut f32, [a, b, c]: &[V; 3], state: &mut [V; 3]) {
    let [[now, s1, s2, s3], [s4, s5, s6, s7], [s8, s9, s10, s11]] = *state;
    let y = *x - now;
    *x = y;
    let y = [y; 4];
    *state = [
        add(mul(*a, y), [s1, s2, s3, s4]),
        add(mul(*b, y), [s5, s6, s7, s8]),
        add(mul(*c, y), [s9, s10, s11, 0.0]),
    ];
}

struct Pulse {
    count: usize,
    /// Coefficient and amplitude.
    items: [(usize, i32); 4],
}

impl Pulse {
    fn parse(bits: &mut Bits, borders: &[u16]) -> Result<Self> {
        let count = bits.read(2) as usize + 1;
        let start = bits.read(6) as usize;
        if start + 1 >= borders.len() {
            return Err(Error::Invalid("pulse position"));
        }
        let mut at = borders.get(start).map_or(0, |b| usize::from(*b));
        let mut items = [(0, 0); 4];
        for item in items.iter_mut().take(count) {
            at += bits.read(5) as usize;
            if at >= FRAME {
                return Err(Error::Invalid("pulse position"));
            }
            *item = (at, bits.read(4) as i32);
        }
        Ok(Self { count, items })
    }
}

const P2: f32 = 2.519_842_1;
const P3: f32 = 4.326_749;
const P4: f32 = 6.349_604;
static SIGNED_PAIR: [f32; 9] = [-P4, -P3, -P2, -1.0, 0.0, 1.0, P2, P3, P4];
static SIGNED_FOUR: [[f32; 4]; 81] = four([-1.0, 0.0, 1.0]);
static FOUR: [[f32; 4]; 81] = four([0.0, 1.0, P2]);

/// Base 3 digits of the symbol, first value in the top digit.
// Runs in the compiler only: a wrong index is a build error, never a panic.
#[allow(clippy::indexing_slicing)]
const fn four(value: [f32; 3]) -> [[f32; 4]; 81] {
    let mut out = [[0.0; 4]; 81];
    let mut i = 0;
    while i < 81 {
        out[i] = [
            value[i / 27],
            value[i / 9 % 3],
            value[i / 3 % 3],
            value[i % 3],
        ];
        i += 1;
    }
    out
}

/// Applies the next sign bit of `signs`, which only non-zero values have.
#[inline(always)]
fn sign(magnitude: f32, signs: &mut u32) -> f32 {
    let value = f32::from_bits(magnitude.to_bits() ^ (*signs & 0x8000_0000));
    *signs <<= u32::from(magnitude != 0.0);
    value
}

fn signed_fours(bits: &mut Bits, book: &Book, gain: f32, out: &mut [f32]) {
    for q in out.as_chunks_mut::<4>().0 {
        let (symbol, length) = book.decode(bits.window());
        bits.skip(length);
        let v = SIGNED_FOUR.get(symbol).copied().unwrap_or_default();
        *q = mul(v, [gain; 4]);
    }
}

fn fours(bits: &mut Bits, book: &Book, gain: f32, out: &mut [f32]) {
    for q in out.as_chunks_mut::<4>().0 {
        // At most 16 bits of code and 4 of sign.
        let window = bits.window();
        let (symbol, length) = book.decode(window);
        let [a, b, c, d] = FOUR.get(symbol).copied().unwrap_or_default();
        let mut signs = window.checked_shl(length).unwrap_or(0);
        let v = [
            sign(a, &mut signs),
            sign(b, &mut signs),
            sign(c, &mut signs),
            sign(d, &mut signs),
        ];
        let used = [a, b, c, d].map(|x| u32::from(x != 0.0));
        bits.skip(length + used.iter().sum::<u32>());
        *q = mul(v, [gain; 4]);
    }
}

fn signed_pairs(bits: &mut Bits, book: &Book, gain: f32, out: &mut [f32]) {
    for q in out.as_chunks_mut::<2>().0 {
        let (symbol, length) = book.decode(bits.window());
        bits.skip(length);
        *q = [symbol / 9, symbol % 9].map(|i| SIGNED_PAIR.get(i).copied().unwrap_or(0.0) * gain);
    }
}

fn pairs<const W: usize>(bits: &mut Bits, book: &Book, gain: f32, power: &[f32], out: &mut [f32]) {
    for q in out.as_chunks_mut::<2>().0 {
        // At most 15 bits of code and 2 of sign.
        let window = bits.window();
        let (symbol, length) = book.decode(window);
        let [a, b] = [symbol / W, symbol % W].map(|i| power.get(i).copied().unwrap_or(0.0));
        let mut signs = window.checked_shl(length).unwrap_or(0);
        *q = [sign(a, &mut signs) * gain, sign(b, &mut signs) * gain];
        bits.skip(length + u32::from(a != 0.0) + u32::from(b != 0.0));
    }
}

fn escaped_pairs(bits: &mut Bits, gain: f32, power: &[f32], out: &mut [f32]) -> Result<()> {
    for q in out.as_chunks_mut::<2>().0 {
        let window = bits.window();
        let (symbol, length) = BOOK11.decode(window);
        let mut level = [symbol / 17, symbol % 17];
        let used = level.map(|x| u32::from(x != 0));
        let mut signs = window.checked_shl(length).unwrap_or(0);
        bits.skip(length + used.iter().sum::<u32>());
        for x in level.iter_mut().filter(|x| **x == 16) {
            // N ones, a zero, then N + 4 bits.
            let ones = bits.window().leading_ones();
            if ones > 8 {
                return Err(Error::Invalid("escape value"));
            }
            bits.skip(ones + 1);
            *x = (1 << (ones + 4)) + bits.read(ones + 4) as usize;
        }
        let [a, b] = level.map(|i| power.get(i).copied().unwrap_or(0.0));
        *q = [sign(a, &mut signs) * gain, sign(b, &mut signs) * gain];
    }
    Ok(())
}

/// Perceptual noise substitution: random values with the energy `gain`².
fn noise(random: &mut u32, gain: f32, out: &mut [f32]) {
    let mut energy = 0.0;
    for x in out.iter_mut() {
        *random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *x = *random as i32 as f32 * (1.0 / 2_147_483_648.0);
        energy += *x * *x;
    }
    let scale = gain / energy.max(f32::MIN_POSITIVE).sqrt();
    for x in out {
        *x *= scale;
    }
}
