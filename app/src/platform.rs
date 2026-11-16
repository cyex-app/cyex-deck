//! L4 What this system can do. One `Platform` goes to the UI once at start (`platform_info`,
//! `ui/src/lib/platform.ts`); settings rows and menus for a feature the system can't do are
//! hidden, not greyed out. Windows: everything on, as it always was. Linux: conservative
//! values from the session (`XDG_SESSION_TYPE`, `WAYLAND_DISPLAY`) plus D-Bus probes (L33
//! notification buttons, L34 tray watcher, L43 GlobalShortcuts portal) on their own thread.

use std::time::Duration;
#[cfg(not(windows))]
use std::sync::OnceLock;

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
            Platform::windows()
        }
        #[cfg(not(windows))]
        {
            let var = |k: &str| std::env::var(k).ok();
            Platform::linux(var("XDG_SESSION_TYPE").as_deref(), var("WAYLAND_DISPLAY").as_deref(), var("GDK_BACKEND").as_deref())
                .with_probes(probes(wait))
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

#[cfg(not(windows))]
fn probes(wait: Duration) -> Option<Probes> {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Condvar, Mutex};

    #[derive(Default)]
    struct Slot {
        done: Mutex<Option<Probes>>,
        ready: Condvar,
    }
    static SLOT: OnceLock<Arc<Slot>> = OnceLock::new();
    let slot = SLOT.get_or_init(|| {
        let slot = Arc::new(Slot::default());
        let mine = slot.clone();
        let started = std::thread::Builder::new().name("platform-probes".into()).spawn(move || {
            let found = linux::probe();
            *mine.done.lock().unwrap_or_else(|p| p.into_inner()) = Some(found);
            mine.ready.notify_all();
        });
        if started.is_err() {
            // No thread, no answer: both read as off.
            *slot.done.lock().unwrap_or_else(|p| p.into_inner()) = Some(Probes::default());
        }
        slot
    });
    // L9 One wait for the whole start: once a wait ran out, later asks only look.
    static TIMED_OUT: AtomicBool = AtomicBool::new(false);
    let wait = if TIMED_OUT.load(Ordering::Relaxed) { Duration::ZERO } else { wait };
    let guard = slot.done.lock().unwrap_or_else(|p| p.into_inner());
    let (guard, _) = slot
        .ready
        .wait_timeout_while(guard, wait, |d| d.is_none())
        .unwrap_or_else(|p| p.into_inner());
    if guard.is_none() && !wait.is_zero() {
        TIMED_OUT.store(true, Ordering::Relaxed);
    }
    *guard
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
        );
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
