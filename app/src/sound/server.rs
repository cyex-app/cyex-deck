//! L148 Watches the sound server while a page has players (Linux). WebKitGTK waits on the
//! server, on the page's main thread, for every pause, play, seek, volume change and player
//! teardown, without a time limit: a stalled server froze every window (sweep A, 2026/12/08).
//! A thread probes it about every 2 s (`sys::audio::probe_sound_server`, 1 s limit) and tells
//! the pages "ok", "stalled", "full" (L165) or "gone" (`sound:server`); they hold those calls
//! until it's back.
//! The watchdog restarts a hung page at most every 2 min meanwhile (L148, `windows::paint`). Idle while
//! no page has a player; never on the GTK thread. Windows: no probe, always "ok".

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};

/// What a probe found.
// Windows never probes (`sys::audio::PROBES`).
#[cfg_attr(windows, allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    Ok,
    /// Connected, but no answer within the limit.
    Stalled,
    /// L165 It stopped accepting and its backlog is full: a connect fails at once (EAGAIN), so a
    /// new player's sound sink fails at once too and the video plays without sound.
    Full,
    /// No socket, or it refused us.
    Gone,
}

impl Probe {
    pub fn as_str(self) -> &'static str {
        match self {
            Probe::Ok => "ok",
            Probe::Stalled => "stalled",
            Probe::Full => "full",
            Probe::Gone => "gone",
        }
    }
}

/// Between probes.
const EVERY: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Server {
    /// Windows with players.
    watchers: Mutex<HashSet<String>>,
    state: Mutex<Option<Probe>>,
    thread: Mutex<Option<std::thread::Thread>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn init(app: &AppHandle) {
    app.manage(Server::default());
}

/// L165 What the server looks like now. The first time, one probe right here (a blocking call:
/// never on the GTK thread), so a page's first player never builds its pipeline on a guess: a
/// sink built while the server takes connections and doesn't answer waits on it for up to 30 s.
pub fn current(app: &AppHandle) -> &'static str {
    let Some(s) = app.try_state::<Server>() else { return "ok" };
    if let Some(p) = *lock(&s.state) {
        return p.as_str();
    }
    if !crate::sys::audio::PROBES {
        return "ok";
    }
    let p = crate::sys::audio::probe_sound_server().unwrap_or(Probe::Ok);
    let mut st = lock(&s.state);
    if st.is_none() {
        *st = Some(p);
        if p != Probe::Ok {
            eprintln!("sound server: {}", p.as_str());
            crate::windows::paint::sound_stalled(app, true);
        }
    }
    st.unwrap_or(p).as_str()
}

/// A window has players (`on`) or none left. Returns what the server last looked like.
pub fn watch(app: &AppHandle, label: &str, on: bool) -> &'static str {
    let Some(s) = app.try_state::<Server>() else { return "ok" };
    {
        let mut w = lock(&s.watchers);
        if on {
            w.insert(label.to_owned());
        } else {
            w.remove(label);
        }
    }
    if on {
        wake(app, &s);
    }
    lock(&s.state).unwrap_or(Probe::Ok).as_str()
}

/// A window closed.
pub fn forget(app: &AppHandle, label: &str) {
    if let Some(s) = app.try_state::<Server>() {
        lock(&s.watchers).remove(label);
    }
}

fn wake(app: &AppHandle, s: &Server) {
    if !crate::sys::audio::PROBES {
        return;
    }
    let mut t = lock(&s.thread);
    if let Some(t) = t.as_ref() {
        t.unpark();
        return;
    }
    let app = app.clone();
    match std::thread::Builder::new().name("sound server".into()).spawn(move || run(app)) {
        Ok(h) => *t = Some(h.thread().clone()),
        Err(e) => eprintln!("sound server: no thread: {e}"),
    }
}

fn run(app: AppHandle) {
    loop {
        let Some(s) = app.try_state::<Server>() else { return };
        if lock(&s.watchers).is_empty() {
            std::thread::park();
            continue;
        }
        // None: no server we can reach by path (tcp): nothing to watch, stays "ok".
        let p = crate::sys::audio::probe_sound_server().unwrap_or(Probe::Ok);
        let before = lock(&s.state).replace(p);
        if before.unwrap_or(Probe::Ok) != p {
            eprintln!("sound server: {}", p.as_str());
            crate::windows::paint::sound_stalled(&app, p != Probe::Ok);
            let _ = app.emit("sound:server", p.as_str());
        }
        std::thread::park_timeout(EVERY);
    }
}
