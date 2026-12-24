//! V110-F01..F03 The Windows side of keeping windows painting (`windows::paint` decides).
//! WebView2's `ProcessFailed` per webview, the nudge that makes a webview take its surface
//! again, and the display, power and session notices the main window's subclass passes on.

/// What a webview's `ProcessFailed` said (V110-F01).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))] // GpuExited and BrowserExited are built by WebView2 only; WebKit has no such notice (L16).
pub enum Failure {
    /// The page's renderer crashed or was ended.
    RenderExited,
    /// The page's renderer stopped answering.
    Unresponsive,
    /// The GPU process went away (WebView2 starts a new one).
    GpuExited,
    /// WebView2's browser process ended: every window's page is gone for good (V118-10).
    BrowserExited,
    /// Anything else (utility, frame renderer…): logged only.
    Other(i32),
}

/// A display, power or session change the main window heard about (V110-F03), or the
/// start and end of a window drag (V110-F02).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))] // Display and drag notices come from Windows' subclass only (L16).
pub enum Notice {
    DisplayChanged,
    DpiChanged,
    Suspend,
    Resume,
    MonitorOff,
    MonitorOn,
    Lock,
    Unlock,
    SizeMoveStart,
    SizeMoveEnd,
}

/// What logind said, mapped (L16): a notice for the watchdog, or the session ending.
#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Logind {
    Notice(Notice),
    /// `PrepareForShutdown`: the session ends (true) or the end is called off (false).
    SessionEnd(bool),
}

#[cfg(any(target_os = "linux", test))]
const LOGIN_MANAGER: &str = "org.freedesktop.login1.Manager";
#[cfg(any(target_os = "linux", test))]
const LOGIN_SESSION: &str = "org.freedesktop.login1.Session";

/// L16 Maps one logind signal. `flag` is the signal's boolean (`PrepareForSleep`,
/// `PrepareForShutdown`) or the new `LockedHint` (with `member` "LockedHint", read from
/// `PropertiesChanged`). Session signals count only from `session`, this process's own
/// session path; with no known session they are ignored.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn logind_event(
    interface: &str,
    member: &str,
    path: &str,
    session: Option<&str>,
    flag: Option<bool>,
) -> Option<Logind> {
    match (interface, member, flag) {
        (LOGIN_MANAGER, "PrepareForSleep", Some(b)) => {
            Some(Logind::Notice(if b { Notice::Suspend } else { Notice::Resume }))
        }
        (LOGIN_MANAGER, "PrepareForShutdown", Some(b)) => Some(Logind::SessionEnd(b)),
        (LOGIN_SESSION, _, _) if session != Some(path) => None,
        (LOGIN_SESSION, "Lock", _) => Some(Logind::Notice(Notice::Lock)),
        (LOGIN_SESSION, "Unlock", _) => Some(Logind::Notice(Notice::Unlock)),
        (LOGIN_SESSION, "LockedHint", Some(b)) => Some(Logind::Notice(if b { Notice::Lock } else { Notice::Unlock })),
        _ => None,
    }
}

/// L16 logind's object path for a session id (`XDG_SESSION_ID`): sd-bus label escaping, which
/// writes every character that isn't a letter or digit, and a leading digit, as `_` and two
/// hex digits ("2" is `_32`, "c1" stays).
#[cfg(any(target_os = "linux", test))]
pub(crate) fn session_path(id: &str) -> String {
    let mut out = String::from("/org/freedesktop/login1/session/");
    if id.is_empty() {
        out.push('_');
    }
    for (i, b) in id.bytes().enumerate() {
        if b.is_ascii_alphanumeric() && !(i == 0 && b.is_ascii_digit()) {
            out.push(b as char);
        } else {
            out.push_str(&format!("_{b:02x}"));
        }
    }
    out
}

/// L16 A WebKit `web-process-terminated` reason (0 crashed, 1 memory limit, 2 ended through
/// the API) as a `Failure`: the first two are a renderer that is gone, so the page reloads;
/// one we ended ourselves is logged only. L138 All app windows share one web process (L80), so
/// when `restart_hung` ends it for one page (`since_restart` ago, under `SIBLINGS`) the others
/// get "ended through the API" too and are left blank: they reload as after a crash. The
/// restarted page itself (`own`) reloads in `restart_hung`, once.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn failure_for_reason(reason: i32, since_restart: Option<std::time::Duration>, own: bool) -> Failure {
    match reason {
        0 | 1 => Failure::RenderExited,
        2 if !own && since_restart.is_some_and(|d| d < SIBLINGS) => Failure::RenderExited,
        other => Failure::Other(other),
    }
}

