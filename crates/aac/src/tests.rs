//! Pass criteria stand with each test. Frames come from the small bitstream
//! writer in `writer`, so nothing here needs a sample file.
mod writer;

use crate::{
    Block, Decoder, Error,
    bits::Bits,
    dct::Dct4,
    filterbank::{FRAME, Scratch, Sequence, TABLES},
    frame::{Core, Work},
    huffman::{self, Book},
    simd::C,
    tables::*,
};
use std::f64::consts::PI;
use writer::*;

// ---------------------------------------------------------------- the books

fn books() -> [&'static Book; 12] {
    [
        &huffman::SCALEFACTOR,
        &huffman::BOOK1,
        &huffman::BOOK2,
        &huffman::BOOK3,
        &huffman::BOOK4,
        &huffman::BOOK5,
        &huffman::BOOK6,
        &huffman::BOOK7,
        &huffman::BOOK8,
        &huffman::BOOK9,
        &huffman::BOOK10,
        &huffman::BOOK11,
    ]
}

/// Kraft sum exactly 1 and no code starts another: every bit pattern is a code.
#[test]
fn books_are_complete_prefix_codes() {
    for book in 0..12 {
        let (lengths, codes) = codes(book);
        let sum: u64 = lengths.iter().map(|l| 1u64 << (32 - l)).sum();
        assert_eq!(sum, 1 << 32, "Kraft sum of book {book}");
        for (i, (la, a)) in lengths.iter().zip(codes).enumerate() {
            assert!(u64::from(*a) < 1u64 << la, "book {book} code {i} too wide");
            for (j, (lb, b)) in lengths.iter().zip(codes).enumerate() {
                if i != j && la <= lb {
                    assert_ne!(*a, b >> (lb - la), "book {book}: {i} starts {j}");
                }
            }
        }
    }
}

/// Every code comes back as its symbol and length, whatever bits follow.
#[test]
fn books_decode_every_code() {
    let mut random = Random(7);
    for (n, book) in books().into_iter().enumerate() {
        let (lengths, codes) = codes(n as u8);
        for (symbol, (length, code)) in lengths.iter().zip(codes).enumerate() {
            let length = u32::from(*length);
            for follow in [0, u32::MAX, random.next() as u32, random.next() as u32] {
                let window = code << (32 - length) | follow >> length;
                assert_eq!(book.decode(window), (symbol, length), "book {n}");
            }
        }
    }
}

/// Borders rise in steps of 4 and end at the block length. Band counts are
/// those of the standard.
#[test]
fn band_borders() {
    let long = [41, 41, 47, 49, 49, 51, 47, 47, 43, 43, 43, 40, 40];
    let short = [12, 12, 12, 14, 14, 14, 15, 15, 15, 15, 15, 15, 15];
    for (i, bands) in BANDS.iter().enumerate() {
        assert_eq!(bands.long.len() - 1, long[i], "rate {i}");
        assert_eq!(bands.short.len() - 1, short[i], "rate {i}");
        for (borders, end) in [(bands.long, 1024), (bands.short, 128)] {
            assert_eq!((borders[0], borders[borders.len() - 1]), (0, end));
            assert!(borders.windows(2).all(|w| w[0] < w[1] && w[1] % 4 == 0));
        }
        assert!(bands.tns_long <= long[i] && bands.tns_short <= short[i]);
    }
}

// ------------------------------------------------------------ the filterbank

