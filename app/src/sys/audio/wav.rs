//! L37 Pure helpers for playing the app's sounds through a command-line player on Linux:
//! a 16-bit PCM WAV encoder and the list of players with their arguments.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Players tried in order: PipeWire, PulseAudio, ALSA.
pub const PLAYERS: [&str; 3] = ["pw-play", "paplay", "aplay"];

/// V118-107 The player in use. One that starts but can't play (`pw-play` where PulseAudio has the
/// speakers) is passed over for the next; once all failed, the next sound looks from the top.
pub struct Players {
    good: Option<&'static str>,
    bad: Vec<&'static str>,
}

impl Players {
    pub const fn new() -> Self {
        Self { good: None, bad: Vec::new() }
    }

    /// The player to use: the one kept, else the first that `starts` and hasn't failed.
    pub fn pick(&mut self, starts: impl Fn(&str) -> bool) -> Option<&'static str> {
        if self.good.is_none() {
            self.good = PLAYERS.into_iter().find(|p| !self.bad.contains(p) && starts(p));
            if self.good.is_none() {
                self.bad.clear();
            }
        }
        self.good
    }

    pub fn failed(&mut self, player: &'static str) {
        if self.good == Some(player) {
            self.good = None;
        }
        if !self.bad.contains(&player) {
            self.bad.push(player);
        }
        // All of them: the sound server is away, not the players.
        if self.bad.len() == PLAYERS.len() {
            self.bad.clear();
        }
    }
}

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

/// L45 The name the mixer shows for the app's streams and sounds, and its icon.
const APP_NAME: &str = "cyex deck";
const ICON_NAME: &str = "cyex-deck";

/// L45 `PULSE_PROP` for the web processes: libpulse (and pipewire-pulse behind it) reads
/// space-separated `key='value'` pairs from it, so the mixer says "cyex deck", not
/// "WebKitWebProcess".
pub fn pulse_prop() -> String {
    format!("application.name='{APP_NAME}' application.icon_name='{ICON_NAME}' media.role='video'")
}

/// L45 What to set `PULSE_PROP` to, given what it holds now: only when the user has not set it.
pub fn pulse_prop_to_set(current: Option<&OsStr>) -> Option<String> {
    match current {
        Some(v) if !v.is_empty() => None,
        _ => Some(pulse_prop()),
    }
}

/// The arguments that play `file` quietly with `player`, under the app's name (L45; `aplay`
/// talks to ALSA and has no name to give).
pub fn args(player: &str, file: &Path) -> Vec<std::ffi::OsString> {
    let mut a: Vec<std::ffi::OsString> = Vec::new();
    match player {
        "aplay" => a.push("-q".into()),
        "pw-play" => {
            a.push("--properties".into());
            a.push(format!("{{ application.name = \"{APP_NAME}\" application.icon-name = \"{ICON_NAME}\" }}").into());
        }
        "paplay" => {
            a.push(format!("--client-name={APP_NAME}").into());
            a.push(format!("--property=application.icon_name={ICON_NAME}").into());
        }
        _ => {}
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
    fn v118_107_a_player_that_fails_makes_way_for_the_next() {
        let mut p = Players::new();
        let all = |_: &str| true;
        assert_eq!(p.pick(all), Some("pw-play"));
        p.failed("pw-play");
        assert_eq!(p.pick(all), Some("paplay"));
        assert_eq!(p.pick(|_| false), Some("paplay"), "kept once it's picked");
        p.failed("paplay");
        assert_eq!(p.pick(|p| p != "aplay"), None);
        // The sound server was away: the next sound tries from the top again.
        assert_eq!(p.pick(all), Some("pw-play"));
        for name in PLAYERS {
            assert_eq!(p.pick(all), Some(name));
            p.failed(name);
        }
        assert_eq!(p.pick(all), Some("pw-play"), "the very next sound plays");
    }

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
        assert_eq!(args("aplay", f), vec![OsStr::new("-q").to_owned(), f.as_os_str().to_owned()]);
    }

    #[test]
    fn l45_players_get_the_app_name() {
        let f = Path::new("/tmp/a.wav");
        let pw = args("pw-play", f);
        assert_eq!(pw[0], "--properties");
        assert!(pw[1].to_string_lossy().contains("application.name = \"cyex deck\""));
        assert_eq!(pw.last().unwrap(), f.as_os_str());
        let pa = args("paplay", f);
        assert_eq!(pa[0], "--client-name=cyex deck");
        assert_eq!(pa.last().unwrap(), f.as_os_str());
    }

    #[test]
    fn l45_pulse_prop_names_the_app_unless_set() {
        let p = pulse_prop();
        assert!(p.contains("application.name='cyex deck'") && p.contains("media.role='video'"));
        assert_eq!(pulse_prop_to_set(None), Some(p.clone()));
        assert_eq!(pulse_prop_to_set(Some(OsStr::new(""))), Some(p));
        assert_eq!(pulse_prop_to_set(Some(OsStr::new("media.role=game"))), None);
    }
}
