//! V110-F01..F03 Keeps windows painting. A window could stop drawing while its page still
//! ran (frozen frame, typing not shown) after a monitor, power or GPU change. Three ways
//! back, all ending in the nudge (`sys::paint::nudge`):
//! - F01 WebView2's `ProcessFailed`: a renderer that died or hangs reloads its page; a GPU
//!   process that went away nudges every window.
//! - F02 The main page pings once a second from an animation frame (`ui/src/lib/frameWatch.ts`).
//!   No ping for 3 s while the window is shown and the page still answers: nudge. Still
//!   none 3 s later: reload, at most once per 2 min.
//! - V118-10 The browser process ended (WebView2 can't come back from that in the same run), or
//!   a restarted page still doesn't answer: the app starts itself again (`relaunch`).
//! - F03 Display, DPI, resume, monitor-on and unlock: every window is nudged after 500 ms.
//!
//! Each step goes to stderr and to `logs\paint.log` in the local data folder.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, Webview, WebviewWindow};

use crate::sys::paint::{Failure, Notice};

mod decide;
mod log;
mod relaunch;
pub mod steps;

pub use relaunch::{Show, resume};

#[allow(unused_imports)] // the module's public names, as before the split
pub use decide::{Gate, HUNG, Page, RELOAD_GAP, RETRY, RateLimit, STALL, Step, decide, hung, stalled};
use decide::{
    LOAD_GRACE, WINDOWS_HUNG, answers_late, disk_wait, held_after, hung_wait, later, may_restart, next_streak, process_hung, restart_app,
    skipped_reload,
};
pub(super) use log::log;

/// A hidden page in the foreground window is nudged at most this often (never reloaded).
const HIDDEN_GAP: Duration = Duration::from_secs(60);
/// A page that crashed or hung reloads at most this often.
const CRASH_GAP: Duration = Duration::from_secs(5);
/// Display and power changes settle this long before the nudge.
const SETTLE: Duration = Duration::from_millis(500);
const TICK: Duration = Duration::from_secs(1);
/// A tick this late means the app didn't run (sleep, hibernate): every clock starts over.
const SUSPEND_GAP: Duration = Duration::from_secs(5);
/// V118-70 No answer for this long: the stacks go to the log.
const STACKS_AFTER: Duration = Duration::from_secs(5);
/// L133 A hung page is restarted at most this often.
const HUNG_GAP: Duration = Duration::from_secs(30);

struct Entry {
    page: Page,
    /// Last tick's gate, to give a fresh start when the window comes back.
    gate: Gate,
    reloads: RateLimit,
    hidden_nudges: RateLimit,
    /// V110-F16 After a skipped reload: one more nudge per reload gap, not one per retry.
    skipped_nudges: RateLimit,
    /// The stall (its `frame`) already logged as unanswered.
    unanswered: Option<Instant>,
    /// V118-10 Hang restarts since its last frame.
    hang_restarts: u32,
}

impl Entry {
    fn new(now: Instant, visible: bool) -> Self {
        Self {
            page: Page::fresh(now, visible),
            gate: Gate::default(),
            reloads: RateLimit::new(RELOAD_GAP),
            hidden_nudges: RateLimit::new(HIDDEN_GAP),
            skipped_nudges: RateLimit::new(RELOAD_GAP),
            unanswered: None,
            hang_restarts: 0,
        }
    }
}

pub struct Paint {
    /// Pages that ping (the main window), by window label.
    pages: Mutex<HashMap<String, Entry>>,
    /// Webviews with the `ProcessFailed` handler.
    attached: Mutex<HashSet<String>>,
    crash_reloads: Mutex<HashMap<String, RateLimit>>,
    /// V118-10 Webviews with a crash reload waiting for its turn.
    reload_waits: Mutex<HashSet<String>>,
    nudge_round: AtomicU64,
    asleep: AtomicBool,
    monitor_off: AtomicBool,
    locked: AtomicBool,
    dragging: AtomicBool,
    /// Windows reports the monitor's state once right after the sign-up: not a change.
    monitor_known: AtomicBool,
    /// L133 L145 Restarts of the hung web process (Linux; all windows share it), whoever saw it.
    hung_restarts: Mutex<RateLimit>,
    /// L145 When the main page last answered a script (Linux); may lie ahead (load grace).
    process_answer: Mutex<Option<Instant>>,
    /// L145 The current hang is logged.
    process_logged: AtomicBool,
    /// L163 At the last tick without an answer the web process waited on the disk.
    on_disk: AtomicBool,
    /// L163 The current disk wait is logged.
    disk_logged: AtomicBool,
    /// V118-70 The stacks of this silence are in the log.
    stacked: AtomicBool,
    /// L146 The last hang restart: pages loading soon after start their players held.
    last_restart: Mutex<Option<Instant>>,
    /// L163 The hang restart before `last_restart`.
    prev_restart: Mutex<Option<Instant>>,
    /// V117-26 Hang restarts in a row, each within `REPEAT_RESTART` of the one before.
    restart_streak: AtomicU32,
    /// L148 The sound system doesn't answer (stalled or gone).
    sound_stalled: AtomicBool,
    #[cfg(feature = "mocks")]
    test: Mutex<TestState>,
}

