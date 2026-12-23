//! The other direction for the tests: a reference MDCT in double precision and
//! a writer for every element of the bitstream. Nothing here is shared with the
//! decoder but the normative tables.
use crate::{filterbank::Sequence, tables::*};
use std::f64::consts::PI;

pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// 0 to n - 1.
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 33) as usize) % n
    }

    /// low to high, both included.
    pub fn range(&mut self, low: i32, high: i32) -> i32 {
        low + self.below((high - low + 1) as usize) as i32
    }

    /// -1 to 1.
    pub fn real(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

pub fn codes(book: u8) -> (&'static [u8], &'static [u32]) {
    match book {
        0 => (&SCALEFACTOR_LENGTHS, &SCALEFACTOR_CODES),
        1 => (&BOOK1_LENGTHS, &BOOK1_CODES),
        2 => (&BOOK2_LENGTHS, &BOOK2_CODES),
        3 => (&BOOK3_LENGTHS, &BOOK3_CODES),
        4 => (&BOOK4_LENGTHS, &BOOK4_CODES),
        5 => (&BOOK5_LENGTHS, &BOOK5_CODES),
        6 => (&BOOK6_LENGTHS, &BOOK6_CODES),
        7 => (&BOOK7_LENGTHS, &BOOK7_CODES),
        8 => (&BOOK8_LENGTHS, &BOOK8_CODES),
        9 => (&BOOK9_LENGTHS, &BOOK9_CODES),
        10 => (&BOOK10_LENGTHS, &BOOK10_CODES),
        _ => (&BOOK11_LENGTHS, &BOOK11_CODES),
    }
}

// ------------------------------------------------------------ analysis

/// The windows by their definition, not taken from the decoder.
fn slope(m: usize, kbd: bool) -> Vec<f64> {
    if !kbd {
        return (0..m)
            .map(|n| (PI * (n as f64 + 0.5) / (2 * m) as f64).sin())
            .collect();
    }
    let alpha = if m == 128 { 6.0 } else { 4.0 };
    let bessel = |x: f64| {
        let mut factorial = 1.0;
        (0..60)
            .map(|k: i32| {
                factorial *= f64::from(k.max(1));
                ((x / 2.0).powi(k) / factorial).powi(2)
            })
            .sum::<f64>()
    };
    let w: Vec<f64> = (0..=m)
        .map(|n| {
            let at = 2.0 * n as f64 / m as f64 - 1.0;
            bessel(PI * alpha * (1.0 - at * at).max(0.0).sqrt())
        })
        .collect();
    let total: f64 = w.iter().sum();
    let mut sum = 0.0;
    w.iter()
        .take(m)
        .map(|w| {
            sum += w;
            (sum / total).sqrt()
        })
        .collect()
}

/// The 2048-sample window of a long block.
fn long_window(sequence: Sequence, was_kbd: bool, kbd: bool) -> Vec<f64> {
    let half = |edge: bool, kbd: bool| {
        if !edge {
            return slope(1024, kbd);
        }
        let mut v = vec![0.0; 448];
        v.extend(slope(128, kbd));
        v.resize(1024, 1.0);
        v
    };
    let mut window = half(sequence == Sequence::Stop, was_kbd);
    window.extend(half(sequence == Sequence::Start, kbd).into_iter().rev());
    window
}

/// Forward MDCT, X[k] = 2 * sum of z[n] cos(2 pi / N (n + n0)(k + 1/2)).
fn mdct(z: &[f64]) -> Vec<f64> {
    let n = z.len();
    (0..n / 2)
        .map(|k| {
            let term = |(i, z): (usize, &f64)| {
                let turn = ((4 * i + 2 + n) * (2 * k + 1)) % (8 * n);
                z * (2.0 * PI * turn as f64 / (8 * n) as f64).cos()
            };
            2.0 * z.iter().enumerate().map(term).sum::<f64>()
        })
        .collect()
}

/// Spectrum of the block whose 2048 inputs are `x`, in 16-bit scale.
pub fn analyse(x: &[f64], sequence: Sequence, was_kbd: bool, kbd: bool) -> Vec<f64> {
    let apply = |x: &[f64], window: &[f64]| -> Vec<f64> {
        let scaled = x.iter().zip(window).map(|(x, w)| x * w * 32768.0);
        mdct(&scaled.collect::<Vec<_>>())
    };
    if sequence != Sequence::Short {
        return apply(x, &long_window(sequence, was_kbd, kbd));
    }
    let mut spec = vec![];
    for block in 0..8 {
        let mut window = slope(128, if block == 0 { was_kbd } else { kbd });
        window.extend(slope(128, kbd).into_iter().rev());
        spec.extend(apply(&x[448 + 128 * block..][..256], &window));
    }
    spec
}

/// Legal order of blocks, with every change of sequence and shape.
pub fn sequences() -> Vec<(Sequence, bool)> {
    use Sequence::*;
    vec![
        (Long, false),
        (Long, true),
        (Start, false),
        (Short, true),
        (Short, false),
        (Stop, true),
        (Start, true),
        (Short, true),
        (Stop, false),
        (Long, false),
        (Start, true),
        (Short, false),
        (Stop, true),
        (Long, true),
        (Long, false),
    ]
}

// ------------------------------------------------------------- bits

#[derive(Default)]
pub struct Writer {
    bytes: Vec<u8>,
    bits: usize,
}

impl Writer {
    pub fn put(&mut self, value: u32, count: u32) {
        assert!(u64::from(value) < 1u64 << count, "{value} in {count} bits");
        for i in (0..count).rev() {
            if self.bits.is_multiple_of(8) {
                self.bytes.push(0);
            }
            let last = self.bytes.last_mut().unwrap();
            *last |= ((value >> i & 1) as u8) << (7 - self.bits % 8);
            self.bits += 1;
        }
    }

    fn code(&mut self, book: u8, symbol: usize) {
        let (lengths, codes) = codes(book);
        self.put(codes[symbol], u32::from(lengths[symbol]));
    }

    pub fn align(&mut self) {
        while !self.bits.is_multiple_of(8) {
            self.put(0, 1);
        }
    }
}

#[derive(Clone)]
pub struct Tns {
    pub window: usize,
    pub length: u32,
    pub backward: bool,
    pub fine: bool,
    pub compress: bool,
    pub coefficients: Vec<i32>,
}

/// One channel, as an encoder would have it before writing.
#[derive(Clone)]
pub struct Channel {
    pub sequence: Sequence,
    pub kbd: bool,
    pub max_sfb: usize,
    /// Windows per group; [1] for a long block.
    pub groups: Vec<usize>,
    pub global: i32,
    /// By band over the groups.
    pub book: Vec<u8>,
    /// Scalefactor, noise level or intensity position.
    pub scale: Vec<i32>,
    /// Quantised values at their place in the spectrum.
    pub level: Vec<i32>,
    /// First band, then offset and amplitude of each.
    pub pulse: Option<(u32, Vec<(u32, u32)>)>,
    pub tns: Vec<Tns>,
}

impl Channel {
    pub fn long(max_sfb: usize) -> Self {
        Self {
            sequence: Sequence::Long,
            kbd: false,
            max_sfb,
            groups: vec![1],
            global: 100,
            book: vec![0; max_sfb],
            scale: vec![100; max_sfb],
            level: vec![0; 1024],
            pulse: None,
            tns: vec![],
        }
    }

    pub fn short(max_sfb: usize, groups: &[usize]) -> Self {
        assert_eq!(groups.iter().sum::<usize>(), 8);
        Self {
            sequence: Sequence::Short,
            groups: groups.to_vec(),
            book: vec![0; max_sfb * groups.len()],
            scale: vec![100; max_sfb * groups.len()],
            ..Self::long(max_sfb)
        }
    }

    fn is_short(&self) -> bool {
        self.sequence == Sequence::Short
    }

    /// (band, coefficients) in bitstream order, at 44,1 and 48 kHz.
    pub fn runs(&self) -> Vec<(usize, std::ops::Range<usize>)> {
        let borders = if self.is_short() {
            BANDS[3].short
        } else {
            BANDS[3].long
        };
        let mut runs = vec![];
        let (mut base, mut band) = (0, 0);
        for windows in &self.groups {
            for sfb in borders.windows(2).take(self.max_sfb) {
                for window in 0..*windows {
                    let at = base + 128 * window;
                    runs.push((band, at + usize::from(sfb[0])..at + usize::from(sfb[1])));
                }
                band += 1;
            }
            base += 128 * windows;
        }
        runs
    }

    /// Dequantised by the formula of the standard; noise and intensity stay 0.
    pub fn expected(&self) -> Vec<f64> {
        let mut spec = vec![0.0; 1024];
        for (band, run) in self.runs() {
            if !(1..=11).contains(&self.book[band]) {
                continue;
            }
            let gain = 2f64.powf(f64::from(self.scale[band] - 100) / 4.0);
            for i in run {
                let q = f64::from(self.level[i]);
                spec[i] = q.signum() * q.abs().powf(4.0 / 3.0) * gain;
            }
        }
        spec
    }

    fn info(&self, w: &mut Writer) {
        w.put(0, 1);
        w.put(self.sequence as u32, 2);
        w.put(u32::from(self.kbd), 1);
        if self.is_short() {
            w.put(self.max_sfb as u32, 4);
            let mut bits = vec![];
            for (i, group) in self.groups.iter().enumerate() {
                if i > 0 {
                    bits.push(0);
                }
                bits.extend(vec![1; group - 1]);
            }
            assert_eq!(bits.len(), 7);
            bits.iter().for_each(|b| w.put(*b, 1));
        } else {
            w.put(self.max_sfb as u32, 6);
            w.put(0, 1);
        }
    }

    pub fn write(&self, w: &mut Writer, common: bool) {
        w.put(self.global as u32, 8);
        if !common {
            self.info(w);
        }
        let width = if self.is_short() { 3 } else { 5 };
        let escape = (1 << width) - 1;
        for group in 0..self.groups.len() {
            let books = &self.book[group * self.max_sfb..][..self.max_sfb];
            for section in books.chunk_by(|a, b| a == b) {
                w.put(u32::from(section[0]), 4);
                let mut left = section.len() as u32;
                while left >= escape {
                    w.put(escape, width);
                    left -= escape;
                }
                w.put(left, width);
            }
        }
        let (mut scale, mut position) = (self.global, 0);
        let mut noise = None;
        for (book, value) in self.book.iter().zip(&self.scale) {
            let last = match book {
                0 => continue,
                13 => match &mut noise {
                    None => {
                        w.put((value - (self.global - 90) + 256) as u32, 9);
                        noise = Some(*value);
                        continue;
                    }
                    Some(last) => last,
                },
                14 | 15 => &mut position,
                _ => &mut scale,
            };
            w.code(0, (value - *last + 60) as usize);
            *last = *value;
        }
        w.put(u32::from(self.pulse.is_some()), 1);
        if let Some((start, pulses)) = &self.pulse {
            w.put(pulses.len() as u32 - 1, 2);
            w.put(*start, 6);
            for (offset, amplitude) in pulses {
                w.put(*offset, 5);
                w.put(*amplitude, 4);
            }
        }
        w.put(u32::from(!self.tns.is_empty()), 1);
        if !self.tns.is_empty() {
            self.write_tns(w);
        }
        w.put(0, 1);
        for (band, run) in self.runs() {
            write_levels(w, self.book[band], &self.level[run]);
        }
    }

    fn write_tns(&self, w: &mut Writer) {
        let short = self.is_short();
        let (count, length, order) = if short { (1, 4, 3) } else { (2, 6, 5) };
        for window in 0..self.groups.iter().sum::<usize>() {
            let filters: Vec<_> = self.tns.iter().filter(|t| t.window == window).collect();
            w.put(filters.len() as u32, count);
            let Some(first) = filters.first() else {
                continue;
            };
            w.put(u32::from(first.fine), 1);
            for filter in filters {
                w.put(filter.length, length);
                w.put(filter.coefficients.len() as u32, order);
                if filter.coefficients.is_empty() {
                    continue;
                }
                w.put(u32::from(filter.backward), 1);
                w.put(u32::from(filter.compress), 1);
                let width = 3 + u32::from(filter.fine) - u32::from(filter.compress);
                for c in &filter.coefficients {
                    w.put(*c as u32 & ((1 << width) - 1), width);
                }
            }
        }
    }
}

/// Values as digits of one symbol, the first in the top digit.
fn symbol(values: impl Iterator<Item = i32>, base: i32) -> usize {
    let digits = values.inspect(|v| assert!((0..base).contains(v)));
    digits.fold(0, |n, v| n * base + v) as usize
}

fn write_signs(w: &mut Writer, levels: &[i32]) {
    for v in levels.iter().filter(|v| **v != 0) {
        w.put(u32::from(*v < 0), 1);
    }
}

fn write_levels(w: &mut Writer, book: u8, levels: &[i32]) {
    let size = |v: &i32| v.abs();
    match book {
        1 | 2 => {
            for q in levels.chunks(4) {
                w.code(book, symbol(q.iter().map(|v| v + 1), 3));
            }
        }
        3 | 4 => {
            for q in levels.chunks(4) {
                w.code(book, symbol(q.iter().map(size), 3));
                write_signs(w, q);
            }
        }
        5 | 6 => {
            for q in levels.chunks(2) {
                w.code(book, symbol(q.iter().map(|v| v + 4), 9));
            }
        }
        7..=10 => {
            for q in levels.chunks(2) {
                let base = if book < 9 { 8 } else { 13 };
                w.code(book, symbol(q.iter().map(size), base));
                write_signs(w, q);
            }
        }
        11 => {
            for q in levels.chunks(2) {
                w.code(11, symbol(q.iter().map(|v| v.abs().min(16)), 17));
                write_signs(w, q);
                for v in q.iter().map(|v| v.unsigned_abs()).filter(|v| *v >= 16) {
                    let ones = v.ilog2() - 4;
                    w.put(((1 << ones) - 1) << 1, ones + 1);
                    w.put(v - (1 << (ones + 4)), ones + 4);
                }
            }
        }
        _ => {}
    }
}

/// Largest level of a book.
pub fn largest(book: u8) -> i32 {
    match book {
        1 | 2 => 1,
        3 | 4 => 2,
        5 | 6 => 4,
        7 | 8 => 7,
        9 | 10 => 12,
        11 => 8191,
        _ => 0,
    }
}

// ----------------------------------------------------------- frames

pub fn write_single(w: &mut Writer, channel: &Channel) {
    w.put(0, 3);
    w.put(0, 4);
    channel.write(w, false);
}

pub fn single(channel: &Channel) -> Writer {
    let mut w = Writer::default();
    write_single(&mut w, channel);
    w
}

/// `mask`: None for separate windows, else mask mode and the bands' flags.
pub fn write_pair(w: &mut Writer, l: &Channel, r: &Channel, mask: Option<(u32, &[bool])>) {
    w.put(1, 3);
    w.put(0, 4);
    w.put(u32::from(mask.is_some()), 1);
    if let Some((mode, flags)) = mask {
        l.info(w);
        w.put(mode, 2);
        if mode == 1 {
            assert_eq!(flags.len(), l.book.len());
            flags.iter().for_each(|f| w.put(u32::from(*f), 1));
        }
    }
    l.write(w, mask.is_some());
    r.write(w, mask.is_some());
}

/// Raw data blocks (without end mark) to one ADTS frame.
pub fn adts(blocks: Vec<Writer>, rate_index: u8, config: u8, crc: bool) -> Vec<u8> {
    let count = blocks.len();
    let mut body = vec![];
    let mut starts = vec![];
    for mut block in blocks {
        starts.push(body.len());
        block.put(7, 3);
        block.align();
        body.extend(block.bytes);
        if crc && count > 1 {
            body.extend([0xaa, 0x55]);
        }
    }
    let mut w = Writer::default();
    w.put(0xfff, 12);
    w.put(u32::from(!crc), 4);
    w.put(1, 2);
    w.put(u32::from(rate_index), 4);
    w.put(0, 1);
    w.put(u32::from(config), 3);
    w.put(0, 4);
    let head = if crc { 7 + 2 * count } else { 7 };
    w.put((head + body.len()) as u32, 13);
    w.put(0x7ff, 11);
    w.put(count as u32 - 1, 2);
    if crc {
        starts.iter().skip(1).for_each(|s| w.put(*s as u32, 16));
        w.put(0x1234, 16);
    }
    w.bytes.extend(body);
    w.bytes
}

pub fn mono_frame(channel: &Channel) -> Vec<u8> {
    adts(vec![single(channel)], 3, 1, false)
}

pub fn stereo_frame(l: &Channel, r: &Channel, mask: Option<(u32, &[bool])>) -> Vec<u8> {
    let mut w = Writer::default();
    write_pair(&mut w, l, r, mask);
    adts(vec![w], 3, 2, false)
}

// ---------------------------------------------------------- content

/// Random legal content in books 0 to 11.
pub fn fill(random: &mut Random, channel: &mut Channel) {
    for (book, scale) in channel.book.iter_mut().zip(&mut channel.scale) {
        *book = random.below(12) as u8;
        *scale = 100 + random.range(-30, 30);
    }
    for (band, run) in channel.runs() {
        let most = largest(channel.book[band]);
        for level in &mut channel.level[run] {
            // One line in 200 uses the whole range of the escape book.
            let most = match random.below(200) {
                0 => most,
                _ => most.min(20),
            };
            *level = random.range(-most, most);
        }
    }
}

/// `strength` limits the coefficients: 2 gives a tame filter, 8 any.
pub fn random_tns(random: &mut Random, short: bool, strength: i32) -> Vec<Tns> {
    let mut out = vec![];
    for window in 0..if short { 8 } else { 1 } {
        let fine = random.below(2) == 1;
        for _ in 0..random.below(if short { 2 } else { 4 }) {
            let compress = random.below(2) == 1;
            let most = (1 << (2 + u32::from(fine) - u32::from(compress))) - 1;
            let most = strength.min(most);
            let order = random.below(if short { 8 } else { 13 });
            out.push(Tns {
                window,
                length: random.below(if short { 16 } else { 40 }) as u32,
                backward: random.below(2) == 1,
                fine,
                compress,
                coefficients: (0..order).map(|_| random.range(-most, most)).collect(),
            });
        }
    }
    out
}

/// Frames that use every tool, for the damage test.
pub fn rich_frames(count: usize) -> Vec<Vec<u8>> {
    let mut random = Random(41);
    let mut frames = vec![];
    for _ in 0..count {
        use Sequence::*;
        let sequence = [Long, Start, Short, Stop][random.below(4)];
        let short = sequence == Short;
        let mut l = if short {
            let groups: [&[usize]; 3] = [&[1; 8], &[8], &[2, 3, 3]];
            Channel::short(14, groups[random.below(3)])
        } else {
            Channel::long(49)
        };
        l.sequence = sequence;
        l.kbd = random.below(2) == 1;
        let mut r = l.clone();
        let strength = if random.below(4) == 0 { 8 } else { 2 };
        for c in [&mut l, &mut r] {
            fill(&mut random, c);
            for (book, scale) in c.book.iter_mut().zip(&mut c.scale) {
                if random.below(4) == 0 {
                    *book = 13;
                    *scale = random.range(0, 30);
                }
            }
            c.tns = random_tns(&mut random, short, strength);
        }
        for (book, scale) in r.book.iter_mut().zip(&mut r.scale) {
            if random.below(4) == 0 {
                *book = 14 + random.below(2) as u8;
                *scale = random.range(-30, 30);
            }
        }
        if !short {
            l.pulse = Some((2, vec![(3, 4), (5, 6)]));
        }
        let flags: Vec<bool> = l.book.iter().map(|_| random.below(2) == 1).collect();
        let mode = random.below(3) as u32;
        frames.push(stereo_frame(&l, &r, Some((mode, &flags))));
    }
    frames
}

/// Quantises a spectrum with book 11 at one scalefactor.
fn quantise(spec: &[f64], sequence: Sequence, kbd: bool, scale: i32) -> Channel {
    let mut c = if sequence == Sequence::Short {
        Channel::short(14, &[1; 8])
    } else {
        Channel::long(49)
    };
    c.sequence = sequence;
    c.kbd = kbd;
    c.book.fill(11);
    c.scale.fill(scale);
    c.global = scale;
    let gain = 2f64.powf(f64::from(scale - 100) / 4.0);
    for (q, x) in c.level.iter_mut().zip(spec) {
        let size = (x.abs() / gain).powf(0.75).round();
        assert!(size < 8192.0, "scalefactor too low");
        *q = (size * x.signum()) as i32;
    }
    c
}

/// Two sines, one per side, through the small encoder: frames and waveforms.
pub fn sines(blocks: &[(Sequence, bool)]) -> (Vec<Vec<u8>>, [Vec<f64>; 2]) {
    let x = [0.0577, 0.231].map(|step| {
        (0..1024 * (blocks.len() + 1))
            .map(|n| 0.5 * (n as f64 * step).sin())
            .collect::<Vec<_>>()
    });
    let mut was_kbd = false;
    let mut frames = vec![];
    for (i, &(sequence, kbd)) in blocks.iter().enumerate() {
        let [l, r] = x.each_ref().map(|x| {
            let spec = analyse(&x[1024 * i..][..2048], sequence, was_kbd, kbd);
            quantise(&spec, sequence, kbd, 130)
        });
        was_kbd = kbd;
        frames.push(stereo_frame(&l, &r, None));
    }
    (frames, x)
}

/// Named streams of 300 frames, each around the tools that ffmpeg's encoder
/// leaves out. Block sequences are legal, all books and groupings occur.
pub fn tool_samples() -> Vec<(String, Vec<Vec<u8>>)> {
    let names = [
        "windows", "pulse", "tns", "apart", "is-mask0", "is-mask1", "is-mask2", "mono-crc",
        "surround",
    ];
    let sample = |(n, name): (usize, &&str)| {
        let mut random = Random(1000 + n as u64);
        let order = sequences();
        let frames = (0..300)
            .map(|i| tool_frame(&mut random, name, i, &order))
            .collect();
        (format!("tools-{name}"), frames)
    };
    names.iter().enumerate().map(sample).collect()
}

fn tool_frame(
    random: &mut Random,
    name: &str,
    frame: usize,
    order: &[(Sequence, bool)],
) -> Vec<u8> {
    let mut channel = |shift: usize| {
        let (sequence, kbd) = order[(frame + shift) % order.len()];
        let mut c = if sequence == Sequence::Short {
            let groups: [&[usize]; 4] = [&[1; 8], &[8], &[2, 3, 3], &[1, 4, 1, 2]];
            // The same for both channels of a frame.
            Channel::short(14, groups[(frame + shift) % 4])
        } else {
            Channel::long(49)
        };
        (c.sequence, c.kbd) = (sequence, kbd);
        fill(random, &mut c);
        // Lower than `fill` has it, so that nothing meets the output limit.
        let lower = if name == "tns" { 24 } else { 12 };
        c.global -= lower;
        c.scale.iter_mut().for_each(|s| *s -= lower);
        let short = sequence == Sequence::Short;
        if name == "tns" {
            c.tns = random_tns(random, short, 2);
        }
        if name == "pulse" && !short {
            let pulses = (0..1 + random.below(4))
                .map(|_| (random.below(32) as u32, random.below(16) as u32))
                .collect();
            c.pulse = Some((random.below(40) as u32, pulses));
        }
        c
    };
    match name {
        "mono-crc" => return adts(vec![single(&channel(0))], 4, 1, true),
        "surround" => {
            let mut w = single(&channel(0));
            write_pair(&mut w, &channel(1), &channel(1), None);
            write_pair(&mut w, &channel(2), &channel(0), None);
            w.put(3, 3);
            w.put(0, 4);
            // LFE has long blocks only.
            Channel::long(4).write(&mut w, false);
            return adts(vec![w], 3, 6, false);
        }
        "apart" => return stereo_frame(&channel(0), &channel(4), None),
        _ => {}
    }
    let (l, mut r) = (channel(0), channel(0));
    if name.starts_with("is") {
        for (book, scale) in r.book.iter_mut().zip(&mut r.scale) {
            if random.below(2) == 0 {
                *book = 14 + random.below(2) as u8;
                *scale = random.range(-8, 30);
            }
        }
    }
    let flags: Vec<bool> = l.book.iter().map(|_| random.below(2) == 1).collect();
    let mode = match name {
        "is-mask0" => 0,
        "is-mask2" => 2,
        _ => 1,
    };
    stereo_frame(&l, &r, Some((mode, &flags)))
}