/// Largest error below 1e-6 of the largest output, against the plain sum.
#[test]
fn dct_matches_direct_sum() {
    for m in [128, 1024] {
        let dct = Dct4::new(m, 1.0 / m as f64);
        let mut random = Random(3);
        for round in 0..4 {
            let x: Vec<f32> = match round {
                // A single line in each corner, then noise.
                0 => (0..m).map(|k| f32::from(u8::from(k == 0))).collect(),
                1 => (0..m).map(|k| f32::from(u8::from(k == m - 1))).collect(),
                _ => (0..m).map(|_| random.real() as f32).collect(),
            };
            let mut y = vec![0.0; m];
            let (mut a, mut b) = ([C::default(); 128], [C::default(); 128]);
            dct.run(&x, &mut y, &mut a, &mut b);
            let direct: Vec<f64> = (0..m)
                .map(|n| {
                    let term = |(k, x): (usize, &f32)| {
                        // Angle in units of pi / (4M), reduced exactly.
                        let turn = ((2 * n + 1) * (2 * k + 1)) % (8 * m);
                        f64::from(*x) * (PI * turn as f64 / (4 * m) as f64).cos()
                    };
                    x.iter().enumerate().map(term).sum::<f64>() / m as f64
                })
                .collect();
            let peak = direct.iter().fold(0.0, |p: f64, d| p.max(d.abs()));
            for (n, (y, d)) in y.iter().zip(&direct).enumerate() {
                let error = (f64::from(*y) - d).abs();
                assert!(error < 1e-6 * peak, "M {m} round {round} n {n}: {error}");
            }
        }
    }
}

/// Noise at half scale through a reference MDCT and back: every sample within
/// 1e-6, over all sequences and both shapes. Proves windows, scale and overlap.
#[test]
fn perfect_reconstruction() {
    let blocks = sequences();
    let mut random = Random(11);
    let x: Vec<f64> = (0..1024 * (blocks.len() + 1))
        .map(|_| random.real() * 0.5)
        .collect();
    let mut work = Scratch::default();
    let mut overlap = [0.0; FRAME];
    let mut was_kbd = false;
    for (i, (sequence, kbd)) in blocks.into_iter().enumerate() {
        let input = &x[1024 * i..][..2048];
        let mut spec = [0.0; FRAME];
        for (s, v) in spec.iter_mut().zip(analyse(input, sequence, was_kbd, kbd)) {
            *s = v as f32;
        }
        let mut out = [0.0; FRAME];
        TABLES.synthesize(
            &spec,
            sequence,
            kbd,
            was_kbd,
            &mut work,
            &mut overlap,
            &mut out,
        );
        was_kbd = kbd;
        // The first block has nothing to overlap with.
        if i > 0 {
            for (n, (o, x)) in out.iter().zip(input).enumerate() {
                let error = (f64::from(*o) - x).abs();
                assert!(error < 1e-6, "block {i} {sequence:?} sample {n}: {error}");
            }
        }
    }
}

// --------------------------------------------------------- the decoding steps

/// Spectra after all tools, one per channel.
fn spectra(frame: &[u8], config: u8) -> Vec<Vec<f32>> {
    let mut core = Core::new(3, 48000, config);
    core.block(&mut Bits::new(&frame[7..]), None, &mut Work::default())
        .unwrap();
    core.channels.iter().map(|c| c.spec.to_vec()).collect()
}

fn close(got: &[f32], want: &[f64], what: &str) {
    let peak = want.iter().fold(1e-9, |p: f64, w| p.max(w.abs()));
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        let error = (f64::from(*g) - w).abs();
        assert!(
            error <= 2e-5 * w.abs() + 1e-6 * peak,
            "{what} {i}: {g} not {w}"
        );
    }
}

/// Books 0 to 11 with random levels and scalefactors, long and short: every
/// coefficient within 2e-5 of the formula.
#[test]
fn spectrum_of_every_book() {
    let mut random = Random(5);
    for round in 0..60 {
        let mut c = match round % 3 {
            0 => Channel::long(49),
            1 => Channel::short(14, &[1; 8]),
            _ => Channel::short(14, &[3, 1, 4]),
        };
        fill(&mut random, &mut c);
        close(&spectra(&mono_frame(&c), 1)[0], &c.expected(), "line");
    }
}

