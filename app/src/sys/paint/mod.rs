//! V110-F01..F03 The Windows side of keeping windows painting (`windows::paint` decides).
//! WebView2's `ProcessFailed` per webview, the nudge that makes a webview take its surface
//! again, and the display, power and session notices the main window's subclass passes on.

/// What a webview's `ProcessFailed` said (V110-F01).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The page's renderer crashed or was ended.
    RenderExited,
    /// The page's renderer stopped answering.
    Unresponsive,
    /// The GPU process went away (WebView2 starts a new one).
    GpuExited,
    /// Anything else (browser, utility, frame renderer…): logged only.
    Other(i32),
}

/// A display, power or session change the main window heard about (V110-F03), or the
/// start and end of a window drag (V110-F02).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    DisplayChanged,
    DpiChanged,
    Suspend,
    Resume,
    MonitorOff,
    MonitorOn,
    Lock,
    Unlock,
    SizeMoveStart,
    SizeMoveEnd,
}

type Sink = Box<dyn Fn(Notice) + Send + Sync>;

static NOTICES: std::sync::OnceLock<Sink> = std::sync::OnceLock::new();

/// Where the notices go. Set once.
pub fn on_notice(f: impl Fn(Notice) + Send + Sync + 'static) {
    let _ = NOTICES.set(Box::new(f));
}

#[cfg_attr(not(windows), allow(dead_code))]
fn notify(n: Notice) {
    if let Some(f) = NOTICES.get() {
        f(n);
    }
}

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{foreground, nudge, on_message, on_process_failed, shown, watch_display};
