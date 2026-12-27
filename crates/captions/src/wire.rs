//! The pipe between the app and the recognition worker process (stage 2).
//!
//! One frame = `u32` little-endian length of what follows, then a `u8` kind and its payload.
//! Both sides refuse a frame longer than `MAX_FRAME` before reading it, so a broken or hostile
//! peer can't make the other allocate more than that. All numbers are little-endian.

use std::io::{self, Read, Write};

use crate::session::{CaptionEvent, CueKind, Generation, SessionId};

/// Largest frame either side accepts (kind + payload), in bytes.
pub const MAX_FRAME: usize = 64 * 1024;
/// Most PCM16 samples in one audio frame (1 s at 16 kHz).
pub const MAX_SAMPLES: usize = 16_000;
/// Most bytes of compressed sound in one frame, the size of the largest PCM one. A second of
/// Twitch's sound is about 20 KB.
pub const MAX_AAC: usize = MAX_SAMPLES * 2;
/// Longest caption text sent back, in bytes (cut at a char boundary).
pub const MAX_TEXT: usize = 4 * 1024;
/// Longest pack id and language tag in an `Open`, in bytes.
pub const MAX_PACK: usize = 64;
pub const MAX_LANG: usize = 8;

/// This build's version. The worker names it first, and the app works only with its own: the two
/// are one release, and the frames may change with any.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_VERSION: usize = 32;

const K_OPEN: u8 = 1;
const K_AUDIO: u8 = 2;
const K_CLOSE: u8 = 3;
const K_AAC: u8 = 4;
const K_VISIBILITY: u8 = 5;
const K_READY: u8 = 10;
const K_OPENED: u8 = 11;
const K_EVENT: u8 = 12;
const K_TRANSLATED: u8 = 13;
const K_TRANSLATION: u8 = 14;

/// Why a session could not start in the worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// Runtime or model files missing, unreadable or not the pinned ones.
    NoModel,
    /// Anything else (the engine refused).
    Failed,
    /// The pack would be one more than the worker loads at once (`packs::MAX_LOADED`).
    TooMany,
    /// The runtime itself can't be loaded on this PC; the models are fine.
    Runtime,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToWorker {
    /// `pack`: a `packs::PACKS` id; `lang`: the spoken language pinned on the session's
    /// streams (empty = none); `translate`: its lines go out in English where a model exists.
    Open { session: SessionId, generation: Generation, pack: String, lang: String, translate: bool },
    Audio { session: SessionId, generation: Generation, media_time: f64, samples: Vec<i16> },
    /// The same as whole ADTS frames, for the worker to decode (Linux).
    Aac { session: SessionId, generation: Generation, media_time: f64, adts: Vec<u8> },
    Visibility { session: SessionId, hidden: bool },
    Close { session: SessionId },
}

#[derive(Clone, Debug, PartialEq)]
pub enum FromWorker {
    /// Started; nothing is loaded yet. Always the first frame.
    Ready { version: String },
    Opened { session: SessionId, result: Result<(), OpenError> },
    Event(CaptionEvent),
    /// A line in English. Same cue and revision as the original it stands for, which isn't sent.
    Translated(CaptionEvent),
    /// Whether this session's lines come in English now.
    Translation { session: SessionId, state: Translation },
}

/// The translator's state for one session. Until `Ready`, and after `Failed`, the original goes out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Translation {
    Loading,
    Ready,
    Failed,
}

