//! The `caption_audio` body: a 32-byte header and 16 kHz mono PCM16, little-endian.
//!
//! | Offset | Field | Type |
//! |---|---|---|
//! | 0 | magic `CCA1` | 4 bytes |
//! | 4 | session id (from `caption_open`) | u32 |
//! | 8 | playback generation | u32 |
//! | 12 | sequence (per session, +1 per frame) | u32 |
//! | 16 | media time of the first sample, s | f64 |
//! | 24 | sample count | u32 |
//! | 28 | flags (none yet, must be 0) | u32 |
//!
//! The same with the magic `CCA2`: whole ADTS frames of AAC follow, as the stream sent them, the
//! field at 24 is their length in bytes, and the worker decodes them (Linux: the page can't have
//! the player's sound there).
//!
//! Everything is checked before a single sample is copied.

use cyex_captions::wire::{MAX_AAC, MAX_SAMPLES};

pub const MAGIC: [u8; 4] = *b"CCA1";
pub const MAGIC_AAC: [u8; 4] = *b"CCA2";
pub const HEADER: usize = 32;
/// Largest body accepted: one second of audio (`MAX_AAC` is as large) plus the header.
pub const MAX_BODY: usize = HEADER + MAX_SAMPLES * 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Header {
    pub session: u32,
    pub generation: u32,
    pub sequence: u32,
    pub media_time: f64,
    /// 0 in a frame of AAC.
    pub samples: usize,
}

