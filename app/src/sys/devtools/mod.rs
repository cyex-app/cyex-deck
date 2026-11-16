//! V1051-02 One DevTools Protocol call in a window's page (WebView2's
//! `CallDevToolsProtocolMethod`), e.g. clearing 7TV's origins from a shared profile.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

/// The call's JSON answer, or `None` (failed, timed out, or not on Windows).
pub async fn call(window: &tauri::WebviewWindow, method: &'static str, params: String) -> Option<String> {
    imp::call(window, method, params).await
}
