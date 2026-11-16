//! V1051-05 A small PNG of an image, for the upload question's thumbnails (Windows: WIC, so no
//! decoder crate is needed; decodes PNG, JPG and GIF first frame, and WebP where Windows has
//! its codec). Without a decoder every function answers "unknown".

#[cfg(any(target_os = "linux", test))]
mod pixels;
// L14 Waits for the `image` line in app/Cargo.toml (see the file); `any()` is never true.
#[cfg(any())]
mod image_impl;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{all_clear, squares, thumbnail};
