//! The Linux side of `frame` (L1, L18); the API and docs are in `mod.rs`. Never compiled on
//! Windows. Nothing to subclass: GTK sizes a fullscreen window to its monitor itself, and the
//! session ending comes from logind's `PrepareForShutdown`, which `paint`'s logind thread
//! passes on through `session_ending`.

use super::Centi;

/// No subclass on Linux.
pub fn attach(_window: &tauri::WebviewWindow) {}

/// The zoom's smallest size, as tao's minimum (GTK geometry hints; they don't restore a
/// maximized window the way Windows does). The hundredths are already logical px.
pub fn set_min(window: &tauri::WebviewWindow, (w, h): Centi) {
    let min = (w, h) != (0, 0);
    let size = tauri::LogicalSize::new(f64::from(w) / 100.0, f64::from(h) / 100.0);
    let _ = window.set_min_size(min.then_some(size));
}

/// Minimized and maximized as tao has them (GTK window state).
pub fn state(window: &tauri::Window) -> Option<(bool, bool)> {
    Some((window.is_minimized().ok()?, window.is_maximized().ok()?))
}

/// L73 Wayland: a window can't unminimize or raise itself without an activation token from a
/// click in it, so a plain show from the tray or a hotkey only gets GNOME's "is ready" note.
/// A main window that isn't in front is unmapped first; the show that follows maps it anew,
/// on screen. X11 and a window already in front: nothing.
pub fn unmap_if_away(window: &tauri::WebviewWindow) {
    if crate::sys::workarea::on_wayland() && !window.is_focused().unwrap_or(true) {
        let _ = window.hide();
    }
}
