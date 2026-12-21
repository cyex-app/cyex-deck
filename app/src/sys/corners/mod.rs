//! V105-18 Small rounded corners (4 px) for pop-ups, where the OS has a call for it.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::small_corners;