#[cfg(feature = "mocks")]
#[derive(Default)]
struct TestState {
    /// Pings are dropped until then (a pretend freeze).
    frozen_until: Option<Instant>,
    nudges: u32,
    reloads: u32,
}

impl Default for Paint {
    fn default() -> Self {
        Self {
            pages: Mutex::default(),
            attached: Mutex::default(),
            crash_reloads: Mutex::default(),
            reload_waits: Mutex::default(),
            nudge_round: AtomicU64::default(),
            asleep: AtomicBool::default(),
            monitor_off: AtomicBool::default(),
            locked: AtomicBool::default(),
            dragging: AtomicBool::default(),
            monitor_known: AtomicBool::default(),
            hung_restarts: Mutex::new(RateLimit::new(HUNG_GAP)),
            process_answer: Mutex::default(),
            process_logged: AtomicBool::default(),
            on_disk: AtomicBool::default(),
            disk_logged: AtomicBool::default(),
            stacked: AtomicBool::default(),
            last_restart: Mutex::default(),
            prev_restart: Mutex::default(),
            restart_streak: AtomicU32::default(),
            sound_stalled: AtomicBool::default(),
            #[cfg(feature = "mocks")]
            test: Mutex::default(),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Sets up the state, the notices and the watchdog. Before any window exists.
pub fn init(app: &AppHandle) {
    app.manage(Paint::default());
    let notices = app.clone();
    crate::sys::paint::on_notice(move |n| on_notice(&notices, n));
    let ticks = app.clone();
    tauri::async_runtime::spawn(async move { watchdog(ticks).await });
}

/// V110-F03 The main window hears about the monitor and the session.
pub fn watch(main: &WebviewWindow) {
    crate::sys::paint::watch_display(main);
    crate::sys::paint::on_screens(main, log);
    // V118-S3 A window that is gone closed with the app: nothing to bring back.
    let ended = main.app_handle().clone();
    crate::sys::paint::on_browser_end(main, move || {
        if ended.get_webview_window(super::MAIN).is_some() {
            relaunch::restart(&ended, "WebView2's browser process is gone");
        }
    });
    let app = main.app_handle().clone();
    crate::sys::paint::on_input(main, move || {
        let Some(state) = app.try_state::<Paint>() else { return };
        if let Some(e) = lock(&state.pages).get_mut(super::MAIN) {
            e.page.touched(Instant::now());
        }
    });
}

/// V118-12 V118-13 A window of ours got the focus (Linux; Windows tells unlocks reliably).
pub fn focused(app: &AppHandle, label: &str) {
    if crate::sys::paint::WATCHES_PROCESS
        && let Some(state) = app.try_state::<Paint>()
    {
        got_focus(&state, label, Instant::now());
    }
}

/// V118-13 No window gets the focus behind a lock screen: a locker that never told logind of
/// the unlock (hyprlock, swaylock) left the watchdog off for the rest of the run.
fn got_focus(state: &Paint, label: &str, now: Instant) {
    if state.locked.swap(false, Ordering::Relaxed) {
        log("focus while locked: unlocked");
        touch_all(state);
    }
    if let Some(e) = lock(&state.pages).get_mut(label) {
        e.page.touched(now);
    }
}

/// V110-F01 The `ProcessFailed` handler, once per webview.
pub fn attach(webview: &Webview) {
    let app = webview.app_handle().clone();
    let Some(state) = app.try_state::<Paint>() else { return };
    let label = webview.label().to_owned();
    if !lock(&state.attached).insert(label.clone()) {
        return;
    }
    let on = app.clone();
    crate::sys::paint::on_process_failed(webview, move |kind, reason, code| failed(&on, &label, kind, reason, code));
}

fn failed(app: &AppHandle, label: &str, kind: Failure, reason: i32, code: i32) {
    log(&format!("{label}: process failed: {kind:?} (reason {reason}, exit code {code})"));
    match kind {
        // V118-11 WebKitGTK says so after 3 s without an answer, also for a page that is only busy
        // and for a sign-in or checkout page being filled in: logged only, the watchdog restarts
        // a real hang after its own waits.
        Failure::Unresponsive if crate::sys::paint::WATCHES_PROCESS => {}
        Failure::RenderExited | Failure::Unresponsive => {
            let Some(state) = app.try_state::<Paint>() else { return };
            let wait = {
                let mut reloads = lock(&state.crash_reloads);
                let limit = reloads.entry(label.to_owned()).or_insert(RateLimit::new(CRASH_GAP));
                let now = Instant::now();
                if limit.take(now) { None } else { Some(limit.left(now)) }
            };
            match wait {
                None => crash_reload(app, label),
                Some(wait) => reload_later(app, label, wait),
            }
        }
        // The sign-in windows have browser processes of their own; the main window's is the app's.
        Failure::BrowserExited if label == super::MAIN => relaunch::restart(app, "WebView2's browser process ended"),
        Failure::BrowserExited => {}
        Failure::GpuExited => nudge_soon(app, "gpu process exited"),
        Failure::Other(_) => {}
    }
}

fn crash_reload(app: &AppHandle, label: &str) {
    let Some(w) = app.get_webview_window(label) else { return };
    log(&format!("{label}: reload"));
    if let Err(e) = w.reload() {
        log(&format!("{label}: reload failed: {e}"));
    }
}

/// V118-10 A page that died again right after its reload: nothing else brings it back (a dead
/// page answers no script, so the watchdog only waits), so its next reload runs when it may.
fn reload_later(app: &AppHandle, label: &str, wait: Duration) {
    let Some(state) = app.try_state::<Paint>() else { return };
    if !lock(&state.reload_waits).insert(label.to_owned()) {
        return;
    }
    log(&format!("{label}: reload in {} ms (one ran under {} s ago)", wait.as_millis(), CRASH_GAP.as_secs()));
    let (app, label) = (app.clone(), label.to_owned());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(wait).await;
        let Some(state) = app.try_state::<Paint>() else { return };
        lock(&state.reload_waits).remove(&label);
        if let Some(l) = lock(&state.crash_reloads).get_mut(&label) {
            l.take(Instant::now());
        }
        // Back by itself meanwhile (a hang that passed, the user's own reload).
        if let Some(w) = app.get_webview_window(&label)
            && crate::sys::run_script(&w, "1").await.is_none()
        {
            crash_reload(&app, &label);
        }
    });
}

/// A page (re)loads: its pings count again after `LOAD_GRACE`.
pub fn page_started(app: &AppHandle, label: &str) {
    let Some(state) = app.try_state::<Paint>() else { return };
    if let Some(e) = lock(&state.pages).get_mut(label) {
        let at = Instant::now() + LOAD_GRACE;
        e.page = Page::fresh(at, e.page.visible);
    }
    // L145 The process watch gives a loading main page the same grace.
    if label == "main" {
        *lock(&state.process_answer) = Some(Instant::now() + LOAD_GRACE);
    }
}

/// A window closed.
pub fn forget(app: &AppHandle, label: &str) {
    let Some(state) = app.try_state::<Paint>() else { return };
    lock(&state.attached).remove(label);
    lock(&state.pages).remove(label);
    lock(&state.crash_reloads).remove(label);
}

/// V110-F02 A frame ping from a page (`visible`), or the page going hidden.
pub fn frame(app: &AppHandle, label: &str, visible: bool) {
    let Some(state) = app.try_state::<Paint>() else { return };
    #[cfg(feature = "mocks")]
    if lock(&state.test).frozen_until.is_some_and(|t| Instant::now() < t) {
        return;
    }
    let now = Instant::now();
    let mut pages = lock(&state.pages);
    match pages.get_mut(label) {
        // A hidden notice isn't a frame.
        Some(e) if !visible => e.page.visible = false,
        Some(e) => {
            restart(&mut e.page, now);
            e.page.visible = true;
            e.hang_restarts = 0;
        }
        // A late ping for a window that closed doesn't bring its entry back.
        None if app.get_webview_window(label).is_none() => {}
        None => {
            pages.insert(label.to_owned(), Entry::new(now, visible));
        }
    }
}

/// A fresh start for one page: its window moved, resized or came back.
pub fn touch(app: &AppHandle, label: &str) {
    let Some(state) = app.try_state::<Paint>() else { return };
    if let Some(e) = lock(&state.pages).get_mut(label) {
        restart(&mut e.page, Instant::now());
    }
}

fn touch_all(state: &Paint) {
    let now = Instant::now();
    for e in lock(&state.pages).values_mut() {
        restart(&mut e.page, now);
    }
}

fn restart(p: &mut Page, now: Instant) {
    if p.frame < now {
        p.frame = now;
    }
}

fn on_notice(app: &AppHandle, n: Notice) {
    let Some(state) = app.try_state::<Paint>() else { return };
    let set = |flag: &AtomicBool, on: bool| flag.store(on, Ordering::Relaxed);
    match n {
        Notice::SizeMoveStart => return set(&state.dragging, true),
        Notice::SizeMoveEnd => {
            set(&state.dragging, false);
            return touch_all(&state);
        }
        Notice::Suspend => set(&state.asleep, true),
        Notice::MonitorOff => set(&state.monitor_off, true),
        Notice::Lock => set(&state.locked, true),
        Notice::Resume => set(&state.asleep, false),
        Notice::MonitorOn => set(&state.monitor_off, false),
        Notice::Unlock => set(&state.locked, false),
        Notice::DisplayChanged | Notice::DpiChanged => {}
    }
    let first = matches!(n, Notice::MonitorOn | Notice::MonitorOff) && !state.monitor_known.swap(true, Ordering::Relaxed);
    touch_all(&state);
    if first {
        return;
    }
    match n {
        Notice::Suspend | Notice::MonitorOff | Notice::Lock => log(&format!("{n:?}: watchdog waits")),
        // The monitor-off notice comes again (dimmed, on) at times; one nudge per change is
        // enough, and `nudge_soon` folds those together.
        _ => nudge_soon(app, &format!("{n:?}")),
    }
}

/// V110-F03 Every window is nudged once things settled; a burst of changes gives one nudge.
pub fn nudge_soon(app: &AppHandle, why: &str) {
    let Some(state) = app.try_state::<Paint>() else { return };
    let round = state.nudge_round.fetch_add(1, Ordering::Relaxed) + 1;
    let app = app.clone();
    let why = why.to_owned();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SETTLE).await;
        let Some(state) = app.try_state::<Paint>() else { return };
        if state.nudge_round.load(Ordering::Relaxed) == round {
            nudge_all(&app, &why);
        }
    });
}

