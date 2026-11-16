//! The Linux side of `frame` (L1).

use super::Centi;

// L1 stub: nothing to subclass; GTK reports min size and fullscreen through tao.
pub fn attach(_window: &tauri::WebviewWindow) {}

// L1 stub: keep tao's min size (the Windows subclass answer is not needed).
pub fn set_min(window: &tauri::WebviewWindow, (w, h): Centi) {
    let size = tauri::LogicalSize::new(f64::from(w) / 100.0, f64::from(h) / 100.0);
    let _ = window.set_min_size(Some(size));
}

// L1 stub: tao's own minimized and maximized state.
pub fn state(window: &tauri::Window) -> Option<(bool, bool)> {
    Some((window.is_minimized().ok()?, window.is_maximized().ok()?))
}
