//! The Linux side of `audio` (L1, L37); the API and docs are in `mod.rs`.
//!
//! L37 The app's own sounds play by writing a temp WAV and running `pw-play`, `paplay` or
//! `aplay` (the first that starts). The output choice is hidden on Linux, so `device` is
//! ignored. L45 The streams get the app's name through `PULSE_PROP` (`name_streams`), the
//! sounds through their player's own flags, so the `Watcher` has nothing to do.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cyex_settings::schema::OutputDevice;

use super::wav;
use crate::sound::{Look, RATE};

/// More sounds at once than this are dropped (a busy chat full of mentions).
const MAX_AT_ONCE: usize = 4;
static PLAYING: AtomicUsize = AtomicUsize::new(0);
static FILE_ID: AtomicUsize = AtomicUsize::new(0);
/// The player that last worked. Only a found one is kept, so a later try can still find one (L39).
static PLAYER: Mutex<Option<&'static str>> = Mutex::new(None);

/// L52 Set once `name_streams` put `PULSE_PROP` in place (not when it is the user's own).
static OURS: AtomicBool = AtomicBool::new(false);

/// L45 Names the web processes' audio streams: PipeWire and PulseAudio name a stream after
/// its process, which here would read "WebKitWebProcess". Called first in `main`, while the
/// app has one thread, so the web processes inherit it (WebKit has no other way to give them
/// an environment).
pub fn name_streams() {
    if let Some(v) = wav::pulse_prop_to_set(std::env::var_os("PULSE_PROP").as_deref()) {
        // SAFETY: called at the top of main, before any other thread exists.
        unsafe { std::env::set_var("PULSE_PROP", v) };
        OURS.store(true, Ordering::Relaxed);
    }
}

/// L52 `PULSE_PROP` is for the web processes only: what the app starts itself (a browser, a
/// sound player, a dialog, the updated app) runs without it, unless the user set it.
pub fn without_stream_name(cmd: &mut Command) -> &mut Command {
    if OURS.load(Ordering::Relaxed) {
        cmd.env_remove("PULSE_PROP");
    }
    cmd
}

pub struct Watcher;

impl Watcher {
    pub fn start(_icon: String, _streams: Look, _sounds: Look) -> Self {
        Self
    }
    pub fn restyle(&self, _streams: Look, _sounds: Look) {}
}

// L1 stub: list sinks and the default one through PulseAudio/PipeWire.
pub fn outputs() -> (Vec<OutputDevice>, String) {
    (Vec::new(), String::new())
}

/// The first player that starts; kept once found.
fn player() -> Option<&'static str> {
    let mut cached = PLAYER.lock().unwrap_or_else(|e| e.into_inner());
    if cached.is_none() {
        *cached = wav::PLAYERS.into_iter().find(|p| {
            without_stream_name(&mut Command::new(p))
                .arg("--version")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok()
        });
    }
    *cached
}

/// A cached player that no longer starts is forgotten, so the next sound looks again.
fn forget(player: &str) {
    let mut cached = PLAYER.lock().unwrap_or_else(|e| e.into_inner());
    if *cached == Some(player) {
        *cached = None;
    }
}

/// Plays stereo [`RATE`] sound; returns at once.
pub fn play(pcm: std::sync::Arc<[f32]>, _device: Option<String>) {
    if PLAYING.fetch_add(1, Ordering::SeqCst) >= MAX_AT_ONCE {
        PLAYING.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    let spawned = std::thread::Builder::new().name("sound".into()).spawn(move || {
        if let Err(e) = run(&pcm) {
            eprintln!("sound: {e}");
        }
        PLAYING.fetch_sub(1, Ordering::SeqCst);
    });
    if spawned.is_err() {
        PLAYING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Finds the player ahead of the first sound.
pub fn prime() {
    let _ = std::thread::Builder::new().name("sound".into()).spawn(|| {
        player();
    });
}

fn run(pcm: &[f32]) -> std::io::Result<()> {
    let Some(player) = player() else {
        return Err(std::io::Error::other("no pw-play, paplay or aplay"));
    };
    let file: PathBuf = wav::sound_dir(std::env::var_os("XDG_RUNTIME_DIR").as_deref(), std::env::temp_dir()).join(format!(
        "cyex-deck-sound-{}-{}.wav",
        std::process::id(),
        FILE_ID.fetch_add(1, Ordering::SeqCst)
    ));
    // create_new: never write through a file or link someone else put there.
    let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&file).and_then(|mut f| {
        std::io::Write::write_all(&mut f, &wav::encode(pcm, RATE, 2))
    });
    let result = written.and_then(|()| {
        let mut child = without_stream_name(&mut Command::new(player))
            .args(wav::args(player, &file))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .inspect_err(|_| forget(player))?;
        // A player that hangs can't hold the thread forever.
        let deadline = Instant::now() + Duration::from_secs((pcm.len() / 2 / RATE as usize) as u64 + 5);
        loop {
            if child.try_wait()?.is_some() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let _ = std::fs::remove_file(&file);
    result
}

/// L148 The sound server is probed while pages have players (`sound::server`).
pub const PROBES: bool = true;

/// L148 One probe of the sound server; `None` when it isn't reachable by path (tcp).
pub fn probe_sound_server() -> Option<crate::sound::server::Probe> {
    let path = super::pulse::server_path(std::env::var("PULSE_SERVER").ok().as_deref(), std::env::var("XDG_RUNTIME_DIR").ok().as_deref())?;
    Some(super::pulse::probe(&path, cookie(), Duration::from_secs(1)))
}

/// The client cookie (`PULSE_COOKIE`, else `~/.config/pulse/cookie`), read once; empty when none.
/// Without it the server still answers (with an error), which is all the probe needs.
fn cookie() -> &'static [u8] {
    static COOKIE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    COOKIE.get_or_init(|| {
        let file = std::env::var_os("PULSE_COOKIE").map(PathBuf::from).or_else(|| {
            let config = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
            Some(config.join("pulse").join("cookie"))
        });
        file.and_then(|f| std::fs::read(f).ok()).unwrap_or_default()
    })
}
