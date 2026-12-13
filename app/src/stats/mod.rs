//! V115-ST2 Watch stats (15), the app side. Everything stays on this PC: no network here and
//! nothing of the data in logs (`guard_tests.rs`). Off: nothing loaded, no timers, no files;
//! each report costs one settings read. On: the store loads on the first count or query,
//! does its file work on blocking threads, writes side files at most once a minute (one
//! sleeping task, only while something waits) and on exit. Writers check the switch under the
//! store's lock, so turning stats off never brings the store back (V115-ST2).

pub mod cards;
pub mod chat;
pub mod export;
pub mod vods;
pub mod watch;

#[cfg(test)]
mod guard_tests;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cyex_settings::Partition;
use cyex_settings::schema::{Accounts, StatsSettings};
use cyex_stats::{Store, WatchDelete, WatchStatus};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use crate::settings::Settings;
use crate::windows::MAIN;

const CHANGED_EVENT: &str = "stats:changed";
/// `stats:changed` at most this often.
const EMIT_EVERY: Duration = Duration::from_secs(60);
/// Side files and chat counts wait at most this long.
const FLUSH_AFTER: Duration = Duration::from_secs(60);
/// The query cache (and, while off, the whole store) goes this long after the last query.
const DROP_AFTER: Duration = Duration::from_secs(120);
/// Asks a window for what it counted (a close, the app quitting).
const FLUSH_EVENT: &str = "stats:flush";
/// How long a close or quit waits for that answer.
const CLOSE_WAIT: Duration = Duration::from_millis(600);

#[derive(Default)]
pub struct State {
    store: Mutex<Option<Store>>,
    /// Stats and chat activity are on: the chat hook's only check.
    chat_on: AtomicBool,
    flush_planned: AtomicBool,
    last_emit: Mutex<Option<Instant>>,
    emit_waiting: AtomicBool,
    /// Bumped by every query; a planned cache drop runs only if no newer query came.
    queries: AtomicU64,
    pub(crate) last_card: Mutex<Option<Instant>>,
    /// Stats on, as the last settings change saw it: off after on drops the store.
    on: AtomicBool,
    /// V115-ST2 Windows whose page counts or holds pieces: a close waits for their last send.
    counting: Mutex<HashSet<String>>,
    /// Windows asked for their last send, and what wakes the wait.
    closing: Mutex<HashMap<String, Arc<Notify>>>,
    /// The quit already waited once.
    exiting: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// No IO: the state and the chat hook's flag.
pub fn init(app: &AppHandle) {
    app.manage(State::default());
    settings_changed(app);
}

pub fn settings(app: &AppHandle) -> std::sync::Arc<StatsSettings> {
    app.state::<Settings>().read_arc::<StatsSettings>(Partition::Stats)
}

/// The stats partition changed. Turned off: what was counted is written, then nothing stays
/// in memory. Never waits for the store's lock (a long query may hold it): the drop runs on a
/// blocking thread (V115-ST2).
pub fn settings_changed(app: &AppHandle) {
    let s = settings(app);
    let Some(state) = app.try_state::<State>() else { return };
    state.chat_on.store(s.enabled && s.chat, Ordering::Relaxed);
    if !turned_off(&state.on, s.enabled) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<State>();
        let mut store = lock(&state.store);
        // On again meanwhile: it stays.
        if settings(&app).enabled {
            return;
        }
        if let Some(s) = store.as_mut()
            && let Err(e) = s.flush()
        {
            eprintln!("stats: {e}");
        }
        *store = None;
    });
}

/// On before, off now.
fn turned_off(on: &AtomicBool, enabled: bool) -> bool {
    on.swap(enabled, Ordering::AcqRel) && !enabled
}

pub(crate) fn chat_on(app: &AppHandle) -> bool {
    app.try_state::<State>().is_some_and(|s| s.chat_on.load(Ordering::Relaxed))
}

