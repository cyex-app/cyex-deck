//! L4 What this system can do. One `Platform` goes to the UI once at start (`platform_info`,
//! `ui/src/lib/platform.ts`); settings rows and menus for a feature the system can't do are
//! hidden, not greyed out. Windows: everything on, as it always was. Linux: conservative
//! values from the session (`XDG_SESSION_TYPE`, `WAYLAND_DISPLAY`); a feature's own probe
//! (tray watcher, portals) turns more off or on later.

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

    /// Linux from the session variables as read (`None` = unset). A session type of `x11`
    /// wins over a leftover `WAYLAND_DISPLAY`.
    #[cfg(any(not(windows), test))]
    pub fn linux(session_type: Option<&str>, wayland_display: Option<&str>) -> Platform {
        let wayland = match session_type.map(str::trim) {
            Some("wayland") => true,
            Some("x11") => false,
            _ => wayland_display.is_some_and(|d| !d.trim().is_empty()),
        };
        Platform {
            os: Os::Linux,
            wayland,
            tray: true,
            global_hotkeys: !wayland,
            taskbar_room: !wayland,
            output_devices: false,
            audio_session_names: false,
            toast_buttons: false,
            thumbnails: false,
            low_memory: false,
        }
    }

    /// The flags of this run, worked out once.
    pub fn current() -> &'static Platform {
        static CURRENT: OnceLock<Platform> = OnceLock::new();
        CURRENT.get_or_init(detect)
    }
}

#[cfg(windows)]
fn detect() -> Platform {
    Platform::windows()
}

#[cfg(not(windows))]
fn detect() -> Platform {
    let var = |k: &str| std::env::var(k).ok();
    Platform::linux(var("XDG_SESSION_TYPE").as_deref(), var("WAYLAND_DISPLAY").as_deref())
}

#[tauri::command]
pub fn platform_info() -> Platform {
    Platform::current().clone()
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
            Platform::linux(Some("wayland"), None),
            Platform::linux(None, Some("wayland-0")),
            Platform::linux(Some("tty"), Some("wayland-0")),
        ] {
            assert!(p.wayland && !p.global_hotkeys && !p.taskbar_room, "{p:?}");
            assert!(p.tray);
        }
    }

    #[test]
    fn l4_x11_keeps_them() {
        for p in [
            Platform::linux(Some("x11"), None),
            // XWayland leaves the display variable behind in an X11 session.
            Platform::linux(Some("x11"), Some("wayland-0")),
            Platform::linux(None, None),
            Platform::linux(None, Some(" ")),
        ] {
            assert!(!p.wayland && p.global_hotkeys && p.taskbar_room, "{p:?}");
        }
    }

    #[test]
    fn l4_linux_hides_what_isnt_built_yet() {
        let p = Platform::linux(Some("x11"), None);
        assert_eq!(p.os, Os::Linux);
        assert!(!p.output_devices && !p.audio_session_names && !p.toast_buttons);
        assert!(!p.thumbnails && !p.low_memory);
    }

    #[test]
    fn l4_goes_to_the_page_in_camel_case() {
        let json = serde_json::to_value(Platform::linux(Some("wayland"), None)).unwrap();
        assert_eq!(json["os"], "linux");
        assert_eq!(json["wayland"], true);
        assert_eq!(json["globalHotkeys"], false);
        assert_eq!(json["audioSessionNames"], false);
    }
}
