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