/// L138 How long after `restart_hung` an "ended through the API" counts as its doing.
#[cfg(any(target_os = "linux", test))]
const SIBLINGS: std::time::Duration = std::time::Duration::from_secs(5);

type Sink = Box<dyn Fn(Notice) + Send + Sync>;

static NOTICES: std::sync::OnceLock<Sink> = std::sync::OnceLock::new();

/// Where the notices go. Set once.
pub fn on_notice(f: impl Fn(Notice) + Send + Sync + 'static) {
    let _ = NOTICES.set(Box::new(f));
}

// The window subclass (Windows) and the logind thread (Linux) send the notices.
fn notify(n: Notice) {
    if let Some(f) = NOTICES.get() {
        f(n);
    }
}

#[cfg(any(not(windows), test))]
mod hang;

/// V118-27 A screen: width, height, x, y, scale and refresh rate in mHz.
#[cfg(any(target_os = "linux", test))]
type ScreenAt = (i32, i32, i32, i32, i32, i32);

/// V118-27 The log line when a screen comes or goes: sizes and places, no names.
#[cfg(any(target_os = "linux", test))]
fn screens_line(added: bool, size: (i32, i32), now: &[ScreenAt]) -> String {
    let all: Vec<String> = now.iter().map(|(w, h, x, y, scale, rate)| format!("{w}x{h} at {x},{y} x{scale} {} Hz", (rate + 500) / 1000)).collect();
    let all = if all.is_empty() { "none".into() } else { all.join("; ") };
    format!("screens: {}x{} {}, now {}: {all}", size.0, size.1, if added { "added" } else { "removed" }, now.len())
}
#[cfg(any(target_os = "linux", test))]
mod evidence;
#[cfg(target_os = "linux")]
pub use evidence::collect as evidence;
/// V118-72 Whether a web process of ours crashed and the kernel is still writing its dump: none of its
/// threads runs any more, but the process ends only after it (over 12 s for 350 MB on a busy PC), and
/// until then the page looks hung. It is past help, so nothing is lost by ending it.
#[cfg(target_os = "linux")]
pub fn web_process_dumping() -> bool {
    crate::sys::usage::own_pids().into_iter().any(|p| std::fs::read_to_string(format!("/proc/{p}/status")).is_ok_and(|s| dumping(&s)))
}
#[cfg(not(target_os = "linux"))]
pub fn web_process_dumping() -> bool {
    false
}

/// `/proc/<pid>/status` of a web process that is being dumped (`CoreDumping`, since Linux 4.15).
#[cfg(any(target_os = "linux", test))]
fn dumping(status: &str) -> bool {
    let is = |key: &str, yes: fn(&str) -> bool| status.lines().find_map(|l| l.strip_prefix(key)).is_some_and(|v| yes(v.trim()));
    is("Name:", |v| v.starts_with("WebKitWeb")) && is("CoreDumping:", |v| v == "1")
}
#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]
mod stacks;
#[cfg(target_os = "linux")]
pub use stacks::of as stacks;
#[cfg(not(windows))]
pub use imp::hang_note;

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{ENGINE, RESTARTS_HUNG, WATCHES_PROCESS, clear_left_on, end_browser, foreground, nudge, on_input, on_process_failed, on_screens, on_wayland, painting, restart_hung, shown, shutting_down, watch_display, web_process_on_disk};
#[cfg(windows)]
pub use imp::on_message;

#[cfg(test)]
mod tests {
    use super::*;

    const S: &str = "/org/freedesktop/login1/session/_32";

