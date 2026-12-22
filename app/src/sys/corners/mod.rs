//! V105-18 V117-23 Window frame corners, where the OS has a call for it: Sharp keeps the
//! system default, Rounded asks for round corners, pop-ups always get the small ones.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::set_corners;
