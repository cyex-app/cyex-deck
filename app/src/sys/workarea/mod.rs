//! V110-B10 Theatre is fullscreen, which covers the taskbar. At the bottom edge the taskbar
//! shows, and the window covers the whole monitor again after. tao keeps its fullscreen state
//! throughout, so the app still counts as fullscreen. L17 Linux does this on X11 only.
//! V110-N10 Windows hides the taskbar only for a window that covers the whole monitor, so the
//! window gives up 1 px on the taskbar's side and the taskbar (always on top) shows over it.
//! Shrinking to the work area made the picture jump by the taskbar's height.

/// A rectangle in physical px.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// The rect to give the window: the monitor less 1 px on each side the taskbar takes (the
/// bottom for a hidden-away taskbar) while it should show, else the whole monitor. A work area
/// that isn't inside the monitor (or is empty) is not trusted: the monitor stays.
pub fn target(monitor: Rect, work: Rect, taskbar: bool) -> Rect {
    let inside = work.left >= monitor.left
        && work.top >= monitor.top
        && work.right <= monitor.right
        && work.bottom <= monitor.bottom
        && work.right > work.left
        && work.bottom > work.top;
    if !(taskbar && inside) {
        return monitor;
    }
    let mut r = monitor;
    r.left += i32::from(work.left > monitor.left);
    r.top += i32::from(work.top > monitor.top);
    r.right -= i32::from(work.right < monitor.right);
    r.bottom -= i32::from(work.bottom < monitor.bottom || work == monitor);
    r
}

/// L17 A rect from a position and a size, in physical px. A size past `i32` is cut.
#[cfg(any(target_os = "linux", test))]
pub fn rect_at((x, y): (i32, i32), (w, h): (u32, u32)) -> Rect {
    let side = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
    Rect { left: x, top: y, right: x.saturating_add(side(w)), bottom: y.saturating_add(side(h)) }
}

/// L17 Whether windows can't be placed (a Wayland session, unless GTK was told to use X11
/// through XWayland): from `WAYLAND_DISPLAY`, `XDG_SESSION_TYPE` and `GDK_BACKEND`. L39 The one
/// detector (platform flags use it too): `GDK_BACKEND=x11` or `XDG_SESSION_TYPE=x11` mean X11 even
/// with a leftover display variable.
#[cfg(any(target_os = "linux", test))]
pub fn wayland(display: Option<&str>, session_type: Option<&str>, gdk_backend: Option<&str>) -> bool {
    if gdk_backend.is_some_and(|b| b.split(',').next().is_some_and(|first| first.trim() == "x11")) {
        return false;
    }
    match session_type.map(str::trim) {
        Some(t) if t.eq_ignore_ascii_case("x11") => false,
        Some(t) if t.eq_ignore_ascii_case("wayland") => true,
        _ => display.is_some_and(|d| !d.trim().is_empty()),
    }
}

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::set;
#[cfg(not(windows))]
pub use imp::on_wayland;

#[cfg(test)]
mod tests {
    use super::*;

    const MON: Rect = Rect { left: 0, top: 0, right: 3840, bottom: 2160 };
    const WORK: Rect = Rect { left: 0, top: 0, right: 3840, bottom: 2112 };

    #[test]
    fn v110_n10_the_window_gives_up_1_px_on_the_taskbar_side() {
        assert_eq!(target(MON, WORK, true), Rect { bottom: 2159, ..MON });
        assert_eq!(target(MON, WORK, false), MON);
        let left = Rect { left: 96, ..MON };
        assert_eq!(target(MON, left, true), Rect { left: 1, ..MON });
        // A hidden-away taskbar leaves the work area whole: the bottom gives.
        assert_eq!(target(MON, MON, true), Rect { bottom: 2159, ..MON });
    }

    #[test]
    fn l17_wayland_is_told_apart_from_x11() {
        assert!(wayland(Some("wayland-0"), None, None));
        assert!(wayland(None, Some("Wayland"), None));
        assert!(!wayland(None, Some("x11"), None));
        assert!(!wayland(Some(""), None, None));
        // L39 A session of x11 beats a leftover display variable, for both detectors.
        assert!(!wayland(Some("wayland-0"), Some("x11"), None));
        assert!(wayland(Some("wayland-0"), Some("tty"), None));
        // GTK on XWayland places windows.
        assert!(!wayland(Some("wayland-0"), Some("wayland"), Some("x11")));
        assert!(wayland(Some("wayland-0"), None, Some("wayland,x11")));
    }

    #[test]
    fn l17_rect_from_position_and_size() {
        assert_eq!(rect_at((-1920, 0), (1920, 1080)), Rect { left: -1920, top: 0, right: 0, bottom: 1080 });
        assert_eq!(rect_at((0, 0), (u32::MAX, 5)).right, i32::MAX);
    }

    #[test]
    fn a_work_area_outside_the_monitor_is_ignored() {
        let bad = Rect { left: 0, top: 0, right: 4000, bottom: 2112 };
        assert_eq!(target(MON, bad, true), MON);
        let empty = Rect { left: 0, top: 0, right: 0, bottom: 0 };
        assert_eq!(target(MON, empty, true), MON);
    }
}
