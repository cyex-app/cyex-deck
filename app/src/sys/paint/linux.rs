//! The Linux side of `paint` (L1).

use super::Failure;

// L1 stub: WebKitGTK's web-process-terminated signal mapped to `Failure`.
pub fn on_process_failed(_webview: &tauri::Webview, _f: impl Fn(Failure, i32, i32) + Send + 'static) {}

// L1 stub: queue a redraw of the web view.
pub fn nudge(_webview: &tauri::Webview, done: impl FnOnce(Result<(), String>) + Send + 'static) {
    done(Ok(()));
}

// L1 stub: tao's visible and not minimized.
pub fn shown(window: &tauri::Window) -> bool {
    window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
}

// L1 stub: tao's focus state.
pub fn foreground(window: &tauri::Window) -> bool {
    window.is_focused().unwrap_or(false)
}

// L1 stub: feed `Notice`s from monitor, suspend and screen-lock signals.
pub fn watch_display(_window: &tauri::WebviewWindow) {}
