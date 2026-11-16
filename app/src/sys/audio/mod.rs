//! V1051-01 The app's audio. On Windows its own sounds play here (`out`), and every audio
//! session of the app and its WebView2 processes gets the app's name, icon and grouping
//! (`sessions`), so Windows' volume mixer lists "cyex deck" (and "cyex deck - streams").
//! Elsewhere there is nothing to name or play through yet.
//! Why it's built this way: docs/changes/v1.051-plans/batch-1.md.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{Watcher, outputs, play, prime};