#[derive(Debug, thiserror::Error)]
pub enum WireError {
    #[error("frame too large")]
    TooLarge,
    #[error("malformed frame")]
    Malformed,
    #[error(transparent)]
    Io(#[from] io::Error),
}

fn put_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn put_u64(b: &mut Vec<u8>, v: u64) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn put_f64(b: &mut Vec<u8>, v: f64) {
    b.extend_from_slice(&v.to_le_bytes());
}
/// One byte of length, then the bytes (short ids only).
fn put_str(b: &mut Vec<u8>, s: &str) {
    b.push(s.len() as u8);
    b.extend_from_slice(s.as_bytes());
}

/// Cuts `s` to at most `max` bytes at a char boundary.
pub fn clip(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

impl ToWorker {
    /// Appends the whole frame (length prefix included) to `out`.
    pub fn encode(&self, out: &mut Vec<u8>) -> Result<(), WireError> {
        let start = out.len();
        put_u32(out, 0);
        match self {
            Self::Open { session, generation, pack, lang, translate } => {
                if pack.len() > MAX_PACK || lang.len() > MAX_LANG {
                    out.truncate(start);
                    return Err(WireError::TooLarge);
                }
                out.push(K_OPEN);
                put_u64(out, session.0);
                put_u32(out, generation.0);
                put_str(out, pack);
                put_str(out, lang);
                out.push(u8::from(*translate));
            }
            Self::Audio { session, generation, media_time, samples } => {
                if samples.len() > MAX_SAMPLES {
                    out.truncate(start);
                    return Err(WireError::TooLarge);
                }
                out.push(K_AUDIO);
                put_u64(out, session.0);
                put_u32(out, generation.0);
                put_f64(out, *media_time);
                put_u32(out, samples.len() as u32);
                out.reserve(samples.len() * 2);
                for s in samples {
                    out.extend_from_slice(&s.to_le_bytes());
                }
            }
            Self::Aac { session, generation, media_time, adts } => {
                if adts.len() > MAX_AAC {
                    out.truncate(start);
                    return Err(WireError::TooLarge);
                }
                out.push(K_AAC);
                put_u64(out, session.0);
                put_u32(out, generation.0);
                put_f64(out, *media_time);
                put_u32(out, adts.len() as u32);
                out.extend_from_slice(adts);
            }
            Self::Visibility { session, hidden } => {
                out.push(K_VISIBILITY);
                put_u64(out, session.0);
                out.push(u8::from(*hidden));
            }
            Self::Close { session } => {
                out.push(K_CLOSE);
                put_u64(out, session.0);
            }
        }
        seal(out, start)
    }

    pub fn decode(b: &[u8]) -> Result<Self, WireError> {
        let mut r = Cursor(b);
        let m = match r.u8()? {
            K_OPEN => Self::Open {
                session: SessionId(r.u64()?),
                generation: Generation(r.u32()?),
                pack: r.str(MAX_PACK)?,
                lang: r.str(MAX_LANG)?,
                translate: match r.u8()? {
                    0 => false,
                    1 => true,
                    _ => return Err(WireError::Malformed),
                },
            },
            K_AUDIO => {
                let session = SessionId(r.u64()?);
                let generation = Generation(r.u32()?);
                let media_time = r.f64()?;
                let n = r.u32()? as usize;
                if n > MAX_SAMPLES || !media_time.is_finite() {
                    return Err(WireError::Malformed);
                }
                let raw = r.take(n * 2)?;
                let samples = raw.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect();
                Self::Audio { session, generation, media_time, samples }
            }
            K_AAC => {
                let session = SessionId(r.u64()?);
                let generation = Generation(r.u32()?);
                let media_time = r.f64()?;
                let n = r.u32()? as usize;
                if n > MAX_AAC || !media_time.is_finite() {
                    return Err(WireError::Malformed);
                }
                Self::Aac { session, generation, media_time, adts: r.take(n)?.to_vec() }
            }
            K_VISIBILITY => Self::Visibility {
                session: SessionId(r.u64()?),
                hidden: match r.u8()? {
                    0 => false,
                    1 => true,
                    _ => return Err(WireError::Malformed),
                },
            },
            K_CLOSE => Self::Close { session: SessionId(r.u64()?) },
            _ => return Err(WireError::Malformed),
        };
        r.end()?;
        Ok(m)
    }
}

impl FromWorker {
    /// What this build's worker says first.
    pub fn ready() -> Self {
        Self::Ready { version: VERSION.to_owned() }
    }

    /// Whether a worker that starts with this frame belongs to this build.
    pub fn is_ours(&self) -> bool {
        matches!(self, Self::Ready { version } if version == VERSION)
    }

    pub fn encode(&self, out: &mut Vec<u8>) -> Result<(), WireError> {
        let start = out.len();
        put_u32(out, 0);
        match self {
            Self::Ready { version } => {
                out.push(K_READY);
                put_str(out, clip(version, MAX_VERSION));
            }
            Self::Opened { session, result } => {
                out.push(K_OPENED);
                put_u64(out, session.0);
                out.push(match result {
                    Ok(()) => 0,
                    Err(OpenError::NoModel) => 1,
                    Err(OpenError::Failed) => 2,
                    Err(OpenError::TooMany) => 3,
                    Err(OpenError::Runtime) => 4,
                });
            }
            Self::Translation { session, state } => {
                out.push(K_TRANSLATION);
                put_u64(out, session.0);
                out.push(*state as u8);
            }
            Self::Event(e) | Self::Translated(e) => {
                out.push(if matches!(self, Self::Event(_)) { K_EVENT } else { K_TRANSLATED });
                put_u64(out, e.session.0);
                put_u32(out, e.generation.0);
                put_u64(out, e.cue);
                put_u32(out, e.revision);
                out.push(match e.kind {
                    CueKind::Partial => 0,
                    CueKind::Final => 1,
                });
                put_f64(out, e.start);
                put_f64(out, e.end);
                let text = clip(&e.text, MAX_TEXT);
                put_u32(out, text.len() as u32);
                out.extend_from_slice(text.as_bytes());
            }
        }
        seal(out, start)
    }

    pub fn decode(b: &[u8]) -> Result<Self, WireError> {
        let mut r = Cursor(b);
        let m = match r.u8()? {
            K_READY => Self::Ready { version: r.str(MAX_VERSION)? },
            K_OPENED => {
                let session = SessionId(r.u64()?);
                let result = match r.u8()? {
                    0 => Ok(()),
                    1 => Err(OpenError::NoModel),
                    2 => Err(OpenError::Failed),
                    3 => Err(OpenError::TooMany),
                    4 => Err(OpenError::Runtime),
                    _ => return Err(WireError::Malformed),
                };
                Self::Opened { session, result }
            }
            K_TRANSLATION => Self::Translation {
                session: SessionId(r.u64()?),
                state: match r.u8()? {
                    0 => Translation::Loading,
                    1 => Translation::Ready,
                    2 => Translation::Failed,
                    _ => return Err(WireError::Malformed),
                },
            },
            kind @ (K_EVENT | K_TRANSLATED) => {
                let of = if kind == K_EVENT { Self::Event } else { Self::Translated };
                let session = SessionId(r.u64()?);
                let generation = Generation(r.u32()?);
                let cue = r.u64()?;
                let revision = r.u32()?;
                let kind = match r.u8()? {
                    0 => CueKind::Partial,
                    1 => CueKind::Final,
                    _ => return Err(WireError::Malformed),
                };
                let start = r.f64()?;
                let end = r.f64()?;
                let n = r.u32()? as usize;
                if n > MAX_TEXT || !start.is_finite() || !end.is_finite() {
                    return Err(WireError::Malformed);
                }
                let text = std::str::from_utf8(r.take(n)?).map_err(|_| WireError::Malformed)?.to_owned();
                of(CaptionEvent { session, generation, cue, revision, kind, start, end, text })
            }
            _ => return Err(WireError::Malformed),
        };
        r.end()?;
        Ok(m)
    }
}

/// Writes the length prefix reserved at `start`.
fn seal(out: &mut Vec<u8>, start: usize) -> Result<(), WireError> {
    let len = out.len() - start - 4;
    if len > MAX_FRAME {
        out.truncate(start);
        return Err(WireError::TooLarge);
    }
    out[start..start + 4].copy_from_slice(&(len as u32).to_le_bytes());
    Ok(())
}

/// Reads one frame's body into `buf` (reused). `Ok(false)` at a clean end of stream.
pub fn read_frame(r: &mut impl Read, buf: &mut Vec<u8>) -> Result<bool, WireError> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(false),
        Err(e) => return Err(e.into()),
    }
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 || len > MAX_FRAME {
        return Err(WireError::TooLarge);
    }
    buf.clear();
    buf.resize(len, 0);
    r.read_exact(buf)?;
    Ok(true)
}

