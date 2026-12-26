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
static PLAYER: Mutex<wav::Players> = Mutex::new(wav::Players::new());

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
/// L167 Same for `PULSE_SERVER`: they get the user's own (or none), not our link.
/// V118-15 And without the rest of what the app or its AppImage put into the environment.
pub fn without_stream_name(cmd: &mut Command) -> &mut Command {
    crate::sys::child_env::restore(cmd);
    if OURS.load(Ordering::Relaxed) {
        cmd.env_remove("PULSE_PROP");
    }
    if let Some(r) = ROUTE.get() {
        match &r.user {
            Some(v) => cmd.env("PULSE_SERVER", v),
            None => cmd.env_remove("PULSE_SERVER"),
        };
    }
    cmd
}

/// L167 The web processes reach the sound server through a link of ours
/// (`$XDG_RUNTIME_DIR/cyex-deck/pulse-<pid>`, their `PULSE_SERVER`), so a server that takes
/// connections and never answers can be cut off: without the link a new sound sink fails at
/// once and the video plays without sound, where it waited up to 30 s on the server and held
/// new video. Sinks already on the server keep their connection.
struct Route {
    link: PathBuf,
    target: PathBuf,
    /// The user's own `PULSE_SERVER`, for what the app starts.
    user: Option<std::ffi::OsString>,
}

static ROUTE: std::sync::OnceLock<Route> = std::sync::OnceLock::new();
/// L167 The link is cut (the server didn't answer the last probe). A lock, not a flag: the
/// first probe (`sound::server::current`) and the watch thread may both set it.
static CUT: Mutex<bool> = Mutex::new(false);

/// L167 Puts the link in place and points the web processes at it. Called in `main` while the
/// app has one thread (they inherit the environment). Not when the server can't be reached by
/// path (tcp), there's no socket at start (libpulse may find another server then), or
/// `CYEX_SOUND_ROUTE=0`.
pub fn route_streams() {
    let user = std::env::var_os("PULSE_SERVER");
    let runtime = std::env::var("XDG_RUNTIME_DIR").ok();
    let Some(dir) = runtime.as_deref().and_then(super::pulse::route_dir) else { return };
    if std::env::var_os("CYEX_SOUND_ROUTE").is_some_and(|v| v == "0") {
        return;
    }
    let Some(mut target) = super::pulse::server_path(user.as_deref().and_then(|v| v.to_str()), runtime.as_deref()) else { return };
    // Started by a copy of us that kept its link (an older build): follow it to the server.
    if target.starts_with(&dir) {
        match std::fs::read_link(&target) {
            Ok(t) => target = t,
            Err(_) => return,
        }
    }
    if std::fs::metadata(&target).is_err() || std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    sweep(&dir);
    let link = dir.join(format!("pulse-{}", std::process::id()));
    let _ = std::fs::remove_file(&link);
    if std::os::unix::fs::symlink(&target, &link).is_err() {
        return;
    }
    let mut value = std::ffi::OsString::from("unix:");
    value.push(&link);
    // SAFETY: called at the top of main, before any other thread exists.
    unsafe { std::env::set_var("PULSE_SERVER", value) };
    let _ = ROUTE.set(Route { link, target, user });
}

/// L167 Links of copies that are gone.
fn sweep(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name();
        if super::pulse::stale_link(&name.to_string_lossy(), |pid| std::path::Path::new(&format!("/proc/{pid}")).exists()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// L167 Link (`ok`) or cut the web processes' way to the sound server. Returns whether it's
/// routed at all: a new sink then fails at once while cut, whatever the server does.
pub fn route(ok: bool) -> bool {
    let Some(r) = ROUTE.get() else { return false };
    let mut cut = CUT.lock().unwrap_or_else(|e| e.into_inner());
    if *cut == ok {
        *cut = !ok;
        let done = if ok {
            let _ = std::fs::remove_file(&r.link);
            std::os::unix::fs::symlink(&r.target, &r.link)
        } else {
            std::fs::remove_file(&r.link)
        };
        if let Err(e) = done {
            eprintln!("sound server: link {}: {e}", if ok { "back" } else { "cut" });
        }
    }
    true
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

/// The first player that starts and hasn't failed; kept once found.
fn player() -> Option<&'static str> {
    PLAYER.lock().unwrap_or_else(|e| e.into_inner()).pick(|p| {
        without_stream_name(&mut Command::new(p))
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
    })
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

/// V118-107 How a player got on with a sound.
enum Played {
    Done,
    /// It ended at once with an error, or never started: the next player can still play it.
    Failed,
    /// It hung: too late for this sound.
    Hung,
}

fn run(pcm: &[f32]) -> std::io::Result<()> {
    let file: PathBuf = wav::sound_dir(std::env::var_os("XDG_RUNTIME_DIR").as_deref(), std::env::temp_dir()).join(format!(
        "cyex-deck-sound-{}-{}.wav",
        std::process::id(),
        FILE_ID.fetch_add(1, Ordering::SeqCst)
    ));
    // create_new: never write through a file or link someone else put there.
    let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&file).and_then(|mut f| {
        std::io::Write::write_all(&mut f, &wav::encode(pcm, RATE, 2))
    });
    let length = Duration::from_secs((pcm.len() / 2 / RATE as usize) as u64 + 5);
    let result = written.and_then(|()| {
        // V118-107 Each player once: one that can't play it makes way for the next.
        for _ in 0..wav::PLAYERS.len() {
            let Some(player) = player() else { break };
            match play_with(player, &file, length) {
                Played::Done => return Ok(()),
                how => {
                    eprintln!("sound: {player} {}", if matches!(how, Played::Hung) { "hung" } else { "failed" });
                    PLAYER.lock().unwrap_or_else(|e| e.into_inner()).failed(player);
                    if matches!(how, Played::Hung) {
                        return Ok(());
                    }
                }
            }
        }
        Err(std::io::Error::other("no pw-play, paplay or aplay that plays"))
    });
    let _ = std::fs::remove_file(&file);
    result
}

fn play_with(player: &'static str, file: &std::path::Path, length: Duration) -> Played {
    let Ok(mut child) = without_stream_name(&mut Command::new(player))
        .args(wav::args(player, file))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Played::Failed;
    };
    // A player that hangs can't hold the thread forever.
    let deadline = Instant::now() + length;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Played::Done,
            Ok(Some(_)) => return Played::Failed,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Played::Hung;
            }
        }
    }
}

/// L148 The sound server is probed while pages have players (`sound::server`).
pub const PROBES: bool = true;

/// L148 One probe of the sound server; `None` when it isn't reachable by path (tcp).
/// L167 The server itself, not our link.
pub fn probe_sound_server() -> Option<crate::sound::server::Probe> {
    let path = match ROUTE.get() {
        Some(r) => r.target.clone(),
        None => super::pulse::server_path(std::env::var("PULSE_SERVER").ok().as_deref(), std::env::var("XDG_RUNTIME_DIR").ok().as_deref())?,
    };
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