/// The nudge on every window.
pub fn nudge_all(app: &AppHandle, why: &str) {
    log(&format!("nudge all windows ({why})"));
    for w in app.webview_windows().values() {
        nudge(w, why);
    }
    if let Some(state) = app.try_state::<Paint>() {
        touch_all(&state);
    }
}

fn nudge(w: &WebviewWindow, why: &str) {
    let label = w.label().to_owned();
    let why = why.to_owned();
    #[cfg(feature = "mocks")]
    if let Some(state) = w.try_state::<Paint>() {
        lock(&state.test).nudges += 1;
    }
    crate::sys::paint::nudge(w.as_ref(), move |r| {
        if let Err(e) = r {
            log(&format!("{label}: nudge ({why}) failed: {e}"));
        }
    });
}

async fn watchdog(app: AppHandle) {
    let mut last = Instant::now();
    loop {
        tokio::time::sleep(TICK).await;
        let now = Instant::now();
        let Some(state) = app.try_state::<Paint>() else { continue };
        if now.saturating_duration_since(last) >= SUSPEND_GAP {
            log(&format!(
                "tick came {} s late (asleep?): clocks start over",
                now.saturating_duration_since(last).as_secs()
            ));
            touch_all(&state);
        }
        last = now;
        if crate::sys::paint::WATCHES_PROCESS {
            watch_process(&app, &state).await;
            check(&app, &state, now).await;
            // L145 The scripts to a hung page wait up to 2 s each: that time isn't sleep.
            last = Instant::now();
        } else {
            check(&app, &state, now).await;
        }
    }
}

