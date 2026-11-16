//! The Linux side of `devtools` (L1).

// L1 stub: no DevTools Protocol call on WebKitGTK; a script through run_javascript where it can stand in.
pub async fn call(_window: &tauri::WebviewWindow, _method: &'static str, _params: String) -> Option<String> {
    None
}
