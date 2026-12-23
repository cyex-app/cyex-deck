//! L4 What this system can do. One `Platform` goes to the UI once at start (`platform_info`,
//! `ui/src/lib/platform.ts`); settings rows and menus for a feature the system can't do are
//! hidden, not greyed out. Windows: everything on, as it always was. Linux: conservative
//! values from the session (`XDG_SESSION_TYPE`, `WAYLAND_DISPLAY`) plus D-Bus probes (L33
//! notification buttons, L34 tray watcher, L43 GlobalShortcuts portal) on their own thread.

use std::time::Duration;

use serde::Serialize;
use ts_rs::TS;

/// The system the app runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Os {
    Windows,
    Linux,
}

/// One flag per feature a system may lack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Platform {
    pub os: Os,
    /// A Wayland session (no window placement, no global key grabs).
    pub wayland: bool,
    /// A notification-area icon and "minimize/close to tray".
    pub tray: bool,
    /// Hotkeys that work while another app is in front.
    pub global_hotkeys: bool,
    /// Theatre leaves room for the taskbar at the bottom edge.
    pub taskbar_room: bool,
    /// Choosing the speaker for streams and sounds.
    pub output_devices: bool,
    /// The volume mixer shows the app's streams under their own name.
    pub audio_session_names: bool,
    /// Notifications with buttons.
    pub toast_buttons: bool,
    /// Small pictures made by the system's own codecs.
    pub thumbnails: bool,
    /// Trimming a minimized window's memory.
    pub low_memory: bool,
    /// L124 Cross-fades between whole-page states (`document.startViewTransition`). L144 Never on Linux.
    pub view_transitions: bool,
    /// L153 Twitch's low latency (the newest segment played as it arrives). Off on Linux media
    /// stacks older than GStreamer 1.24 / WebKitGTK 2.52 (the AppImage's): the setting hides and
    /// streams play as with it off (`sys::media::low_latency_works`).
    pub low_latency: bool,
    /// Captions: the recogniser is beside the app, and there is a model or a host to get one from.
    pub captions: bool,
}

impl Platform {
    #[cfg(any(windows, test))]
    pub fn windows() -> Platform {
        Platform {
            os: Os::Windows,
            wayland: false,
            tray: true,
            global_hotkeys: true,
            taskbar_room: true,
            output_devices: true,
            audio_session_names: true,
            toast_buttons: true,
            thumbnails: true,
            low_memory: true,
            view_transitions: true,
            low_latency: true,
            captions: true,
        }
    }

    /// Linux from the session variables as read (`None` = unset). L39 Wayland is decided by
    /// the same function as window placement (`sys::workarea::wayland`).
    #[cfg(any(not(windows), test))]
    pub fn linux(session_type: Option<&str>, wayland_display: Option<&str>, gdk_backend: Option<&str>) -> Platform {
        let wayland = crate::sys::workarea::wayland(wayland_display, session_type, gdk_backend);
        Platform {
            os: Os::Linux,
            wayland,
            tray: true,
            global_hotkeys: !wayland,
            taskbar_room: !wayland,
            output_devices: false,
            audio_session_names: false,
            toast_buttons: false,
            thumbnails: true,
            low_memory: false,
            // L144 Off on all Linux: WebKitGTK 2.52.6 crashed in the first one with its DMABUF
            // renderer off (L124), and none ran with a GPU on 2.50.
            view_transitions: false,
            low_latency: true,
            captions: true,
        }
    }

    /// L33 L34 L43 The answers of the D-Bus probes. A probe that isn't back yet counts as no.
    /// Wayland gets global hotkeys back when the desktop has the GlobalShortcuts portal.
    #[cfg(any(not(windows), test))]
    pub fn with_probes(mut self, probes: Option<Probes>) -> Platform {
        let p = probes.unwrap_or_default();
        self.tray = p.tray;
        self.toast_buttons = p.toast_buttons;
        self.global_hotkeys = !self.wayland || p.global_shortcuts;
        self
    }