/// L133 L148 A hang restart may run now: the rate limit, slower while the sound system stalls.
fn may_restart_now(state: &Paint, at: Instant) -> bool {
    if !may_restart(state.sound_stalled.load(Ordering::Relaxed), *lock(&state.last_restart), at) {
        return false;
    }
    lock(&state.hung_restarts).take(at)
}

/// V117-26 How long a page may not answer before its web process restarts (`hung_wait`).
fn hung_wait_now(state: &Paint, now: Instant) -> Duration {
    let wait = hung_wait(state.restart_streak.load(Ordering::Relaxed), *lock(&state.last_restart), now);
    if crate::sys::paint::WATCHES_PROCESS { wait } else { wait.max(WINDOWS_HUNG) }
}

/// V117-26 The app's memory for the hang lines: all its processes and the largest one (on
/// Linux the web process, where a tester's memory grew before each hang).
fn memory_note() -> String {
    let use_ = crate::sys::usage::read(&crate::sys::usage::own_pids());
    let mb = |b: u64| b / 1_048_576;
    let all: u64 = use_.iter().map(|(_, u)| u.private).sum();
    let top = use_.iter().map(|(_, u)| u.private).max().unwrap_or(0);
    #[cfg(not(windows))]
    let thread = crate::sys::paint::hang_note();
    #[cfg(windows)]
    let thread = "";
    let badges = crate::emotes::badge_note();
    format!("app memory {} MB, largest process {} MB{thread}{badges}", mb(all), mb(top))
}