fn new_store(app: &AppHandle) -> Option<Store> {
    let root = crate::paths::config(app).ok()?.join("stats");
    Some(Store::new(root, Box::new(cyex_stats::clock::system_offset), Box::new(now_ms)))
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

/// Runs `f` on what `slot` holds, made by `make` on first use, only if `gate` lets it through.
/// The gate runs under the lock: a switch turned off before it can't bring the store back, and
/// a drop planned after it waits for `f`.
fn with_slot<S, C, T>(
    slot: &Mutex<Option<S>>,
    gate: impl FnOnce() -> Option<C>,
    make: impl FnOnce() -> Option<S>,
    f: impl FnOnce(&mut S, C) -> T,
) -> Option<T> {
    let mut guard = lock(slot);
    let c = gate()?;
    if guard.is_none() {
        *guard = make();
    }
    guard.as_mut().map(|s| f(s, c))
}

/// Runs `f` on the store (made on first use). Blocking: call from a blocking thread.
pub(crate) fn with_store<T>(app: &AppHandle, f: impl FnOnce(&mut Store) -> T) -> Option<T> {
    let state = app.try_state::<State>()?;
    with_slot(&state.store, || Some(()), || new_store(app), |s, ()| f(s))
}

/// A write: runs only while stats are on and `want` says so, with the settings read under the
/// lock. Off: `None`, and no store is made. Blocking: call from a blocking thread.
pub(crate) fn counting<T>(
    app: &AppHandle,
    want: impl FnOnce(&StatsSettings) -> bool,
    f: impl FnOnce(&mut Store, &StatsSettings) -> T,
) -> Option<T> {
    let state = app.try_state::<State>()?;
    let gate = || Some(settings(app)).filter(|s| s.enabled && want(s));
    with_slot(&state.store, gate, || new_store(app), |store, s| f(store, &s))
}

/// V115-ST2 A window's page counts or holds pieces (`true`), or sent its last (`false`).
pub(crate) fn window_counts(app: &AppHandle, label: &str, open: bool) {
    let Some(state) = app.try_state::<State>() else { return };
    if open {
        // A window that was asked for its last send is going: it does not count again, or its
        // close would be held a second time with nobody left to finish it.
        if !lock(&state.closing).contains_key(label) {
            lock(&state.counting).insert(label.to_owned());
        }
        return;
    }
    let mut set = lock(&state.counting);
    set.remove(label);
    drop(set);
    if let Some(n) = lock(&state.closing).get(label) {
        n.notify_one();
    }
}

/// A window goes: what it counted is asked for first, waited for at most 600 ms. True: the
/// close is held (the window is closed again once it answered).
pub fn hold_close(window: &tauri::Window) -> bool {
    let app = window.app_handle();
    let Some(state) = app.try_state::<State>() else { return false };
    let label = window.label().to_owned();
    if !lock(&state.counting).contains(&label) {
        lock(&state.closing).remove(&label);
        return false;
    }
    let Some(wait) = ask(app, &label) else { return true };
    let window = window.clone();
    tauri::async_runtime::spawn(async move {
        let _ = tokio::time::timeout(CLOSE_WAIT, wait.notified()).await;
        lock(&window.app_handle().state::<State>().counting).remove(window.label());
        let _ = window.close();
    });
    true
}

/// The app quits (Tray › Quit, the main window closed): every counting window is asked first.
/// True: the quit is held and asked for again once they answered.
pub fn hold_exit(app: &AppHandle, code: Option<i32>) -> bool {
    let Some(state) = app.try_state::<State>() else { return false };
    // A restart can't be held.
    if code == Some(tauri::RESTART_EXIT_CODE) || state.exiting.swap(true, Ordering::AcqRel) {
        return false;
    }
    let labels: Vec<String> = lock(&state.counting).iter().cloned().collect();
    let waits: Vec<Arc<Notify>> = labels.iter().filter_map(|l| ask(app, l)).collect();
    if waits.is_empty() {
        return false;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let all = async {
            for w in waits {
                w.notified().await;
            }
        };
        let _ = tokio::time::timeout(CLOSE_WAIT, all).await;
        app.exit(code.unwrap_or(0));
    });
    true
}

/// Asks a window for its last send. `None`: already asked.
fn ask(app: &AppHandle, label: &str) -> Option<Arc<Notify>> {
    let state = app.state::<State>();
    let mut closing = lock(&state.closing);
    if closing.contains_key(label) {
        return None;
    }
    let n = Arc::new(Notify::new());
    closing.insert(label.to_owned(), n.clone());
    drop(closing);
    let _ = app.emit_to(label, FLUSH_EVENT, ());
    Some(n)
}

/// A window is gone.
pub fn forget(app: &AppHandle, label: &str) {
    let Some(state) = app.try_state::<State>() else { return };
    lock(&state.counting).remove(label);
    lock(&state.closing).remove(label);
}

/// A query off the runtime's workers. Works while stats are off (read-only).
pub async fn query<T: Send + 'static>(app: &AppHandle, f: impl FnOnce(&mut Store) -> T + Send + 'static) -> Option<T> {
    let a = app.clone();
    let out = tauri::async_runtime::spawn_blocking(move || with_store(&a, f)).await.ok().flatten();
    plan_drop(app);
    out
}