    /// The flags of this run. On Linux the probes ran on their own thread since the first
    /// ask; this waits for them up to `wait`, so start stays quick and a stuck bus can't hold
    /// it (those two flags read as off then).
    pub fn current(wait: Duration) -> Platform {
        #[cfg(windows)]
        {
            let _ = wait;
            Platform { captions: crate::captions::possible(), ..Platform::windows() }
        }
        #[cfg(not(windows))]
        {
            let var = |k: &str| std::env::var(k).ok();
            let p = Platform::linux(
                var("XDG_SESSION_TYPE").as_deref(),
                var("WAYLAND_DISPLAY").as_deref(),
                var("GDK_BACKEND").as_deref(),
            );
            Platform { low_latency: crate::sys::media::low_latency_works(), captions: crate::captions::possible(), ..p.with_probes(probes(wait)) }
        }
    }
}

/// L33 L34 L43 What the session's bus says about the tray, notification buttons and the
/// GlobalShortcuts portal.
#[cfg(any(not(windows), test))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Probes {
    pub tray: bool,
    pub toast_buttons: bool,
    pub global_shortcuts: bool,
}

#[cfg(not(windows))]
mod linux;

/// L52 The tray and toast-button answers come first and the portal's after, each in its own
/// slot: a slow portal (D-Bus activation at login) can't hold up the tray or the toasts.
#[cfg(not(windows))]
fn probes(wait: Duration) -> Option<Probes> {
    static BASIC: Slot<(bool, bool)> = Slot::new();
    static PORTAL: Slot<bool> = Slot::new();
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        let started = std::thread::Builder::new().name("platform-probes".into()).spawn(|| {
            BASIC.put(linux::basic());
            PORTAL.put(linux::portal());
        });
        if started.is_err() {
            // No thread, no answer: all read as off.
            BASIC.put((false, false));
            PORTAL.put(false);
        }
    });
    let until = std::time::Instant::now() + wait;
    let (tray, toast_buttons) = BASIC.get(wait)?;
    let tray = tray || TRAY_LATE.load(std::sync::atomic::Ordering::Relaxed);
    let global_shortcuts = PORTAL.get(until.saturating_duration_since(std::time::Instant::now())).unwrap_or(false);
    Some(Probes { tray, toast_buttons, global_shortcuts })
}

/// L72 The tray watcher came after the probe said no.
#[cfg(not(windows))]
static TRAY_LATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// L72 Linux with no tray at start: waits for a tray watcher, then runs `up` on the main
/// thread (it builds the icon; true = up, no more waiting). The flags then read tray = yes
/// and every page hears `platform:changed`.
#[cfg(not(windows))]
pub fn when_tray_comes(app: &tauri::AppHandle, up: fn(&tauri::AppHandle) -> bool) {
    use tauri::Emitter;
    let app = app.clone();
    linux::on_watcher(move || {
        TRAY_LATE.store(true, std::sync::atomic::Ordering::Relaxed);
        let (tx, rx) = std::sync::mpsc::channel();
        let main = app.clone();
        let queued = app.run_on_main_thread(move || {
            let _ = tx.send(up(&main));
        });
        if queued.is_err() {
            return true;
        }
        // No answer: the app is closing.
        let built = rx.recv().unwrap_or(true);
        if built {
            let _ = app.emit("platform:changed", shown_tray(Platform::current(Duration::ZERO)));
        }
        built
    });
}

/// L72 A NameOwnerChanged that hands the tray watcher name to someone.
#[cfg(any(not(windows), test))]
fn watcher_appeared(name: &str, new_owner: &str) -> bool {
    name == "org.kde.StatusNotifierWatcher" && !new_owner.is_empty()
}

/// L52 One answer a probe thread fills in once; an ask waits for it up to its limit. L9 One
/// wait per slot for the whole start: once a wait ran out, later asks only look (and still
/// see a late answer).
#[cfg(any(not(windows), test))]
struct Slot<T> {
    done: std::sync::Mutex<Option<T>>,
    ready: std::sync::Condvar,
    timed_out: std::sync::atomic::AtomicBool,
}