/// A hang restart ran at `at`: the process gets its load grace, pages loading now start held.
fn restarted(state: &Paint, at: Instant) {
    let before = lock(&state.last_restart).replace(at);
    let streak = next_streak(state.restart_streak.load(Ordering::Relaxed), before, at);
    state.restart_streak.store(streak, Ordering::Relaxed);
    *lock(&state.prev_restart) = before;
    *lock(&state.process_answer) = Some(at + LOAD_GRACE);
    state.process_logged.store(false, Ordering::Relaxed);
}

/// L145 Once a tick (Linux): a script to the main page, whatever its window shows. Every window
/// runs in its web process (L80), so no answer for `HUNG` is a hang of all of them, also one
/// that began in a pop-out or while the main window was behind others on Wayland (no frames
/// there, so `check` never looked). Restarts like L133 (rate limit shared, L138 reloads the
/// other windows). Asleep or locked: the clock starts over.
async fn watch_process(app: &AppHandle, state: &Paint) {
    let Some(main) = app.get_webview_window("main") else { return };
    let relaxed = |f: &AtomicBool| f.load(Ordering::Relaxed);
    let suspended = relaxed(&state.asleep) || relaxed(&state.locked);
    let now = Instant::now();
    if suspended {
        *lock(&state.process_answer) = Some(now);
        return;
    }
    let answered = crate::sys::probe(&main).await;
    let at = Instant::now();
    let (last, before) = {
        let mut a = lock(&state.process_answer);
        let before = *a;
        if answered {
            *a = Some(at);
        } else {
            *a = later(before, crate::sys::last_probe_reply());
        }
        (*a.get_or_insert(now), before)
    };
    if answered {
        // V117-26 A hang that passed by itself (a restart would have come at `HUNG`).
        let quiet = before.map(|b| at.saturating_duration_since(b)).unwrap_or_default();
        if quiet >= HUNG {
            log(&format!("web process: answers again after {} ms, no restart ({})", quiet.as_millis(), memory_note()));
        }
        state.stacked.store(false, Ordering::Relaxed);
        state.process_logged.store(false, Ordering::Relaxed);
        state.disk_logged.store(false, Ordering::Relaxed);
        state.on_disk.store(false, Ordering::Relaxed);
        return;
    }
    // V118-72 It crashed and is only being dumped: no use in waiting `HUNG` for it. No hang either, so
    // V118-29's note stays as it is.
    if crate::sys::paint::web_process_dumping() && may_restart_now(state, at) {
        log(&format!("web process: crashed, its dump is still being written: restart the page ({})", memory_note()));
        log_stacks().await;
        if let Some(e) = lock(&state.pages).get_mut("main") {
            e.page = Page::fresh(at + LOAD_GRACE, true);
        }
        restarted(state, Instant::now());
        crate::sys::paint::restart_hung(&main);
        return;
    }
    // L163 Every tick without an answer, so the page-fault count compares tick to tick.
    let on_disk = crate::sys::paint::web_process_on_disk();
    state.on_disk.store(on_disk, Ordering::Relaxed);
    if at.saturating_duration_since(last) >= STACKS_AFTER && !state.stacked.swap(true, Ordering::Relaxed) {
        log_stacks().await;
    }
    if !process_hung(last, false, at, hung_wait_now(state, at)) {
        return;
    }
    let quiet = at.saturating_duration_since(last).as_millis();
    if disk_wait(on_disk, at.saturating_duration_since(last)) {
        if !state.disk_logged.swap(true, Ordering::Relaxed) {
            log(&format!("web process: no answer for {quiet} ms, waiting (it reads from the disk; {})", crate::sys::script_note()));
        }
        return;
    }
    if !may_restart_now(state, at) {
        if !state.process_logged.swap(true, Ordering::Relaxed) {
            let why = if relaxed(&state.sound_stalled) { "the sound system doesn't answer: a restart at most every 2 min" } else { "restarted under 30 s ago" };
            log(&format!("web process: no answer for {quiet} ms, waiting ({why})"));
        }
        return;
    }
    log(&format!("web process: no answer for {quiet} ms: restart the page ({}; {})", crate::sys::script_note(), memory_note()));
    let Some(seen) = before_the_end(at).await else { return };
    let at = Instant::now();
    if let Some(e) = lock(&state.pages).get_mut("main") {
        e.page = Page::fresh(at + LOAD_GRACE, true);
    }
    restarted(state, at);
    log("web process: ending it (restart request)");
    crate::sys::paint::restart_hung(&main);
    after_the_end(seen);
}