    #[test]
    fn sleep_and_shutdown_map_to_notices() {
        let m = |member, b| logind_event(LOGIN_MANAGER, member, "/org/freedesktop/login1", None, Some(b));
        assert_eq!(m("PrepareForSleep", true), Some(Logind::Notice(Notice::Suspend)));
        assert_eq!(m("PrepareForSleep", false), Some(Logind::Notice(Notice::Resume)));
        assert_eq!(m("PrepareForShutdown", true), Some(Logind::SessionEnd(true)));
        assert_eq!(m("PrepareForShutdown", false), Some(Logind::SessionEnd(false)));
        assert_eq!(logind_event(LOGIN_MANAGER, "PrepareForSleep", "/", None, None), None);
        assert_eq!(logind_event(LOGIN_MANAGER, "SessionNew", "/", None, Some(true)), None);
    }

    #[test]
    fn lock_signals_count_only_from_our_session() {
        let ev = |member, path, session, flag| logind_event(LOGIN_SESSION, member, path, session, flag);
        assert_eq!(ev("Lock", S, Some(S), None), Some(Logind::Notice(Notice::Lock)));
        assert_eq!(ev("Unlock", S, Some(S), None), Some(Logind::Notice(Notice::Unlock)));
        assert_eq!(ev("LockedHint", S, Some(S), Some(true)), Some(Logind::Notice(Notice::Lock)));
        assert_eq!(ev("LockedHint", S, Some(S), Some(false)), Some(Logind::Notice(Notice::Unlock)));
        assert_eq!(ev("LockedHint", S, Some(S), None), None);
        assert_eq!(ev("Unlock", "/org/freedesktop/login1/session/_33", Some(S), None), None);
        assert_eq!(ev("Unlock", S, None, None), None);
    }

    #[test]
    fn session_ids_become_object_paths() {
        assert_eq!(session_path("2"), S);
        assert_eq!(session_path("c1"), "/org/freedesktop/login1/session/c1");
        assert_eq!(session_path("12"), "/org/freedesktop/login1/session/_312");
        assert_eq!(session_path("a-b"), "/org/freedesktop/login1/session/a_2db");
        assert_eq!(session_path(""), "/org/freedesktop/login1/session/_");
    }

    #[test]
    fn web_process_reasons_map_to_failures() {
        assert_eq!(failure_for_reason(0, None, false), Failure::RenderExited);
        assert_eq!(failure_for_reason(1, None, false), Failure::RenderExited);
        assert_eq!(failure_for_reason(2, None, false), Failure::Other(2));
        assert_eq!(failure_for_reason(-1, None, false), Failure::Other(-1));
    }

    #[test]
    fn l138_windows_sharing_a_restarted_process_reload_once() {
        use std::time::Duration;
        let just = Some(Duration::from_millis(5));
        // The other windows reload; the restarted one doesn't (restart_hung reloads it).
        assert_eq!(failure_for_reason(2, just, false), Failure::RenderExited);
        assert_eq!(failure_for_reason(2, just, true), Failure::Other(2));
        // Long after a restart, or with none, "ended through the API" stays logged only.
        assert_eq!(failure_for_reason(2, Some(SIBLINGS), false), Failure::Other(2));
        assert_eq!(failure_for_reason(2, Some(Duration::from_secs(60)), false), Failure::Other(2));
        // A crash is a crash, restarted or not.
        assert_eq!(failure_for_reason(0, just, true), Failure::RenderExited);
    }

    #[test]
    fn v118_72_a_web_process_being_dumped_is_told_from_a_hung_one() {
        let status = |name: &str, d: &str| format!("Name:\t{name}\nState:\tS (sleeping)\nRssAnon:\t  300 kB\nCoreDumping:\t{d}\nThreads:\t9\n");
        assert!(dumping(&status("WebKitWebProces", "1")));
        assert!(!dumping(&status("WebKitWebProces", "0")));
        assert!(!dumping(&status("cyex-deck", "1")));
        assert!(!dumping("Name:\tWebKitWebProces\n") && !dumping(""));
    }

    #[test]
    fn v118_27_the_screens_line_has_sizes_and_no_names() {
        let left = [(2560, 1080, 0, 0, 1, 59_940), (1920, 1080, 4480, 0, 1, 144_000)];
        assert_eq!(screens_line(false, (1920, 1080), &left), "screens: 1920x1080 removed, now 2: 2560x1080 at 0,0 x1 60 Hz; 1920x1080 at 4480,0 x1 144 Hz");
        assert_eq!(screens_line(false, (1920, 1080), &[]), "screens: 1920x1080 removed, now 0: none");
    }
}