/// Writes encoded frames and flushes.
pub fn write_all(w: &mut impl Write, frames: &[u8]) -> io::Result<()> {
    w.write_all(frames)?;
    w.flush()
}

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], WireError> {
        if self.0.len() < n {
            return Err(WireError::Malformed);
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn u8(&mut self) -> Result<u8, WireError> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, WireError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().map_err(|_| WireError::Malformed)?))
    }
    fn u64(&mut self) -> Result<u64, WireError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().map_err(|_| WireError::Malformed)?))
    }
    fn f64(&mut self) -> Result<f64, WireError> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().map_err(|_| WireError::Malformed)?))
    }
    fn str(&mut self, max: usize) -> Result<String, WireError> {
        let n = usize::from(self.u8()?);
        if n > max {
            return Err(WireError::Malformed);
        }
        let b = self.take(n)?;
        if !b.iter().all(|c| c.is_ascii_graphic()) {
            return Err(WireError::Malformed);
        }
        Ok(String::from_utf8_lossy(b).into_owned())
    }
    fn end(&self) -> Result<(), WireError> {
        if self.0.is_empty() { Ok(()) } else { Err(WireError::Malformed) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_of(f: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let mut v = Vec::new();
        f(&mut v);
        v
    }

    fn body(frame: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        assert!(read_frame(&mut &frame[..], &mut buf).unwrap());
        buf
    }

    // W1 every message kind round-trips.
    #[test]
    fn round_trip_to_worker() {
        let msgs = [
            ToWorker::Open { session: SessionId(7), generation: Generation(2), pack: "nemotron-3.5-560".into(), lang: "es".into(), translate: true },
            ToWorker::Open { session: SessionId(8), generation: Generation(0), pack: "en-fastconformer-480".into(), lang: String::new(), translate: false },
            ToWorker::Audio { session: SessionId(7), generation: Generation(2), media_time: 12.5, samples: vec![0, -1, i16::MAX, i16::MIN] },
            ToWorker::Aac { session: SessionId(7), generation: Generation(2), media_time: 12.5, adts: vec![0xff, 0xf1, 0] },
            ToWorker::Visibility { session: SessionId(3), hidden: true },
            ToWorker::Visibility { session: SessionId(3), hidden: false },
            ToWorker::Close { session: SessionId(u64::MAX) },
        ];
        for m in msgs {
            let f = frame_of(|v| m.encode(v).unwrap());
            assert_eq!(ToWorker::decode(&body(&f)).unwrap(), m);
        }
    }

    #[test]
    fn round_trip_from_worker() {
        let msgs = [
            FromWorker::ready(),
            FromWorker::Opened { session: SessionId(1), result: Ok(()) },
            FromWorker::Opened { session: SessionId(1), result: Err(OpenError::NoModel) },
            FromWorker::Opened { session: SessionId(1), result: Err(OpenError::Failed) },
            FromWorker::Opened { session: SessionId(1), result: Err(OpenError::Runtime) },
            FromWorker::Opened { session: SessionId(1), result: Err(OpenError::TooMany) },
            FromWorker::Translation { session: SessionId(2), state: Translation::Loading },
            FromWorker::Translation { session: SessionId(2), state: Translation::Ready },
            FromWorker::Translation { session: SessionId(2), state: Translation::Failed },
            FromWorker::Translated(CaptionEvent {
                session: SessionId(3),
                generation: Generation(4),
                cue: 5,
                revision: 6,
                kind: CueKind::Partial,
                start: 1.25,
                end: 2.5,
                text: "hello".into(),
            }),
            FromWorker::Event(CaptionEvent {
                session: SessionId(3),
                generation: Generation(4),
                cue: 5,
                revision: 6,
                kind: CueKind::Final,
                start: 1.25,
                end: 2.5,
                text: "héllo 世界".into(),
            }),
        ];
        for m in msgs {
            let f = frame_of(|v| m.encode(v).unwrap());
            assert_eq!(FromWorker::decode(&body(&f)).unwrap(), m);
        }
    }

    // RT5 over-long or odd pack ids and languages, and unknown open errors, are refused.
    #[test]
    fn rt5_open_fields_are_checked() {
        let mut v = Vec::new();
        let long = ToWorker::Open { session: SessionId(1), generation: Generation(1), pack: "p".repeat(MAX_PACK + 1), lang: "en".into(), translate: false };
        assert!(long.encode(&mut v).is_err() && v.is_empty());
        let long = ToWorker::Open { session: SessionId(1), generation: Generation(1), pack: "p".into(), lang: "x".repeat(MAX_LANG + 1), translate: false };
        assert!(long.encode(&mut v).is_err() && v.is_empty());
        let ok = ToWorker::Open { session: SessionId(1), generation: Generation(1), pack: "p".into(), lang: "en".into(), translate: false };
        let mut b = body(&frame_of(|v| ok.encode(v).unwrap()));
        // The language length byte claims more than MAX_LANG.
        let at = 1 + 8 + 4 + 2;
        b[at] = (MAX_LANG + 1) as u8;
        assert!(ToWorker::decode(&b).is_err());
        b[at] = 2;
        b[at + 1] = b' ';
        assert!(ToWorker::decode(&b).is_err(), "not a tag");
        let mut o = body(&frame_of(|v| FromWorker::Opened { session: SessionId(1), result: Ok(()) }.encode(v).unwrap()));
        *o.last_mut().unwrap() = 9;
        assert!(FromWorker::decode(&o).is_err());
        // The translate flag and state are one of the known values.
        let mut b = body(&frame_of(|v| ok.encode(v).unwrap()));
        *b.last_mut().unwrap() = 2;
        assert!(ToWorker::decode(&b).is_err());
        let state = FromWorker::Translation { session: SessionId(1), state: Translation::Failed };
        let mut o = body(&frame_of(|v| state.encode(v).unwrap()));
        *o.last_mut().unwrap() = 3;
        assert!(FromWorker::decode(&o).is_err());
    }

    #[test]
    fn several_frames_in_one_stream() {
        let mut v = Vec::new();
        FromWorker::ready().encode(&mut v).unwrap();
        FromWorker::Opened { session: SessionId(9), result: Ok(()) }.encode(&mut v).unwrap();
        let mut r = &v[..];
        let mut buf = Vec::new();
        assert!(read_frame(&mut r, &mut buf).unwrap());
        assert_eq!(FromWorker::decode(&buf).unwrap(), FromWorker::ready());
        assert!(read_frame(&mut r, &mut buf).unwrap());
        assert!(matches!(FromWorker::decode(&buf).unwrap(), FromWorker::Opened { .. }));
        assert!(!read_frame(&mut r, &mut buf).unwrap(), "clean end");
    }

    #[test]
    fn truncated_frames_are_refused() {
        let f = frame_of(|v| {
            ToWorker::Audio { session: SessionId(1), generation: Generation(1), media_time: 0.0, samples: vec![1; 10] }
                .encode(v)
                .unwrap()
        });
        let b = body(&f);
        for cut in 0..b.len() {
            assert!(ToWorker::decode(&b[..cut]).is_err(), "cut at {cut}");
        }
        // A body read short of its length prefix is an I/O error, not a frame.
        let mut buf = Vec::new();
        assert!(read_frame(&mut &f[..f.len() - 1], &mut buf).is_err());
    }

    #[test]
    fn trailing_bytes_and_unknown_kinds_are_refused() {
        let mut b = body(&frame_of(|v| ToWorker::Close { session: SessionId(1) }.encode(v).unwrap()));
        b.push(0);
        assert!(ToWorker::decode(&b).is_err());
        assert!(ToWorker::decode(&[99]).is_err());
        assert!(FromWorker::decode(&[99]).is_err());
        assert!(ToWorker::decode(&[]).is_err());
    }

    #[test]
    fn oversize_is_refused_before_reading() {
        let mut huge = (MAX_FRAME as u32 + 1).to_le_bytes().to_vec();
        huge.extend_from_slice(&[0; 16]);
        let mut buf = Vec::new();
        assert!(matches!(read_frame(&mut &huge[..], &mut buf), Err(WireError::TooLarge)));
        assert!(buf.capacity() < 1024, "no allocation for the claimed size");
        let zero = 0u32.to_le_bytes();
        assert!(read_frame(&mut &zero[..], &mut buf).is_err());
        let mut v = Vec::new();
        let too_many = ToWorker::Audio { session: SessionId(1), generation: Generation(1), media_time: 0.0, samples: vec![0; MAX_SAMPLES + 1] };
        assert!(too_many.encode(&mut v).is_err());
        assert!(v.is_empty(), "nothing half-written");
        let too_much = ToWorker::Aac { session: SessionId(1), generation: Generation(1), media_time: 0.0, adts: vec![0; MAX_AAC + 1] };
        assert!(too_much.encode(&mut v).is_err() && v.is_empty());
    }

    #[test]
    fn claimed_sample_count_must_fit() {
        let mut b = body(&frame_of(|v| {
            ToWorker::Audio { session: SessionId(1), generation: Generation(1), media_time: 0.0, samples: vec![1; 4] }.encode(v).unwrap()
        }));
        // Claim more samples than the body holds.
        let at = 1 + 8 + 4 + 8;
        b[at..at + 4].copy_from_slice(&100u32.to_le_bytes());
        assert!(ToWorker::decode(&b).is_err());
        b[at..at + 4].copy_from_slice(&(MAX_SAMPLES as u32 + 1).to_le_bytes());
        assert!(ToWorker::decode(&b).is_err());
    }

    #[test]
    fn non_finite_times_are_refused() {
        let mut b = body(&frame_of(|v| {
            ToWorker::Audio { session: SessionId(1), generation: Generation(1), media_time: 0.0, samples: vec![] }.encode(v).unwrap()
        }));
        b[13..21].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(ToWorker::decode(&b).is_err());
    }

    #[test]
    fn long_text_is_clipped_at_a_char_boundary() {
        let text = "é".repeat(MAX_TEXT);
        let e = FromWorker::Event(CaptionEvent {
            session: SessionId(1),
            generation: Generation(1),
            cue: 0,
            revision: 0,
            kind: CueKind::Partial,
            start: 0.0,
            end: 0.0,
            text,
        });
        let f = frame_of(|v| e.encode(v).unwrap());
        let FromWorker::Event(back) = FromWorker::decode(&body(&f)).unwrap() else { panic!() };
        assert!(back.text.len() <= MAX_TEXT && back.text.chars().all(|c| c == 'é'));
    }
}
