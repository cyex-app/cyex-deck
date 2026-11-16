//! The Linux side of `flash` (L1).

// L1 stub: ask the window manager for attention (urgency hint / xdg-activation) until focused.
pub fn start(_window: &tauri::WebviewWindow) {}

// L1 stub: clear the urgency hint.
pub fn stop(_window: &tauri::WebviewWindow) {}
