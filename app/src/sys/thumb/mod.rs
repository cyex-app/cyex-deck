//! V1051-05 A small PNG of an image, for the upload question's thumbnails (Windows: WIC, so no
//! decoder crate is needed; decodes PNG, JPG and GIF first frame, and WebP where Windows has
//! its codec. L41 Linux: the `image` crate, same four formats). Undecodable files answer "unknown".

#[cfg(any(target_os = "linux", test))]
mod pixels;
// L41 Linux's decoders (the `image` crate); Windows compiles it for the tests only.
#[cfg(any(target_os = "linux", test))]
mod image_impl;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{all_clear, squares, thumbnail};