#[cfg(any(not(windows), test))]
impl<T: Copy> Slot<T> {
    const fn new() -> Self {
        Slot {
            done: std::sync::Mutex::new(None),
            ready: std::sync::Condvar::new(),
            timed_out: std::sync::atomic::AtomicBool::new(false),
        }
    }

    fn put(&self, v: T) {
        *self.done.lock().unwrap_or_else(|p| p.into_inner()) = Some(v);
        self.ready.notify_all();
    }

    fn get(&self, wait: Duration) -> Option<T> {
        use std::sync::atomic::Ordering;
        let wait = if self.timed_out.load(Ordering::Relaxed) { Duration::ZERO } else { wait };
        let guard = self.done.lock().unwrap_or_else(|p| p.into_inner());
        let (guard, _) = self.ready.wait_timeout_while(guard, wait, |d| d.is_none()).unwrap_or_else(|p| p.into_inner());
        if guard.is_none() && !wait.is_zero() {
            self.timed_out.store(true, Ordering::Relaxed);
        }
        *guard
    }
}

/// L34 Whether the app may hide into the tray: the setting is on and the icon is really up.
/// Otherwise "minimize/close to tray" does what a plain minimize or close does, so a settings
/// file from Windows can't make the window vanish with no way back.
pub fn tray_wanted(setting: bool, tray_up: bool) -> bool {
    setting && tray_up
}

/// How long the page's first ask, and the tray at start, wait for the probes.
const PROBE_WAIT: Duration = Duration::from_millis(1500);

/// L34 Whether the session has a tray to put the icon in. Waits for the probe (start only).
pub fn tray_possible() -> bool {
    Platform::current(PROBE_WAIT).tray
}

/// L1 The tray rows show only when the icon is really up, not when the probe merely said yes
/// (the icon can fail to build). Windows: unchanged.
fn shown_tray(p: Platform) -> Platform {
    #[cfg(windows)]
    {
        p
    }
    #[cfg(not(windows))]
    {
        Platform { tray: p.tray && crate::tray::is_up(), ..p }
    }
}

