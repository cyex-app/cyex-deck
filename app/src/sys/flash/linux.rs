//! The Linux side of `flash` (L8): the window manager's urgency hint through tao. It stays
//! lit until the window is focused (as on Windows) or `stop` clears it. Not compiled on Windows.

use tauri::UserAttentionType;

/// Lights the urgency hint (GTK `set_urgency_hint(true)`).
pub fn start(window: &tauri::WebviewWindow) {
    let _ = window.request_user_attention(Some(UserAttentionType::Informational));
}

/// Clears it.
pub fn stop(window: &tauri::WebviewWindow) {
    let _ = window.request_user_attention(None);
}
