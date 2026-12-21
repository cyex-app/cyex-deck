//! L148 Watches the sound server while a page has players (Linux). WebKitGTK waits on the
//! server, on the page's main thread, for every pause, play, seek, volume change and player
//! teardown, without a time limit: a stalled server froze every window (sweep A, 2026/12/08).
//! A thread probes it about every 2 s (`sys::audio::probe_sound_server`, 1 s limit) and tells
//! the pages "ok", "stalled", "full" (L165) or "gone" (`sound:server`); they hold those calls
//! until it's back.
//! L167 The pages see the server as their new players meet it: behind our link
//! (`sys::audio::route`), cut while it doesn't answer, a stalled server reads "full" (a new
//! sink fails at once, the video plays without sound).
//! The watchdog restarts a hung page at most every 2 min meanwhile (L148, `windows::paint`). Idle while
//! no page has a player; never on the GTK thread. Windows: no probe, always "ok".

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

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

/// L167 Links or cuts the web processes' way to the server, then says what a page's new player
/// meets: a stalled server behind a cut link is "full" to it (the sink fails at once).
fn seen(p: Probe) -> Probe {
    seen_as(p, crate::sys::audio::route(p == Probe::Ok))
}

fn seen_as(p: Probe, routed: bool) -> Probe {
    if routed && p == Probe::Stalled { Probe::Full } else { p }
}

/// Between probes.
const EVERY: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Server {
    /// Windows with players.
    watchers: Mutex<HashSet<String>>,
    /// What the last probe found, and when.
    state: Mutex<Option<(Probe, Instant)>>,
    thread: Mutex<Option<std::thread::Thread>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn init(app: &AppHandle) {
    app.manage(Server::default());
}

/// L167 A probe older than this (the watch thread slept: no players) is a guess.
const FRESH: Duration = Duration::from_secs(5);

/// L165 What the server looks like now. The first time, one probe right here (a blocking call:
/// never on the GTK thread), so a page's first player never builds its pipeline on a guess: a
/// sink built while the server takes connections and doesn't answer waits on it for up to 30 s.
/// L167 Also when the last probe is older than `FRESH` (players came after a while without
/// any, or a page reloaded): the link must be cut before a deaf server's first new sink.
pub fn current(app: &AppHandle) -> &'static str {
    let Some(s) = app.try_state::<Server>() else { return "ok" };
    if let Some((p, at)) = *lock(&s.state)
        && (at.elapsed() < FRESH || !crate::sys::audio::PROBES)
    {
        return p.as_str();
    }
    if !crate::sys::audio::PROBES {
        return "ok";
    }
    let p = seen(crate::sys::audio::probe_sound_server().unwrap_or(Probe::Ok));
    let mut st = lock(&s.state);
    let before = st.replace((p, Instant::now())).map(|(b, _)| b);
    if before != Some(p) {
        if p != Probe::Ok || before.is_some() {
            eprintln!("sound server: {}", p.as_str());
        }
        crate::windows::paint::sound_stalled(app, p != Probe::Ok);
        if before.is_some() {
            let _ = app.emit("sound:server", p.as_str());
        }
    }
    p.as_str()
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
    lock(&s.state).map_or(Probe::Ok, |(p, _)| p).as_str()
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
        let p = seen(crate::sys::audio::probe_sound_server().unwrap_or(Probe::Ok));
        let before = lock(&s.state).replace((p, Instant::now())).map(|(b, _)| b);
        if before.unwrap_or(Probe::Ok) != p {
            eprintln!("sound server: {}", p.as_str());
            crate::windows::paint::sound_stalled(&app, p != Probe::Ok);
            let _ = app.emit("sound:server", p.as_str());
        }
        std::thread::park_timeout(EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L167 Behind the link a server that doesn't answer holds no new video ("full": a new
    /// sink fails at once); without it, "stalled" still makes new video wait.
    #[test]
    fn l167_a_cut_link_turns_stalled_into_full() {
        assert_eq!(seen_as(Probe::Stalled, true), Probe::Full);
        assert_eq!(seen_as(Probe::Stalled, false), Probe::Stalled);
        for p in [Probe::Ok, Probe::Full, Probe::Gone] {
            assert_eq!(seen_as(p, true), p);
            assert_eq!(seen_as(p, false), p);
        }
    }
}