/// Off the main thread: the probes may wait on D-Bus.
#[tauri::command]
pub async fn platform_info() -> Platform {
    let fallback = Platform::current(Duration::ZERO);
    let found = tauri::async_runtime::spawn_blocking(|| Platform::current(PROBE_WAIT)).await.unwrap_or(fallback);
    shown_tray(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l4_windows_has_everything() {
        let p = Platform::windows();
        assert!(!p.wayland);
        assert!(
            p.tray
                && p.global_hotkeys
                && p.taskbar_room
                && p.output_devices
                && p.audio_session_names
                && p.toast_buttons
                && p.thumbnails
                && p.low_memory
                && p.view_transitions
                && p.low_latency
                && p.captions
        );
    }

    #[test]
    fn l144_linux_pages_get_no_view_transitions() {
        for p in [Platform::linux(Some("x11"), None, None), Platform::linux(Some("wayland"), Some("wayland-0"), None)] {
            assert!(!p.view_transitions, "{p:?}");
        }
    }

    #[test]
    fn l4_wayland_loses_hotkeys_and_taskbar_room() {
        for p in [
            Platform::linux(Some("wayland"), None, None),
            Platform::linux(None, Some("wayland-0"), None),
            Platform::linux(Some("tty"), Some("wayland-0"), None),
        ] {
            assert!(p.wayland && !p.global_hotkeys && !p.taskbar_room, "{p:?}");
            assert!(p.tray);
        }
    }

    #[test]
    fn l4_x11_keeps_them() {
        for p in [
            Platform::linux(Some("x11"), None, None),
            // XWayland leaves the display variable behind in an X11 session.
            Platform::linux(Some("x11"), Some("wayland-0"), None),
            Platform::linux(Some("wayland"), Some("wayland-0"), Some("x11")),
            Platform::linux(None, None, None),
            Platform::linux(None, Some(" "), None),
        ] {
            assert!(!p.wayland && p.global_hotkeys && p.taskbar_room, "{p:?}");
        }
    }

    #[test]
    fn l4_linux_hides_what_isnt_built_yet() {
        let p = Platform::linux(Some("x11"), None, None);
        assert_eq!(p.os, Os::Linux);
        assert!(!p.output_devices && !p.audio_session_names && !p.toast_buttons);
        assert!(p.thumbnails && !p.low_memory);
    }

    #[test]
    fn l33_l34_probes_set_tray_and_toast_buttons() {
        let base = Platform::linux(Some("x11"), None, None);
        let yes = base.clone().with_probes(Some(Probes { tray: true, toast_buttons: true, global_shortcuts: false }));
        assert!(yes.tray && yes.toast_buttons);
        let no = base.clone().with_probes(Some(Probes { tray: false, toast_buttons: true, global_shortcuts: false }));
        assert!(!no.tray && no.toast_buttons);
        // Not answered yet: the safe side.
        let late = base.with_probes(None);
        assert!(!late.tray && !late.toast_buttons);
    }

    #[test]
    fn l43_wayland_hotkeys_follow_the_portal() {
        let wl = Platform::linux(Some("wayland"), None, None);
        let portal = Probes { global_shortcuts: true, ..Probes::default() };
        assert!(wl.clone().with_probes(Some(portal)).global_hotkeys);
        assert!(!wl.clone().with_probes(Some(Probes::default())).global_hotkeys);
        assert!(!wl.with_probes(None).global_hotkeys);
        // X11 keeps the plugin, portal or not.
        let x11 = Platform::linux(Some("x11"), None, None);
        assert!(x11.clone().with_probes(None).global_hotkeys);
        assert!(x11.with_probes(Some(portal)).global_hotkeys);
    }

    #[test]
    fn l52_a_slot_waits_once_then_only_looks() {
        let s: Slot<bool> = Slot::new();
        // Nothing yet, no wait: no answer, and that isn't a timeout.
        assert_eq!(s.get(Duration::ZERO), None);
        assert!(!s.timed_out.load(std::sync::atomic::Ordering::Relaxed));
        assert_eq!(s.get(Duration::from_millis(5)), None);
        assert!(s.timed_out.load(std::sync::atomic::Ordering::Relaxed));
        // After a timeout a long wait returns at once, and a late answer still shows.
        let t = std::time::Instant::now();
        assert_eq!(s.get(Duration::from_secs(30)), None);
        assert!(t.elapsed() < Duration::from_secs(5));
        s.put(true);
        assert_eq!(s.get(Duration::ZERO), Some(true));
    }

    #[test]
    fn l52_a_slot_answer_wakes_the_waiter() {
        let s: &'static Slot<(bool, bool)> = Box::leak(Box::new(Slot::new()));
        let t = std::thread::spawn(move || s.get(Duration::from_secs(30)));
        std::thread::sleep(Duration::from_millis(20));
        s.put((true, false));
        assert_eq!(t.join().unwrap(), Some((true, false)));
    }

    #[test]
    fn l72_only_a_new_watcher_owner_counts() {
        assert!(watcher_appeared("org.kde.StatusNotifierWatcher", ":1.80"));
        // The watcher went away (screen locked).
        assert!(!watcher_appeared("org.kde.StatusNotifierWatcher", ""));
        assert!(!watcher_appeared("org.kde.StatusNotifierItem-1-1", ":1.80"));
    }

    #[test]
    fn l34_hiding_needs_the_setting_and_a_tray() {
        assert!(tray_wanted(true, true));
        assert!(!tray_wanted(true, false));
        assert!(!tray_wanted(false, true));
        assert!(!tray_wanted(false, false));
    }

    #[test]
    fn l4_goes_to_the_page_in_camel_case() {
        let json = serde_json::to_value(Platform::linux(Some("wayland"), None, None)).unwrap();
        assert_eq!(json["os"], "linux");
        assert_eq!(json["wayland"], true);
        assert_eq!(json["globalHotkeys"], false);
        assert_eq!(json["audioSessionNames"], false);
    }
}
