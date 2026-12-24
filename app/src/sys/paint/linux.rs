//! The Linux side of `paint` (L1, L16); the API and docs are in `mod.rs`.
//! Never compiled on Windows. WebKitGTK has no frame clock to nudge, so the watchdog
//! here is the web process signals plus logind's sleep, lock and shutdown notices.

use std::collections::HashMap;
use std::sync::Once;

use gtk::gdk::EventType;
use gtk::glib::{self, prelude::ObjectExt};
use gtk::prelude::{MonitorExt, WidgetExt};
use webkit2gtk::{WebProcessTerminationReason, WebViewExt};
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{MatchRule, Message};

use super::{Failure, Logind, failure_for_reason, logind_event, notify, session_path};
use crate::sys::notify::{from_owner, name_owner};

const LOGIND: &str = "org.freedesktop.login1";

/// L16 Calls `f` for each WebKit `web-process-terminated` of this webview (reason 0 crashed,
/// 1 memory limit, 2 ended by us; exit code -1, WebKit gives none), and when the web process
/// stops answering (`is-web-process-responsive` turns false: `Unresponsive`). `f` runs on the
/// GTK thread.
pub fn on_process_failed(webview: &tauri::Webview, f: impl Fn(Failure, i32, i32) + Send + 'static) {
    let _ = webview.with_webview(move |w| {
        // On the GTK thread from here: one thread, so Rc is enough.
        let f = std::rc::Rc::new(f);
        let view = w.inner();
        let on_end = f.clone();
        view.connect_web_process_terminated(move |v, reason| {
            let code = match reason {
                WebProcessTerminationReason::Crashed => 0,
                WebProcessTerminationReason::ExceededMemoryLimit => 1,
                WebProcessTerminationReason::TerminatedByApi => 2,
                _ => -1,
            };
            let (since, own) = RESTARTED.with(|r| match &*r.borrow() {
                Some((at, view)) => (Some(at.elapsed()), view.upgrade().as_ref() == Some(v)),
                None => (None, false),
            });
            let failure = failure_for_reason(code, since, own);
            if code == 2 {
                // L138 Ended by `restart_hung`, from inside a webview call: reload after it.
                let on_end = on_end.clone();
                glib::idle_add_local_once(move || on_end(failure, code, -1));
            } else {
                on_end(failure, code, -1);
            }
        });
        view.connect_is_web_process_responsive_notify(move |v| {
            if !v.is_web_process_responsive() {
                f(Failure::Unresponsive, -1, -1);
            }
        });
    });
}

/// The web engine, for the log.
pub const ENGINE: &str = "WebKit";
/// V118-22 Not used on Linux: only WebView2's end restarts the app.
pub fn shutting_down() -> bool {
    false
}

/// V118-10 Not used on Linux: `watch_process` restarts the web process there.
pub async fn end_browser(_window: &tauri::WebviewWindow) {}

/// V118-S3 Not used on Linux: `watch_process` sees a web process that went away.
pub fn on_browser_end(_window: &tauri::WebviewWindow, _f: impl FnOnce() + Send + 'static) {}

/// V118-S1 Not used on Linux: WebKit has no browser process that outlives the app.
pub fn clear_left_on(_folder: &std::path::Path, _wait: std::time::Duration) -> usize {
    0
}

/// L133 WebKitGTK doesn't always flag a hung web process, so the watchdog restarts it.
pub const RESTARTS_HUNG: bool = true;
/// L145 L146 Every window shares the web process: it is asked once a tick, shown or not.
pub const WATCHES_PROCESS: bool = true;

thread_local! {
    /// L138 The view `restart_hung` last restarted, and when (GTK thread).
    static RESTARTED: std::cell::RefCell<Option<(std::time::Instant, glib::WeakRef<webkit2gtk::WebView>)>> =
        const { std::cell::RefCell::new(None) };
}

/// L133 Ends the page's hung web process and loads the page again in a new one. WebKit then
/// reports `web-process-terminated` with "ended through the API", which is only logged. L138
/// The other app windows in that process (L80) get the same report and reload
/// (`failure_for_reason`).
pub fn restart_hung(window: &tauri::WebviewWindow) {
    let _ = window.with_webview(|w| {
        let view = w.inner();
        RESTARTED.with(|r| *r.borrow_mut() = Some((std::time::Instant::now(), view.downgrade())));
        view.terminate_web_process();
        view.reload();
    });
}

static SAMPLE: std::sync::Mutex<super::hang::Sample> = std::sync::Mutex::new(super::hang::Sample::new());

pub fn hang_note() -> String {
    SAMPLE.lock().unwrap_or_else(|e| e.into_inner()).note(std::time::Instant::now())
}

/// L163 Whether a web process of this app (WebKit's web or network process, our children)
/// waits on the disk: a thread in state D now, major page faults since the last call, or
/// V118-17 GStreamer's plugin scan running for it. Call
/// it once a tick while the page doesn't answer, so the fault count compares tick to tick.
pub fn web_process_on_disk() -> bool {
    static LAST: std::sync::Mutex<Option<HashMap<u32, u64>>> = std::sync::Mutex::new(None);
    let me = std::process::id();
    let mut faults = HashMap::new();
    let mut waiting = false;
    let mut scans = Vec::new();
    let Ok(dir) = std::fs::read_dir("/proc") else { return false };
    for entry in dir.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
        let Ok(line) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        let Some(s) = proc_stat(&line) else { continue };
        if s.comm == SCANNER {
            scans.push(s.ppid);
        }
        if s.ppid != me || !s.comm.starts_with("WebKit") {
            continue;
        }
        if s.comm.starts_with("WebKitWeb") {
            let sched = std::fs::read_to_string(format!("/proc/{pid}/schedstat")).unwrap_or_default();
            SAMPLE.lock().unwrap_or_else(|e| e.into_inner()).observe(pid, std::time::Instant::now(), s.state, &sched);
        }
        faults.insert(pid, s.majflt);
        waiting |= std::fs::read_dir(format!("/proc/{pid}/task")).is_ok_and(|tasks| {
            tasks.flatten().any(|t| {
                std::fs::read_to_string(t.path().join("stat")).is_ok_and(|l| proc_stat(&l).is_some_and(|s| s.state == 'D'))
            })
        });
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let faulted = last
        .as_ref()
        .is_some_and(|prev| faults.iter().any(|(pid, n)| prev.get(pid).is_some_and(|old| n > old)));
    // V118-17 The page waits for its plugin scanner: busy, not hung.
    let scanning = scans.iter().any(|parent| faults.contains_key(parent));
    *last = Some(faults);
    waiting || faulted || scanning
}

/// V118-17 GStreamer's `gst-plugin-scanner` as `/proc/<pid>/stat` names it (15 characters).
const SCANNER: &str = "gst-plugin-scan";

/// L163 The fields of `/proc/<pid>/stat` the disk check reads.
#[derive(Debug, PartialEq, Eq)]
struct ProcStat<'a> {
    comm: &'a str,
    state: char,
    ppid: u32,
    majflt: u64,
}