/// What follows the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound<'a> {
    Pcm(&'a [u8]),
    Aac(&'a [u8]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    Short,
    TooLarge,
    Magic,
    Length,
    Time,
    Flags,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Checks a body; returns its header and the sound in it.
pub fn parse(body: &[u8]) -> Result<(Header, Sound<'_>), Bad> {
    if body.len() > MAX_BODY {
        return Err(Bad::TooLarge);
    }
    if body.len() < HEADER {
        return Err(Bad::Short);
    }
    let aac = body[..4] == MAGIC_AAC;
    if !aac && body[..4] != MAGIC {
        return Err(Bad::Magic);
    }
    let count = u32_at(body, 24) as usize;
    let rest = &body[HEADER..];
    let (most, bytes) = if aac { (MAX_AAC, count) } else { (MAX_SAMPLES, count.saturating_mul(2)) };
    if count > most || rest.len() != bytes {
        return Err(Bad::Length);
    }
    let mut t = [0u8; 8];
    t.copy_from_slice(&body[16..24]);
    let media_time = f64::from_le_bytes(t);
    if !media_time.is_finite() || media_time < 0.0 {
        return Err(Bad::Time);
    }
    if u32_at(body, 28) != 0 {
        return Err(Bad::Flags);
    }
    let h = Header {
        session: u32_at(body, 4),
        generation: u32_at(body, 8),
        sequence: u32_at(body, 12),
        media_time,
        samples: if aac { 0 } else { count },
    };
    Ok((h, if aac { Sound::Aac(rest) } else { Sound::Pcm(rest) }))
}

/// CCB1 contains complete PCM frames, never concatenated samples. Validate the
/// whole envelope before advancing any session's sequence or speech gate.
pub fn unbatch(mut body: &[u8]) -> Result<Vec<&[u8]>, Bad> {
    body = body.strip_prefix(b"CCB1").ok_or(Bad::Magic)?;
    let mut frames = Vec::new();
    while !body.is_empty() {
        if frames.len() == 16 || body.len() < HEADER || !body.starts_with(&MAGIC) {
            return Err(Bad::Length);
        }
        let count = u32_at(body, 24) as usize;
        if count > 2_400 {
            return Err(Bad::TooLarge);
        }
        let (frame, rest) = body.split_at_checked(HEADER + 2 * count).ok_or(Bad::Short)?;
        parse(frame)?;
        frames.push(frame);
        body = rest;
    }
    if frames.is_empty() {
        return Err(Bad::Short);
    }
    Ok(frames)
}

/// PCM16 little-endian bytes to samples.
pub fn samples(pcm: &[u8]) -> Vec<i16> {
    pcm.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect()
}

#[cfg(test)]
pub fn build(h: &Header, pcm: &[i16]) -> Vec<u8> {
    let mut b = Vec::with_capacity(HEADER + pcm.len() * 2);
    b.extend_from_slice(&MAGIC);
    b.extend_from_slice(&h.session.to_le_bytes());
    b.extend_from_slice(&h.generation.to_le_bytes());
    b.extend_from_slice(&h.sequence.to_le_bytes());
    b.extend_from_slice(&h.media_time.to_le_bytes());
    b.extend_from_slice(&(h.samples as u32).to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    for s in pcm {
        b.extend_from_slice(&s.to_le_bytes());
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(n: usize) -> Header {
        Header { session: 3, generation: 2, sequence: 9, media_time: 12.25, samples: n }
    }

    #[test]
    fn one_message_keeps_each_gate_frame_intact() {
        let first = build(&header(2400), &[3; 2400]);
        let second = build(&Header { session: 4, ..header(2400) }, &[5; 2400]);
        let mut batch = [b"CCB1".as_slice(), &first, &second].concat();
        assert_eq!(unbatch(&batch).unwrap(), [&first[..], &second[..]]);
        batch.pop();
        assert!(unbatch(&batch).is_err());
        assert!(unbatch(b"CCB1").is_err());
        assert!(unbatch(&[b"CCB1".as_slice(), &first.repeat(17)].concat()).is_err());
    }

    #[test]
    fn a_good_body_parses() {
        let pcm = [1i16, -2, 3];
        let b = build(&header(3), &pcm);
        let (h, sound) = parse(&b).unwrap();
        assert_eq!(h, header(3));
        let Sound::Pcm(raw) = sound else { panic!("not PCM") };
        assert_eq!(samples(raw), pcm);
        // An empty frame is legal (nothing to do).
        assert!(parse(&build(&header(0), &[])).is_ok());
    }

    // I1 lengths that don't add up.
    #[test]
    fn bad_lengths_are_refused() {
        let b = build(&header(3), &[1, 2, 3]);
        for cut in 0..HEADER {
            assert_eq!(parse(&b[..cut]), Err(Bad::Short));
        }
        assert_eq!(parse(&b[..b.len() - 1]), Err(Bad::Length), "odd PCM length");
        assert_eq!(parse(&b[..b.len() - 2]), Err(Bad::Length), "count says 3, body has 2");
        let mut more = b.clone();
        more.extend_from_slice(&[0, 0]);
        assert_eq!(parse(&more), Err(Bad::Length));
    }

    // I2
    #[test]
    fn wrong_magic_is_refused() {
        let mut b = build(&header(1), &[1]);
        b[3] = b'9';
        assert_eq!(parse(&b), Err(Bad::Magic));
    }

    // The compressed kind: its length counts bytes and has its own limit.
    #[test]
    fn aac_bodies_are_checked_too() {
        let aac = |n: usize| {
            let mut b = build(&header(0), &[]);
            b[..4].copy_from_slice(&MAGIC_AAC);
            b[24..28].copy_from_slice(&(n as u32).to_le_bytes());
            b.resize(HEADER + n, 7);
            b
        };
        assert_eq!(parse(&aac(5)), Ok((header(0), Sound::Aac(&[7; 5]))));
        assert_eq!(parse(&aac(5)[..HEADER + 4]), Err(Bad::Length));
        assert!(parse(&aac(MAX_AAC)).is_ok());
        assert!(parse(&aac(MAX_AAC + 1)).is_err());
    }

    // I3 oversize bodies and frames over one second.
    #[test]
    fn oversize_is_refused() {
        let n = MAX_SAMPLES + 1;
        let b = build(&header(n), &vec![0; n]);
        assert_eq!(parse(&b), Err(Bad::TooLarge));
        let mut claim = build(&header(4), &[0; 4]);
        claim[24..28].copy_from_slice(&(MAX_SAMPLES as u32 + 1).to_le_bytes());
        assert_eq!(parse(&claim), Err(Bad::Length));
        assert!(parse(&build(&header(MAX_SAMPLES), &vec![0; MAX_SAMPLES])).is_ok());
    }

    #[test]
    fn bad_times_and_flags_are_refused() {
        for t in [f64::NAN, f64::INFINITY, -1.0] {
            let b = build(&Header { media_time: t, ..header(0) }, &[]);
            assert_eq!(parse(&b), Err(Bad::Time));
        }
        let mut b = build(&header(0), &[]);
        b[28] = 1;
        assert_eq!(parse(&b), Err(Bad::Flags));
    }
}