/// Pulses add to the size of the level before dequantisation.
#[test]
fn pulses() {
    let mut c = Channel::long(20);
    c.book = vec![11; 20];
    c.scale = (0..20).map(|b| 90 + b).collect();
    for i in 0..80 {
        c.level[i] = [0, 5, -7, 1, -1, 300, 2][i % 7];
    }
    let mut want = c.clone();
    c.pulse = Some((3, vec![(1, 15), (0, 2), (9, 7), (31, 1)]));
    for (at, amplitude) in [(13, 15), (13, 2), (22, 7), (53, 1)] {
        let level = &mut want.level[at];
        *level += if *level > 0 { amplitude } else { -amplitude };
    }
    close(&spectra(&mono_frame(&c), 1)[0], &want.expected(), "line");
}

/// Mid/side where the mask says so, for both mask modes; the rest untouched.
#[test]
fn mid_side() {
    let mut random = Random(9);
    for mode in [1, 2] {
        let mut l = Channel::short(14, &[2, 5, 1]);
        let mut r = l.clone();
        fill(&mut random, &mut l);
        fill(&mut random, &mut r);
        let flags: Vec<bool> = l.book.iter().map(|_| random.below(2) == 1).collect();
        let (mut a, mut b) = (l.expected(), r.expected());
        for (band, run) in l.runs() {
            if mode == 2 || flags[band] {
                for i in run {
                    (a[i], b[i]) = (a[i] + b[i], a[i] - b[i]);
                }
            }
        }
        let got = spectra(&stereo_frame(&l, &r, Some((mode, &flags))), 2);
        close(&got[0], &a, "left");
        close(&got[1], &b, "right");
    }
}

/// Right = left * 2^(-position/4), sign by book and by the mask of mode 1.
#[test]
fn intensity() {
    let mut random = Random(13);
    for mode in [0, 1, 2] {
        let mut l = Channel::long(40);
        fill(&mut random, &mut l);
        let mut r = Channel::long(40);
        r.book = (0..40).map(|b| 14 + (b % 2) as u8).collect();
        r.scale = (0..40).map(|b| b * 3 - 50).collect();
        let flags: Vec<bool> = (0..40).map(|b| b % 3 == 0).collect();
        let a = l.expected();
        let mut b = vec![0.0; 1024];
        for (band, run) in r.runs() {
            let mut gain = 2f64.powf(f64::from(-r.scale[band]) / 4.0);
            if (r.book[band] == 14) != (mode == 1 && flags[band]) {
                gain = -gain;
            }
            for i in run {
                b[i] = a[i] * gain;
            }
        }
        let got = spectra(&stereo_frame(&l, &r, Some((mode, &flags))), 2);
        close(&got[0], &a, "left");
        close(&got[1], &b, "right");
    }
}

/// Energy of each noise band is 2^(level/2) within 0,1 %, the two channels
/// differ, and with the mask set they carry the same noise.
#[test]
fn noise() {
    let mut l = Channel::long(30);
    l.book = vec![13; 30];
    l.scale = (0..30).map(|b| 20 + b * 2).collect();
    let mut r = l.clone();
    r.scale = (0..30).map(|b| 60 - b).collect();
    let flags: Vec<bool> = (0..30).map(|b| b % 2 == 0).collect();
    let got = spectra(&stereo_frame(&l, &r, Some((1, &flags))), 2);
    let energy = |v: &[f32]| v.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>();
    for (band, run) in l.runs() {
        let (a, b) = (&got[0][run.clone()], &got[1][run]);
        for (part, level) in [(a, l.scale[band]), (b, r.scale[band])] {
            let ratio = energy(part) / 2f64.powf(f64::from(level) / 2.0);
            assert!((ratio - 1.0).abs() < 1e-3, "band {band}: {ratio}");
        }
        let product = |(x, y): (&f32, &f32)| f64::from(*x) * f64::from(*y);
        let cross: f64 = a.iter().zip(b).map(product).sum();
        let likeness = cross / (energy(a) * energy(b)).sqrt();
        assert_eq!(likeness > 0.999, flags[band], "band {band}: {likeness}");
    }
}