/// V118-70 Where the web process's threads stand, to the log once per silence.
#[cfg(target_os = "linux")]
async fn log_stacks() {
    let look = tauri::async_runtime::spawn_blocking(|| {
        let web = crate::sys::usage::own_pids().into_iter().filter(|p| std::fs::read_to_string(format!("/proc/{p}/comm")).is_ok_and(|c| c.starts_with("WebKitWeb")));
        web.flat_map(crate::sys::paint::stacks).collect::<Vec<_>>()
    });
    match tokio::time::timeout(Duration::from_secs(3), look).await {
        Ok(Ok(lines)) => lines.iter().for_each(|l| log(&format!("stack: {l}"))),
        _ => log("stack: the web process couldn't be read"),
    }
}

#[cfg(not(target_os = "linux"))]
async fn log_stacks() {}

/// V118-26 A page hangs (Linux): its last steps and what our processes do go to the log before its web
/// process is ended. Takes a good second. `None`: it answered meanwhile, so it goes on.
async fn before_the_end(since: Instant) -> Option<BTreeSet<u32>> {
    if !crate::sys::paint::WATCHES_PROCESS {
        return Some(BTreeSet::new());
    }
    log(&format!("hang: last steps (ms ago): {}", steps::last()));
    let seen = evidence("before the end", BTreeSet::new()).await;
    if crate::sys::last_probe_reply().is_some_and(|r| r > since) {
        log("web process: answers again, no restart");
        return None;
    }
    Some(seen)
}

/// V118-26 The same look 2 s and 10 s after the end: a process that is still there was stuck outside
/// its own code (a driver), and a new page that is stuck as well waits for the same thing.
fn after_the_end(seen: BTreeSet<u32>) {
    if !crate::sys::paint::WATCHES_PROCESS {
        return;
    }
    // V118-29 The next start may go without WebKit's DMABUF renderer (NVIDIA's own driver).
    if let Some(line) = crate::sys::render::note_hang() {
        log(line);
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        evidence("2 s after the end", seen.clone()).await;
        tokio::time::sleep(Duration::from_secs(7)).await;
        evidence("10 s after the end", seen).await;
    });
}

/// One line per process of ours to the log; which there are. `also`: ended ones to look for too.
#[cfg(target_os = "linux")]
async fn evidence(when: &str, also: BTreeSet<u32>) -> BTreeSet<u32> {
    // A look at a process in a bad state may block; the restart doesn't wait for it.
    let look = tauri::async_runtime::spawn_blocking(move || crate::sys::paint::evidence(&also));
    let Ok(Ok((lines, pids))) = tokio::time::timeout(Duration::from_secs(4), look).await else {
        log(&format!("hang, {when}: the processes couldn't be read"));
        return BTreeSet::new();
    };
    for l in lines {
        log(&format!("hang, {when}: {l}"));
    }
    pids
}

