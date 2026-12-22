//! The Linux side of `workarea` (L1, L17); the API and docs are in `mod.rs`. Never compiled
//! on Windows.
//! X11: the window takes the monitor, less 1 px on the panel's side when `taskbar` is on, from
//! tauri's `Monitor::work_area` (GDK's `workarea`, which reads `_NET_WORKAREA`). Whether a
//! window manager lets a fullscreen window move or resize is up to it: those that don't leave
//! it covering the monitor, which is the same as `taskbar` off.
//! Wayland: a client can't place its window and the compositor decides what fullscreen
//! covers, so this does nothing there (the platform flag hides the setting).

use super::{Rect, rect_at, target, wayland};

/// L73 Also asked by `frame` and `windows::minimize`.
pub fn on_wayland() -> bool {
    let var = |k| std::env::var(k).ok();
    wayland(
        var("WAYLAND_DISPLAY").as_deref(),
        var("XDG_SESSION_TYPE").as_deref(),
        var("GDK_BACKEND").as_deref(),
    )
}

/// Sizes `window` to its monitor's work area (`taskbar`) or the whole monitor.
pub fn set(window: &tauri::WebviewWindow, taskbar: bool) {
    if on_wayland() {
        return;
    }
    let Ok(Some(monitor)) = window.current_monitor() else { return };
    let (p, s) = (monitor.position(), monitor.size());
    let (wp, ws) = (monitor.work_area().position, monitor.work_area().size);
    let monitor_rect: Rect = rect_at((p.x, p.y), (s.width, s.height));
    let work: Rect = rect_at((wp.x, wp.y), (ws.width, ws.height));
    let r = target(monitor_rect, work, taskbar);
    let _ = window.set_position(tauri::PhysicalPosition::new(r.left, r.top));
    let _ = window.set_size(tauri::PhysicalSize::new(
        u32::try_from(r.right - r.left).unwrap_or(0),
        u32::try_from(r.bottom - r.top).unwrap_or(0),
    ));
}