/// The filter in double precision by the text of the standard, in place.
fn reference_tns(spec: &mut [f64], channel: &Channel) {
    let bands = &BANDS[3];
    let (borders, limit) = if channel.sequence == Sequence::Short {
        (bands.short, bands.tns_short)
    } else {
        (bands.long, bands.tns_long)
    };
    let limit = limit.min(channel.max_sfb);
    let mut bottom = [borders.len() - 1; 8];
    for filter in &channel.tns {
        let top = bottom[filter.window];
        let low = top.saturating_sub(filter.length as usize);
        bottom[filter.window] = low;
        let half = if filter.fine { 8.0 } else { 4.0 };
        let mut a = vec![1.0];
        for c in &filter.coefficients {
            let c = f64::from(*c);
            let step = if c < 0.0 { half + 0.5 } else { half - 0.5 };
            let k = (c * PI / 2.0 / step).sin();
            let m = a.len();
            let mut next = a.clone();
            next.push(k);
            for i in 1..m {
                next[i] = a[i] + k * a[m - i];
            }
            a = next;
        }
        let base = filter.window * 128;
        let start = base + usize::from(borders[low.min(limit)]);
        let end = base + usize::from(borders[top.min(limit)]);
        let mut order: Vec<usize> = (start..end).collect();
        if filter.backward {
            order.reverse();
        }
        for (n, &at) in order.iter().enumerate() {
            for i in 1..a.len().min(n + 1) {
                spec[at] -= a[i] * spec[order[n - i]];
            }
        }
    }
}

/// All orders, directions and resolutions, up to 3 filters, long and short:
/// within 1e-4 of the largest line.
#[test]
fn tns() {
    let mut random = Random(17);
    for round in 0..60 {
        let short = round % 2 == 1;
        let mut c = if short {
            Channel::short(14, &[2, 6])
        } else {
            Channel::long(49)
        };
        fill(&mut random, &mut c);
        c.tns = random_tns(&mut random, short, 2);
        let mut want = c.expected();
        reference_tns(&mut want, &c);
        let got = spectra(&mono_frame(&c), 1);
        let peak = want.iter().fold(0.0, |p: f64, w| p.max(w.abs()));
        for (i, (g, w)) in got[0].iter().zip(&want).enumerate() {
            let error = (f64::from(*g) - w).abs();
            assert!(error < 1e-4 * peak, "round {round} line {i}: {g} not {w}");
        }
    }
}

// --------------------------------------------------------------- the decoder

fn decode(decoder: &mut Decoder, data: &[u8], pts: i64) -> Vec<Block> {
    let mut out = vec![];
    decoder.push(data, pts, &mut out).unwrap();
    out
}

/// From waveform to waveform: error at least 60 dB below the sines, left and
/// right not swapped, time stamps kept.
#[test]
fn sines_come_back() {
    let (frames, x) = sines(&sequences());
    let mut decoder = Decoder::new();
    let (mut signal, mut error) = (0.0, 0.0);
    for (i, frame) in frames.iter().enumerate() {
        let pts = 1920 * i as i64;
        let out = decode(&mut decoder, frame, pts);
        assert_eq!((out.len(), out[0].samples.len()), (1, 2048));
        assert_eq!((out[0].pts, out[0].rate), (pts, 48000));
        if i > 0 {
            for (n, pair) in out[0].samples.chunks(2).enumerate() {
                for (got, x) in pair.iter().zip(&x) {
                    let want = x[1024 * i + n];
                    signal += want * want;
                    error += (f64::from(*got) - want).powi(2);
                }
            }
        }
    }
    assert_eq!(decoder.errors(), 0);
    let ratio = 10.0 * (signal / error).log10();
    assert!(ratio > 60.0, "{ratio} dB");
}