#[cfg(not(target_os = "linux"))]
async fn evidence(_when: &str, also: BTreeSet<u32>) -> BTreeSet<u32> {
    also
}

/// L146 Whether a page loading now starts its players held (a hang restart ran just before).
pub fn held_after_hang(app: &AppHandle) -> bool {
    crate::sys::paint::WATCHES_PROCESS && app.try_state::<Paint>().is_some_and(|s| {
        let (last, prev) = (*lock(&s.last_restart), *lock(&s.prev_restart));
        held_after(last, prev, s.sound_stalled.load(Ordering::Relaxed), Instant::now())
    })
}

/// L148 The sound system answers again (`false`) or stopped answering (`true`).
pub fn sound_stalled(app: &AppHandle, stalled: bool) {
    let Some(state) = app.try_state::<Paint>() else { return };
    state.sound_stalled.store(stalled, Ordering::Relaxed);
}

fn gate(app: &AppHandle, state: &Paint, label: &str) -> Option<Gate> {
    let w = app.get_webview_window(label)?;
    let window = w.as_ref().window();
    let relaxed = |f: &AtomicBool| f.load(Ordering::Relaxed);
    Some(Gate {
        minimized: !crate::sys::paint::painting(&window),
        suspended: relaxed(&state.asleep) || relaxed(&state.monitor_off) || relaxed(&state.locked),
        dragging: relaxed(&state.dragging),
        foreground: crate::sys::paint::foreground(&window),
        wayland: crate::sys::paint::on_wayland(),
    })
}

/// One watchdog round: fresh gates, a script to each stalled page, then the steps.
async fn check(app: &AppHandle, state: &Paint, now: Instant) {
    if relaunch::going() {
        return;
    }
    let labels: Vec<String> = lock(&state.pages).keys().cloned().collect();
    for label in labels {
        let Some(g) = gate(app, state, &label) else {
            // The window is gone: drop what a late ping may have left.
            lock(&state.pages).remove(&label);
            continue;
        };
        let stalled = {
            let mut pages = lock(&state.pages);
            let Some(e) = pages.get_mut(&label) else { continue };
            // Shown again or brought to the front: a fresh start, not a stall.
            if (e.gate.minimized && !g.minimized) || (!e.gate.foreground && g.foreground && !e.page.visible) {
                restart(&mut e.page, now);
                // V118-12 On Wayland this is the window getting the focus.
                e.page.touched(now);
            }
            e.gate = g;
            stalled(&e.page, &g, now)
        };
        if !stalled {
            continue;
        }
        let Some(w) = app.get_webview_window(&label) else { continue };
        let answered = crate::sys::probe(&w).await;
        let at = Instant::now();
        // V118-25 It answers, only late: busy, not hung.
        let slow = answers_late(crate::sys::last_probe_reply(), at);
        let mut restart_hung = false;
        let mut restart_app_now = false;
        let step = {
            let mut pages = lock(&state.pages);
            let Some(e) = pages.get_mut(&label) else { continue };
            if answered {
                e.page.answer = Some(at);
            }
            let quiet = at.saturating_duration_since(e.page.frame).as_millis();
            match decide(&e.page, &e.gate, at) {
                Step::None => {
                    if !answered && e.unanswered != Some(e.page.frame) {
                        // Once per stall: a page that doesn't answer is F01's (UNRESPONSIVE).
                        e.unanswered = Some(e.page.frame);
                        log(&format!("{label}: no frame for {quiet} ms and no answer: waiting for {}", crate::sys::paint::ENGINE));
                    }
                    // L133 WebKitGTK may never report the hang: after `HUNG`, end its web process and load the page again.
                    let on_disk = disk_wait(state.on_disk.load(Ordering::Relaxed), at.saturating_duration_since(e.page.frame));
                    let restarts = !answered && !slow && crate::sys::paint::RESTARTS_HUNG;
                    if restarts && !crate::sys::paint::WATCHES_PROCESS && restart_app(e.hang_restarts, &e.page, &e.gate, at) {
                        restart_app_now = true;
                    } else if restarts && hung(&e.page, &e.gate, at, hung_wait_now(state, at)) && !on_disk && may_restart_now(state, at) {
                        log(&format!("{label}: no answer for {quiet} ms: restart the page ({})", crate::sys::script_note()));
                        e.page = Page::fresh(at + LOAD_GRACE, true);
                        e.hang_restarts += 1;
                        restart_hung = true;
                    }
                    Step::None
                }
                Step::Nudge if !e.page.visible && !e.hidden_nudges.take(at) => Step::None,
                Step::Nudge => {
                    e.page.nudged = Some(at);
                    e.page.nudged_visible = e.page.visible;
                    let seen = if e.page.visible { "visible" } else { "hidden in the front window" };
                    log(&format!("{label}: no frame for {quiet} ms, page answers ({seen}): nudge"));
                    Step::Nudge
                }
                Step::Reload if e.reloads.take(at) => {
                    log(&format!("{label}: still no frame after {quiet} ms: reload"));
                    e.page = Page::fresh(at + LOAD_GRACE, true);
                    Step::Reload
                }
                Step::Reload => {
                    // Looked at again after `RETRY`, but nudged once per reload gap.
                    e.page.nudged = Some(at);
                    let step = skipped_reload(&mut e.skipped_nudges, at);
                    if step == Step::Nudge {
                        log(&format!(
                            "{label}: still no frame, reload skipped (one ran under {} s ago): nudge again",
                            RELOAD_GAP.as_secs()
                        ));
                    }
                    step
                }
            }
        };
        // V118-22 Asked once more right before the end: the pings and the answers come over the UI
        // thread, so a page looks hung while only that one was blocked. Linux: `watch_process`.
        if (restart_app_now || restart_hung) && !crate::sys::paint::WATCHES_PROCESS && crate::sys::run_script(&w, "1").await.is_some() {
            log(&format!("{label}: answers again, no restart"));
            if restart_hung && let Some(e) = lock(&state.pages).get_mut(&label) {
                e.hang_restarts = e.hang_restarts.saturating_sub(1);
            }
            continue;
        }
        if restart_app_now {
            log(&format!("{label}: still no answer after its restart: ending WebView2"));
            crate::sys::paint::end_browser(&w).await;
            relaunch::restart(app, "WebView2 doesn't answer");
            continue;
        }
        if restart_hung {
            let Some(seen) = before_the_end(at).await else { continue };
            restarted(state, Instant::now());
            log(&format!("{label}: ending its web process (restart request)"));
            crate::sys::paint::restart_hung(&w);
            after_the_end(seen);
        }
        match step {
            Step::None => {}
            Step::Nudge => nudge(&w, "no frames"),
            Step::Reload => {
                #[cfg(feature = "mocks")]
                {
                    lock(&state.test).reloads += 1;
                }
                if let Err(e) = w.reload() {
                    log(&format!("{label}: reload failed: {e}"));
                }
            }
        }
    }
}

