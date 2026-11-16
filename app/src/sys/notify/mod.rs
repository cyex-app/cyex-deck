//! L1 One desktop toast: title, text, a round picture, one button, and what a click does.
//! `toasts` decides what to show and when; this is only the OS call (WinRT on Windows).

use std::path::Path;

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

/// What to put on the screen. `body` and `image` may be empty or missing.
pub struct Toast<'a> {
    pub title: &'a str,
    pub body: &'a str,
    /// A local picture file, shown round.
    pub image: Option<&'a Path>,
    /// The label of the one button under the text.
    pub button: Option<&'a str>,
}

/// Where the user clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Body,
    Button,
}

/// Shows `toast`; `on_click` runs on the OS's thread when it's clicked. Silent.
pub fn show(toast: &Toast<'_>, on_click: impl Fn(Click) + Send + 'static) -> Result<(), String> {
    imp::show(toast, on_click)
}