/// Mono is on both sides, bit for bit.
#[test]
fn mono_is_doubled() {
    let mut c = Channel::long(49);
    fill(&mut Random(23), &mut c);
    let frame = adts(vec![single(&c)], 4, 1, false);
    let out = decode(&mut Decoder::new(), &frame, 5);
    assert_eq!((out[0].pts, out[0].rate), (5, 44100));
    assert!(out[0].samples.chunks(2).all(|p| p[0] == p[1]));
    assert!(out[0].samples.iter().any(|x| x.abs() > 1e-4));
}

/// A signal in one channel of 5.1 lands on the expected sides at the expected
/// level. LFE is silent. The gains are 1, 0,7 and 0,7 over 2,41.
#[test]
fn surround_is_mixed_down() {
    let unit = 1.0 / (1.0 + 2f32.sqrt());
    let half = unit / 2f32.sqrt();
    let wants = [
        [half, half],
        [unit, 0.0],
        [0.0, unit],
        [half, 0.0],
        [0.0, half],
        [0.0, 0.0],
    ];
    let mut tone = Channel::long(49);
    tone.global = 140;
    tone.scale.fill(140);
    tone.book.fill(1);
    tone.level[40] = 1;
    let silence = Channel::long(0);
    let render = |active: usize, config: u8| {
        let pick = |c: usize| if c == active { &tone } else { &silence };
        let mut w = single(pick(0));
        if config == 6 {
            write_pair(&mut w, pick(1), pick(2), None);
            write_pair(&mut w, pick(3), pick(4), None);
            w.put(3, 3);
            w.put(0, 4);
            pick(5).write(&mut w, false);
        }
        let mut decoder = Decoder::new();
        let out = decode(&mut decoder, &adts(vec![w], 3, config, false), 0);
        assert_eq!(decoder.errors(), 0);
        out[0].samples.clone()
    };
    let alone = render(0, 1);
    assert!(alone.iter().any(|x| x.abs() > 1e-5));
    for (channel, want) in wants.into_iter().enumerate() {
        for (got, one) in render(channel, 6).chunks(2).zip(alone.chunks(2)) {
            for side in 0..2 {
                let error = (got[side] - one[0] * want[side]).abs();
                assert!(error < 1e-10, "channel {channel}: {got:?} of {one:?}");
            }
        }
    }
}

/// Program config, data, fill and SBR elements around the audio change
/// nothing; SBR raises the flag.
#[test]
fn other_elements() {
    let mut c = Channel::long(30);
    fill(&mut Random(31), &mut c);
    let plain = adts(vec![single(&c)], 3, 1, false);
    let want = decode(&mut Decoder::new(), &plain, 0);
    for sbr in [false, true] {
        let mut w = Writer::default();
        // PCE: one front SCE with tag 0, one data element, a comment.
        for (value, count) in [(5, 3), (0, 4), (1, 2), (6, 4), (1, 4), (0, 4), (0, 4)] {
            w.put(value, count);
        }
        for (value, count) in [(0, 2), (1, 3), (0, 4), (0, 3), (0, 1), (0, 4), (3, 4)] {
            w.put(value, count);
        }
        w.align();
        w.put(2, 8);
        w.put(0xffff, 16);
        // Data element, aligned, with the long count.
        for (value, count) in [(4, 3), (3, 4), (1, 1), (255, 8), (5, 8)] {
            w.put(value, count);
        }
        w.align();
        (0..260).for_each(|_| w.put(0xff, 8));
        write_single(&mut w, &c);
        // Fill with the long count: 15 + 6 - 1 = 20 bytes.
        for (value, count) in [(6, 3), (15, 4), (6, 8), (if sbr { 13 } else { 0 }, 4)] {
            w.put(value, count);
        }
        (0..39).for_each(|_| w.put(0xf, 4));
        let mut decoder = Decoder::new();
        let got = decode(&mut decoder, &adts(vec![w], 3, 0, false), 0);
        assert_eq!((decoder.errors(), decoder.he_aac()), (0, sbr));
        assert_eq!(got, want);
    }
}