/// `pid (comm) state ppid pgrp session tty tpgid flags minflt cminflt majflt ...`; the name may
/// hold spaces and brackets, so it ends at the last `)`.
fn proc_stat(line: &str) -> Option<ProcStat<'_>> {
    let open = line.find('(')?;
    let close = line.rfind(')')?;
    let comm = line.get(open + 1..close)?;
    let mut rest = line.get(close + 1..)?.split_whitespace();
    let state = rest.next()?.chars().next()?;
    let ppid = rest.next()?.parse().ok()?;
    let majflt = rest.nth(7)?.parse().ok()?;
    Some(ProcStat { comm, state, ppid, majflt })
}

/// L16 No nudge: WebKitGTK draws through GTK, which takes a new surface on its own after a
/// monitor or session change, so there is nothing to push.
pub fn nudge(_webview: &tauri::Webview, done: impl FnOnce(Result<(), String>) + Send + 'static) {
    done(Ok(()));
}

/// V118-12 Whether the session is Wayland, for the watchdog's gate.
pub fn on_wayland() -> bool {
    crate::sys::workarea::on_wayland()
}

/// V118-12 Calls `f` (on the GTK thread) for each mouse, wheel, key or touch event of the page.
/// It only listens: the event goes on to WebKit.
pub fn on_input(window: &tauri::WebviewWindow, f: impl Fn() + Send + 'static) {
    let _ = window.with_webview(move |w| {
        w.inner().connect_event(move |_, ev| {
            if matches!(
                ev.event_type(),
                EventType::MotionNotify | EventType::ButtonPress | EventType::Scroll | EventType::KeyPress | EventType::TouchBegin
            ) {
                f();
            }
            glib::Propagation::Proceed
        });
    });
}

/// V118-27 Tells `f` when a screen comes or goes, with the ones there are then. Monitors on
/// DisplayPort often leave when they are switched off; a screen that only sleeps isn't told.
pub fn on_screens(window: &tauri::WebviewWindow, f: fn(&str)) {
    let _ = window.with_webview(move |w| {
        let display = w.inner().display();
        let now = |d: &gtk::gdk::Display, gone: Option<&gtk::gdk::Monitor>| -> Vec<super::ScreenAt> {
            let all = (0..d.n_monitors()).filter_map(|i| d.monitor(i)).filter(|m| Some(m) != gone);
            all.map(|m| (m.geometry(), m.scale_factor(), m.refresh_rate())).map(|(g, scale, rate)| (g.width(), g.height(), g.x(), g.y(), scale, rate)).collect()
        };
        display.connect_monitor_added(move |d, m| {
            // Its size comes with the next messages: said once they are in.
            let (d, m) = (d.clone(), m.clone());
            glib::timeout_add_local_once(std::time::Duration::from_millis(50), move || {
                let g = m.geometry();
                f(&super::screens_line(true, (g.width(), g.height()), &now(&d, None)));
            });
        });
        display.connect_monitor_removed(move |d, m| {
            let g = m.geometry();
            f(&super::screens_line(false, (g.width(), g.height()), &now(d, Some(m))));
        });
    });
}

