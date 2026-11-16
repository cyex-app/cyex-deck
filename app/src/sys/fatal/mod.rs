//! A plain Windows message box for errors before any window exists (the release build has
//! no console). Blocks until it's closed.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

/// Shows `text` under `title`; returns once the user closed it.
pub fn show(title: &str, text: &str) {
    imp::show(title, text);
}