/// Several frames, several blocks per frame and checksums all give the same
/// samples as one plain frame each, with rising time stamps.
#[test]
fn packings() {
    let mut random = Random(37);
    let channels: Vec<_> = (0..4)
        .map(|_| {
            let mut c = Channel::long(49);
            fill(&mut random, &mut c);
            c
        })
        .collect();
    let mut decoder = Decoder::new();
    // 1024 * 90000 / 44100 = 2089,8
    let want: Vec<Block> = (channels.iter().zip([0, 2090, 4180, 6269]))
        .flat_map(|(c, pts)| decode(&mut decoder, &adts(vec![single(c)], 4, 1, false), pts))
        .collect();
    for crc in [false, true] {
        let each: Vec<u8> = (channels.iter())
            .flat_map(|c| adts(vec![single(c)], 4, 1, crc))
            .collect();
        let joined = adts(channels.iter().map(single).collect(), 4, 1, crc);
        for data in [each, joined] {
            let mut decoder = Decoder::new();
            assert_eq!(decode(&mut decoder, &data, 0), want);
            assert_eq!(decoder.errors(), 0);
        }
    }
}

/// 24 hours at every rate: each stamp is within half a tick of the exact time.
#[test]
fn no_drift_in_a_day() {
    for rate in RATES {
        let start = 8_589_934_592 - 7;
        let mut clock = crate::Clock::new(start);
        let blocks = i64::from(rate) * 86400 / 1024;
        for n in 0..=blocks {
            let pts = clock.step(rate, 1024);
            let twice = 2 * (pts - start) * i64::from(rate) - 2 * n * 1024 * 90000;
            assert!(twice.abs() <= i64::from(rate), "{rate} Hz block {n}: {pts}");
        }
    }
}

/// A damaged frame: same length, silent after the fade, one error, and the
/// stream is whole again two frames later.
#[test]
fn damage_is_silence() {
    let (frames, _) = sines(&[(Sequence::Long, false); 12]);
    let mut clean = Decoder::new();
    let good: Vec<_> = frames
        .iter()
        .flat_map(|f| decode(&mut clean, f, 0))
        .collect();
    let bad = |kind: usize| {
        let mut f = frames[5].clone();
        match kind {
            // No channel; header gone; cut short; wrong length; no ADTS.
            0 => f[7..].fill(0xff),
            1 => f[0] = 0,
            2 => f.truncate(f.len() / 2),
            3 => f[4] = 2,
            _ => f = vec![0x47; 100],
        }
        f
    };
    for kind in 0..5 {
        let mut decoder = Decoder::new();
        for frame in &frames[..5] {
            decode(&mut decoder, frame, 0);
        }
        // Two in a row: the second one has no fade left.
        for (n, errors) in [(0, 1), (1, 2)] {
            let out = decode(&mut decoder, &bad(kind), 77);
            assert_eq!((out.len(), out[0].samples.len()), (1, 2048), "kind {kind}");
            assert_eq!((out[0].pts, out[0].rate), (77, 48000));
            assert_eq!(decoder.errors(), errors, "kind {kind}");
            let from = if n == 0 { 2040 } else { 0 };
            assert!(
                out[0].samples[from..].iter().all(|x| x.abs() < 0.01),
                "kind {kind}"
            );
            assert!(out[0].samples.iter().all(|x| x.abs() < 1.0));
        }
        for i in 7..12 {
            let out = decode(&mut decoder, &frames[i], 0);
            assert!(out[0].samples.iter().all(|x| x.abs() < 1.0));
            if i > 7 {
                assert_eq!(out[0], good[i], "kind {kind} frame {i}");
            }
        }
    }
}