/// Shown, not minimized: tao's own state.
pub fn shown(window: &tauri::Window) -> bool {
    window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
}

/// Whether the window should be sending frames now. L74 Wayland never says a window was
/// minimized, and the compositor stops a covered or minimized window's frames (the page still
/// reads "visible"), so there only the window in front counts: the frame watch reloaded the
/// page 6 s after every minimize.
pub fn painting(window: &tauri::Window) -> bool {
    shown(window) && (!crate::sys::workarea::on_wayland() || foreground(window))
}

/// The window the user works in now.
pub fn foreground(window: &tauri::Window) -> bool {
    window.is_focused().unwrap_or(false)
}

/// L16 Starts the one logind thread (once): sleep and resume, lock and unlock of this
/// session, and the session ending (`frame`). There is no monitor-off notice on Linux (no
/// portable signal), so `MonitorOn` and `MonitorOff` never come.
pub fn watch_display(_window: &tauri::WebviewWindow) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let spawned = std::thread::Builder::new().name("logind".into()).spawn(|| {
            if let Err(e) = run() {
                eprintln!("paint: logind notices: {e}");
            }
        });
        if let Err(e) = spawned {
            eprintln!("paint: logind thread: {e}");
        }
    });
}

/// This process's session on the bus: logind's answer for our pid, else the path built from
/// `XDG_SESSION_ID`, else L70 logind's "auto" session. GNOME starts apps in their own
/// `app-gnome-*.scope` under the user's systemd, outside any session and without
/// `XDG_SESSION_ID`; "auto" then is the user's display session, the one that locks.
fn our_session(conn: &Connection) -> Option<String> {
    session_call(conn, "GetSessionByPID", &std::process::id())
        .or_else(|| std::env::var("XDG_SESSION_ID").ok().filter(|id| !id.is_empty()).map(|id| session_path(&id)))
        .or_else(|| session_call(conn, "GetSession", &"auto"))
}

/// One logind Manager call that answers with a session path.
fn session_call<B>(conn: &Connection, method: &str, body: &B) -> Option<String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    conn.call_method(Some(LOGIND), "/org/freedesktop/login1", Some("org.freedesktop.login1.Manager"), method, body)
        .ok()
        .and_then(|m| m.body().deserialize::<OwnedObjectPath>().ok())
        .map(|p| p.as_str().to_owned())
}

fn run() -> zbus::Result<()> {
    let conn = Connection::system()?;
    let session = our_session(&conn);
    if session.is_none() {
        eprintln!("paint: no logind session; lock and unlock go unheard");
    }
    // Every logind signal; `handle` picks. PropertiesChanged of the session carries LockedHint.
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .path_namespace("/org/freedesktop/login1")?
        .build();
    // L8 Only logind itself counts: other clients on the system bus can send the same names.
    let mut owner = name_owner(&conn, LOGIND);
    for msg in MessageIterator::for_match_rule(rule, &conn, None)? {
        let Ok(msg) = msg else { continue };
        let sender = msg.header().sender().map(|s| s.as_str().to_owned());
        if !from_owner(sender.as_deref(), owner.as_deref()) {
            owner = name_owner(&conn, LOGIND);
            if !from_owner(sender.as_deref(), owner.as_deref()) {
                continue;
            }
        }
        match handle(&msg, session.as_deref()) {
            Some(Logind::Notice(n)) => notify(n),
            Some(Logind::SessionEnd(ending)) => crate::sys::frame::session_ending(ending),
            None => {}
        }
    }
    Ok(())
}

/// The signal's interface, member and path with its boolean, to the pure mapping.
fn handle(msg: &Message, session: Option<&str>) -> Option<Logind> {
    let header = msg.header();
    let iface = header.interface()?.as_str();
    let member = header.member()?.as_str();
    let path = header.path()?.as_str();
    if iface == "org.freedesktop.DBus.Properties" && member == "PropertiesChanged" {
        let (changed_iface, changed, _): (String, HashMap<String, OwnedValue>, Vec<String>) =
            msg.body().deserialize().ok()?;
        let Some(Value::Bool(b)) = changed.get("LockedHint").map(|v| &**v) else {
            return None;
        };
        return logind_event(&changed_iface, "LockedHint", path, session, Some(*b));
    }
    let flag = msg.body().deserialize::<bool>().ok();
    logind_event(iface, member, path, session, flag)
}

#[cfg(test)]
mod disk_tests {
    use super::*;

    #[test]
    fn l163_proc_stat_reads_name_state_parent_and_major_faults() {
        let line = "4242 (WebKitWebProces) D 4100 4100 4100 0 -1 4194560 52031 0 377 0 812 230 0 0 20 0 31 0";
        assert_eq!(
            proc_stat(line),
            Some(ProcStat { comm: "WebKitWebProces", state: 'D', ppid: 4100, majflt: 377 })
        );
        let odd = "7 (a) b (c)) S 1 7 7 0 -1 0 1 2 3 4";
        assert_eq!(proc_stat(odd).map(|s| (s.comm, s.state, s.ppid, s.majflt)), Some(("a) b (c)", 'S', 1, 3)));
        assert_eq!(proc_stat("garbage"), None);
    }
}