/// 2 min after the last query: the month cache goes; while off, the whole store.
fn plan_drop(app: &AppHandle) {
    let Some(state) = app.try_state::<State>() else { return };
    let n = state.queries.fetch_add(1, Ordering::Relaxed) + 1;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(DROP_AFTER).await;
        if app.state::<State>().queries.load(Ordering::Relaxed) != n {
            return;
        }
        let on = settings(&app).enabled;
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let state = app.state::<State>();
            let mut store = lock(&state.store);
            match store.as_mut() {
                Some(s) if on => s.drop_cache(),
                Some(s) => {
                    let _ = s.flush();
                    *store = None;
                }
                None => {}
            }
        })
        .await;
    });
}

/// Something was counted: windows hear about it at most once a minute.
pub(crate) fn changed(app: &AppHandle) {
    let Some(state) = app.try_state::<State>() else { return };
    let mut last = lock(&state.last_emit);
    if last.is_some_and(|t| t.elapsed() < EMIT_EVERY) {
        state.emit_waiting.store(true, Ordering::Relaxed);
        return;
    }
    *last = Some(Instant::now());
    state.emit_waiting.store(false, Ordering::Relaxed);
    let _ = app.emit_to(MAIN, CHANGED_EVENT, ());
}

/// Right away (a delete), and the minute starts over.
fn changed_now(app: &AppHandle) {
    if let Some(state) = app.try_state::<State>() {
        *lock(&state.last_emit) = Some(Instant::now());
        state.emit_waiting.store(false, Ordering::Relaxed);
    }
    let _ = app.emit_to(MAIN, CHANGED_EVENT, ());
}

/// Side files wait for one sleeping task, made only when the first change waits.
pub(crate) fn plan_flush(app: &AppHandle) {
    let Some(state) = app.try_state::<State>() else { return };
    if state.flush_planned.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FLUSH_AFTER).await;
        let state = app.state::<State>();
        state.flush_planned.store(false, Ordering::Release);
        let a = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let state = a.state::<State>();
            if let Some(s) = lock(&state.store).as_mut()
                && let Err(e) = s.flush()
            {
                eprintln!("stats: {e}");
            }
        })
        .await;
        if state.emit_waiting.load(Ordering::Relaxed) {
            changed(&app);
        }
    });
}

/// At exit: whatever waits is written now.
pub fn flush_now(app: &AppHandle) {
    let Some(state) = app.try_state::<State>() else { return };
    if let Some(s) = lock(&state.store).as_mut()
        && let Err(e) = s.flush()
    {
        eprintln!("stats: {e}");
    }
}

pub async fn status(app: &AppHandle) -> WatchStatus {
    let on = settings(app).enabled;
    query(app, move |q| q.status(on)).await.unwrap_or_default()
}

pub async fn delete(app: &AppHandle, scope: WatchDelete) -> Result<(), String> {
    let done = query(app, move |q| q.delete(&scope)).await;
    changed_now(app);
    match done {
        Some(Ok(())) => Ok(()),
        Some(Err(e)) => {
            eprintln!("stats: delete: {e}");
            Err("Couldn't delete all of it.".into())
        }
        None => Err("Couldn't delete all of it.".into()),
    }
}

/// Account id -> login, for chat activity.
pub fn account_logins(app: &AppHandle) -> HashMap<String, String> {
    app.state::<Settings>()
        .read_arc::<Accounts>(Partition::Accounts)
        .list
        .iter()
        .map(|a| (a.user_id.clone(), a.login.clone()))
        .collect()
}

pub fn current_account(app: &AppHandle) -> Option<String> {
    app.state::<Settings>().read_arc::<Accounts>(Partition::Accounts).default_id.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_on_to_off_drops_the_store() {
        let on = AtomicBool::new(false);
        assert!(!turned_off(&on, false));
        assert!(!turned_off(&on, true));
        assert!(!turned_off(&on, true));
        assert!(turned_off(&on, false));
        assert!(!turned_off(&on, false));
    }

    #[test]
    fn a_closed_gate_never_makes_or_touches_the_store() {
        // V115-ST2 Turned off before the write got the lock: nothing is made, nothing written.
        let slot: Mutex<Option<Vec<u8>>> = Mutex::new(None);
        let made = std::cell::Cell::new(false);
        let out = with_slot(&slot, || None::<()>, || { made.set(true); Some(Vec::new()) }, |v, ()| v.push(1));
        assert!(out.is_none() && !made.get() && lock(&slot).is_none());
        // On: made once, written.
        assert!(with_slot(&slot, || Some(()), || Some(Vec::new()), |v, ()| v.push(1)).is_some());
        // Off with a store loaded (a query while off): still not written.
        assert!(with_slot(&slot, || None::<()>, || Some(Vec::new()), |v, ()| v.push(2)).is_none());
        assert_eq!(lock(&slot).as_deref(), Some(&[1u8][..]));
    }
}
