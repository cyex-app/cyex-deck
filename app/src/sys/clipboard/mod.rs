//! L47 Reading the system clipboard when the page can't. WebKitGTK may refuse
//! `navigator.clipboard.readText()` outside a user gesture (the Paste menu item runs after a
//! click and an await), so the page asks here instead. Linux reads GTK's clipboard on the GTK
//! main thread; Windows never asks (the page's own call works) and gets nothing.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

/// The clipboard's text, or `None` when it holds none, can't be read, or this system doesn't use it.
/// Blocks briefly: call it off the async runtime's main loop (`spawn_blocking`).
pub fn read_text(app: &tauri::AppHandle) -> Option<String> {
    imp::read_text(app)
}