/// Bytes behind the end mark are damage once in a tidy stream, but a stream
/// that always has them plays: at once from its start, else after 8 frames.
#[test]
fn leftover_bytes() {
    let (frames, _) = sines(&[(Sequence::Long, false); 2]);
    let mut body = Writer::default();
    frames[0][7..]
        .iter()
        .for_each(|b| body.put(u32::from(*b), 8));
    let padded = adts(vec![body], 3, 2, false);
    let mut decoder = Decoder::new();
    (0..20).for_each(|_| drop(decode(&mut decoder, &padded, 0)));
    assert_eq!(decoder.errors(), 0);
    decode(&mut decoder, &frames[0], 0);
    (0..20).for_each(|_| drop(decode(&mut decoder, &padded, 0)));
    assert_eq!(decoder.errors(), 8);
}

/// Another codec profile is refused at once, but in a running stream only
/// when it stays. Garbage before any frame has no length, so it is an error.
#[test]
fn refusals() {
    let (frames, _) = sines(&[(Sequence::Long, false); 2]);
    let mut main = frames[0].clone();
    main[2] &= 0x3f;
    let mut out = vec![];
    let mut decoder = Decoder::new();
    let refused = decoder.push(&main, 0, &mut out);
    assert!(matches!(refused, Err(Error::Unsupported(_))));
    let refused = decoder.push(&[1, 2, 3], 0, &mut out);
    assert!(matches!(refused, Err(Error::Invalid(_))));
    assert_eq!(decoder.push(&[], 0, &mut out), Ok(()));
    assert!(out.is_empty());
    decoder.push(&frames[0], 0, &mut out).unwrap();
    let refused = (0..20).position(|_| decoder.push(&main, 0, &mut out).is_err());
    assert_eq!(refused, Some(7));
    assert_eq!(out.len(), 8);
}

/// Given back vectors are used again: no new address after the first one.
#[test]
fn vectors_are_reused() {
    let (frames, _) = sines(&[(Sequence::Long, false); 4]);
    let mut decoder = Decoder::new();
    let mut seen = vec![];
    let mut out = Vec::with_capacity(4);
    for n in 0..100 {
        decoder.push(&frames[n % 4], 0, &mut out).unwrap();
        let samples = out.pop().unwrap().samples;
        if !seen.contains(&samples.as_ptr()) {
            seen.push(samples.as_ptr());
        }
        decoder.recycle(samples);
    }
    assert_eq!(seen.len(), 1);
}

/// 1.000.000 damaged pushes or 60 s: no panic, no more blocks than the input
/// can name (four per 8 bytes), all samples finite and within 1,5.
#[test]
fn mutated_frames() {
    let frames = rich_frames(64);
    let mut whole = Decoder::new();
    for frame in &frames {
        decode(&mut whole, frame, 0);
    }
    // Wild TNS filters may pass the level limit, most frames must not.
    assert!(whole.errors() < 32, "{} of 64 refused", whole.errors());

    let mut random = Random(43);
    let mut decoder = Decoder::new();
    let mut out = vec![];
    let start = std::time::Instant::now();
    let (mut pushes, mut refused, mut blocks) = (0_u64, 0_u64, 0_u64);
    while pushes < 1_000_000 && start.elapsed().as_secs() < 60 {
        let mut data = frames[random.below(64)].clone();
        // Some keep their header, so that the damage gets far.
        let from = if random.below(4) == 0 { 0 } else { 7 };
        for _ in 0..random.below(6) {
            let at = from + random.below(data.len() - from);
            data[at] ^= 1 << random.below(8);
        }
        match random.below(16) {
            0 => data.truncate(random.below(data.len())),
            1 => data.extend_from_slice(&frames[random.below(64)]),
            2 => {
                let at = random.below(data.len());
                data[at..].fill_with(|| random.next() as u8);
            }
            _ => {}
        }
        refused += u64::from(decoder.push(&data, pushes as i64, &mut out).is_err());
        assert!(
            out.len() <= 4 * (data.len() / 8 + 1),
            "{} blocks",
            out.len()
        );
        for block in out.drain(..) {
            blocks += 1;
            assert_eq!(block.samples.len(), 2048);
            assert!(block.samples.iter().all(|x| x.abs() <= 1.5));
            decoder.recycle(block.samples);
        }
        if random.below(1000) == 0 {
            decoder.reset();
        }
        pushes += 1;
    }
    let errors = decoder.errors();
    println!("{pushes} pushes, {blocks} blocks, {errors} errors, {refused} refused");
    // Whole frames must be left too, or nothing deep was tested.
    assert!(blocks > pushes / 2 && errors < blocks);
}

