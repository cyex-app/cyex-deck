//! L37 Pure helpers for playing the app's sounds through a command-line player on Linux:
//! a 16-bit PCM WAV encoder and the list of players with their arguments.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Players tried in order: PipeWire, PulseAudio, ALSA.
pub const PLAYERS: [&str; 3] = ["pw-play", "paplay", "aplay"];

/// Interleaved f32 (-1..1) as a 16-bit PCM WAV; samples outside the range are clamped.
pub fn encode(pcm: &[f32], rate: u32, channels: u16) -> Vec<u8> {
    let data = (pcm.len() * 2) as u32;
    let block = channels * 2;
    let mut out = Vec::with_capacity(44 + pcm.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * block as u32).to_le_bytes());
    out.extend_from_slice(&block.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in pcm {
        // NaN becomes 0 through the clamp-then-cast.
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// The arguments that play `file` quietly with `player`.
pub fn args(player: &str, file: &Path) -> Vec<std::ffi::OsString> {
    let mut a: Vec<std::ffi::OsString> = Vec::new();
    if player == "aplay" {
        a.push("-q".into());
    }
    a.push(file.as_os_str().to_owned());
    a
}

/// L39 Where a temp sound file goes: `$XDG_RUNTIME_DIR` (private to the user) when it is a full
/// path, else `fallback` (the shared temp folder).
#[cfg(any(target_os = "linux", test))]
pub fn sound_dir(runtime: Option<&OsStr>, fallback: PathBuf) -> PathBuf {
    match runtime.map(PathBuf::from) {
        Some(p) if p.is_absolute() || p.has_root() => p,
        _ => fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_length() {
        let w = encode(&[0.0, 0.5, -0.5, 1.0], 48_000, 2);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()), 36 + 8);
        assert_eq!(u16::from_le_bytes(w[20..22].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(w[22..24].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 48_000);
        assert_eq!(u32::from_le_bytes(w[28..32].try_into().unwrap()), 192_000);
        assert_eq!(u16::from_le_bytes(w[32..34].try_into().unwrap()), 4);
        assert_eq!(u16::from_le_bytes(w[34..36].try_into().unwrap()), 16);
        assert_eq!(&w[36..40], b"data");
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 8);
        assert_eq!(w.len(), 44 + 8);
    }

    #[test]
    fn clamps_and_converts() {
        let w = encode(&[2.0, -3.0, f32::NAN, 0.5], 48_000, 2);
        let s: Vec<i16> = w[44..]
            .chunks(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(s, [32767, -32767, 0, 16384]);
    }

    #[test]
    fn empty_is_header_only() {
        assert_eq!(encode(&[], 48_000, 2).len(), 44);
    }

    #[test]
    fn players_order() {
        assert_eq!(PLAYERS[0], "pw-play");
        assert_eq!(PLAYERS.len(), 3);
    }

    #[test]
    fn l39_sound_files_prefer_the_runtime_dir() {
        let tmp = PathBuf::from("/tmp");
        assert_eq!(sound_dir(Some(OsStr::new("/run/user/1000")), tmp.clone()), PathBuf::from("/run/user/1000"));
        assert_eq!(sound_dir(Some(OsStr::new("")), tmp.clone()), tmp);
        assert_eq!(sound_dir(Some(OsStr::new("relative")), tmp.clone()), tmp);
        assert_eq!(sound_dir(None, tmp.clone()), tmp);
    }

    #[test]
    fn aplay_is_quiet() {
        let f = Path::new("/tmp/a.wav");
        assert_eq!(args("aplay", f).len(), 2);
        assert_eq!(args("pw-play", f), vec![f.as_os_str().to_owned()]);
    }
}
