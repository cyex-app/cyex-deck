//! The Linux side of `devtools` (L10): WebKitGTK has no DevTools Protocol, and tauri's
//! `open_devtools` only opens the inspector window (debug builds only), so a protocol call
//! has no equivalent: always `None`. Callers treat that as "couldn't".

pub async fn call(_window: &tauri::WebviewWindow, _method: &'static str, _params: String) -> Option<String> {
    None
}