/// Bytes with no structure at all, behind a valid header.
#[test]
fn random_payloads() {
    let mut random = Random(47);
    let mut decoder = Decoder::new();
    let mut out = vec![];
    for _ in 0..20_000 {
        let mut w = Writer::default();
        (0..random.below(600) + 1).for_each(|_| w.put(random.below(256) as u32, 8));
        let (rate, config) = (random.below(13) as u8, random.below(8) as u8);
        // Only what isn't supported may be refused.
        if let Err(e) = decoder.push(&adts(vec![w], rate, config, false), 0, &mut out) {
            assert!(matches!(e, Error::Unsupported(_)), "{e}");
        }
        for block in out.drain(..) {
            assert!(block.samples.iter().all(|x| x.abs() <= 1.5));
        }
    }
}

/// 0,05 % of one core at 48 kHz is 10,67 us per stereo frame.
#[test]
#[ignore = "speed, needs --release and an idle PC"]
fn speed() {
    let mut random = Random(53);
    let mut frames = vec![];
    for _ in 0..64 {
        let [l, r] = [0, 1].map(|_| {
            let mut c = Channel::long(40);
            for (band, book) in c.book.iter_mut().enumerate() {
                *book = [10, 8, 6, 4, 2, 1, 0][(band / 5).min(6)];
            }
            for (band, run) in c.runs() {
                let most = largest(c.book[band]);
                for i in run {
                    // Every other level is 0, as quiet ones are more common.
                    c.level[i] = random.range(-most, most) * random.range(0, 1);
                }
            }
            c
        });
        frames.push(stereo_frame(&l, &r, Some((2, &[]))));
    }
    let bytes: usize = frames.iter().map(Vec::len).sum();
    let mut decoder = Decoder::new();
    let mut out = Vec::with_capacity(4);
    let mut best = f64::MAX;
    for _ in 0..50 {
        let start = std::time::Instant::now();
        for _ in 0..10 {
            for frame in &frames {
                decoder.push(frame, 0, &mut out).unwrap();
                decoder.recycle(out.pop().unwrap().samples);
            }
        }
        best = best.min(start.elapsed().as_secs_f64() * 1e6 / 640.0);
    }
    assert_eq!(decoder.errors(), 0);
    let rate = bytes as f64 / 64.0 * 8.0 * 46.875 / 1000.0;
    println!("{best:.2} us per frame at {rate:.0} kbit/s");
    assert!(best < 10.67, "{best} us");
}

/// Not a check: writes what ffmpeg's encoder never uses, for ffmpeg to decode
/// and `tests/oracle.rs` to compare. See make-samples.sh.
#[test]
#[ignore = "writes files to LENS_AAC_SAMPLES"]
fn write_tool_samples() {
    let folder = std::path::PathBuf::from(std::env::var("LENS_AAC_SAMPLES").unwrap());
    for (name, data) in tool_samples() {
        let mut decoder = Decoder::new();
        let mut out = vec![];
        for frame in &data {
            decoder.push(frame, 0, &mut out).unwrap();
        }
        assert_eq!(decoder.errors(), 0, "{name}");
        let samples = out.iter().flat_map(|b| &b.samples);
        let peak = samples.fold(0.0, |p: f32, x| p.max(x.abs()));
        // Loud enough to compare, and below our output limit.
        println!("{name}: peak {peak}");
        assert!((0.05..1.4).contains(&peak), "{name}: peak {peak}");
        std::fs::write(folder.join(format!("{name}.aac")), data.concat()).unwrap();
    }
}