/// Mocks only: `nudge` all windows now, `freeze` drops the main page's pings for 15 s (the
/// watchdog should nudge, then reload), `state` reads the counts.
#[cfg(feature = "mocks")]
pub fn dev(app: &AppHandle, action: &str) -> serde_json::Value {
    let Some(state) = app.try_state::<Paint>() else { return serde_json::Value::Null };
    match action {
        "nudge" => nudge_all(app, "dev"),
        "freeze" => lock(&state.test).frozen_until = Some(Instant::now() + Duration::from_secs(15)),
        _ => {}
    }
    let now = Instant::now();
    let pages: serde_json::Map<String, serde_json::Value> = lock(&state.pages)
        .iter()
        .map(|(l, e)| {
            let quiet = now.saturating_duration_since(e.page.frame).as_millis() as u64;
            (l.clone(), serde_json::json!({ "quietMs": quiet, "visible": e.page.visible, "gate": format!("{:?}", e.gate) }))
        })
        .collect();
    let t = lock(&state.test);
    serde_json::json!({ "nudges": t.nudges, "reloads": t.reloads, "pages": pages })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v118_13_focus_ends_a_lock_nobody_ended() {
        let state = Paint::default();
        let t0 = Instant::now();
        frame_entry(&state, t0);
        state.locked.store(true, Ordering::Relaxed);
        got_focus(&state, super::super::MAIN, t0 + Duration::from_secs(1));
        assert!(!state.locked.load(Ordering::Relaxed));
        assert!(lock(&state.pages)[super::super::MAIN].page.input.is_some());
    }

    fn frame_entry(state: &Paint, at: Instant) {
        lock(&state.pages).insert(super::super::MAIN.to_owned(), Entry::new(at, true));
    }
}
