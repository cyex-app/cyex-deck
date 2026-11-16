//! Calls into the web engine's own window (WebView2 on Windows): memory level, speaker
//! choice, a script run, the page's close request and the picture cache (V107-H1, V1051-01..03).

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{allow_speaker_choice, clear_picture_cache, low_memory, on_page_close, run_script};
