//! The Linux side of `webview` (L1, L15): WebKitGTK calls through `with_webview`, which hands
//! over the `webkit2gtk::WebView` on the GTK thread. Docs of each call are in `windows.rs`.
//! Never compiled on Windows; the logic these calls need is in plain code elsewhere.

use javascriptcore::ValueExt;
use webkit2gtk::gio::Cancellable;
use webkit2gtk::{WebViewExt, WebsiteDataManagerExtManual, WebsiteDataTypes, glib};

/// L15 No memory level in WebKitGTK, so nothing to give back. The window is not hidden here:
/// GTK unmaps a minimized window's view, and WebKit reports `hidden` to the page by itself.
pub fn low_memory(_window: &tauri::WebviewWindow, _low: bool) {}

/// L15 WebKitGTK has no microphone-permission gate on `setSinkId`/`enumerateDevices` output
/// labels the way Chromium has, so there is nothing to allow; `done` runs at once. Whether
/// `setSinkId` exists at all is for the page to test (the picker hides when it doesn't).
pub fn allow_speaker_choice(_window: &tauri::WebviewWindow, _allow: bool, done: impl FnOnce() + Send + 'static) {
    done();
}

/// L15 Runs a script in the page (main world) and returns its result as JSON text, or `None`.
/// `undefined` comes back as `null`, as WebView2 does. The result is never logged.
pub async fn run_script(window: &tauri::WebviewWindow, script: &'static str) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
    window
        .with_webview(move |w| {
            w.inner()
                .evaluate_javascript(script, None, None, None::<&Cancellable>, move |res| {
                    let json = res
                        .ok()
                        .map(|v| v.to_json(0).map_or_else(|| "null".to_owned(), |s| s.to_string()));
                    let _ = tx.send(json);
                });
        })
        .ok()?;
    tokio::time::timeout(std::time::Duration::from_secs(2), rx).await.ok()?.ok()?
}

/// L15 Calls `f` when the page asks to close its window (`window.close()`): WebKit's `close` signal.
pub fn on_page_close(window: &tauri::WebviewWindow, f: impl Fn() + Send + 'static) {
    let _ = window.with_webview(move |w| {
        w.inner().connect_close(move |_| f());
    });
}

/// L15 Empties WebKit's disk cache. The windows share one website data manager (private
/// ones have their own and are not touched).
pub async fn clear_picture_cache(window: &tauri::WebviewWindow) -> Result<(), String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
    window
        .with_webview(move |w| {
            let Some(manager) = w.inner().website_data_manager() else {
                let _ = tx.send(Err("This WebKit can’t clear its cache.".into()));
                return;
            };
            // TimeSpan(0): everything, not only what is older than a span.
            manager.clear(WebsiteDataTypes::DISK_CACHE, glib::TimeSpan(0), None::<&Cancellable>, move |r| {
                let _ = tx.send(r.map_err(|e| e.to_string()));
            });
        })
        .map_err(|e| e.to_string())?;
    tokio::time::timeout(std::time::Duration::from_secs(15), rx)
        .await
        .map_err(|_| "Clearing took too long.".to_string())?
        .map_err(|_| "Clearing didn’t finish.".to_string())?
}
