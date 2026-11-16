//! The Linux side of `webview` (L1).

// L1 stub: WebKitGTK has no memory level; hide the view and let the page see `hidden`.
pub fn low_memory(_window: &tauri::WebviewWindow, _low: bool) {}

// L1 stub: WebKitGTK lists speakers without a permission; `done` may run at once.
pub fn allow_speaker_choice(_window: &tauri::WebviewWindow, _allow: bool, _done: impl FnOnce() + Send + 'static) {}

// L1 stub: evaluate the script through WebKitGTK and return its JSON.
pub async fn run_script(_window: &tauri::WebviewWindow, _script: &'static str) -> Option<String> {
    None
}

// L1 stub: WebKitGTK's `close` signal.
pub fn on_page_close(_window: &tauri::WebviewWindow, _f: impl Fn() + Send + 'static) {}

// L1 stub: clear the disk cache through WebKitGTK's website data manager.
pub async fn clear_picture_cache(_window: &tauri::WebviewWindow) -> Result<(), String> {
    Ok(())
}
