//! V106-35 The taskbar button's flash. tao's `request_user_attention` blinks 4 times and
//! stops on its own, so the app calls `FlashWindowEx` itself: tray only (the custom frame
//! never blinks), until the window comes to the front or `stop` runs.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{start, stop};
