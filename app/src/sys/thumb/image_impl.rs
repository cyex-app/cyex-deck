//! L14 The Linux decode and encode around `pixels.rs`, with the `image` crate (PNG only, as
//! built). NOT COMPILED YET: `image` isn't a direct dependency of cyex-deck. To turn it on,
//! add to `app/Cargo.toml`
//!
//! ```toml
//! [target.'cfg(target_os = "linux")'.dependencies]
//! image = { version = "0.25", default-features = false, features = ["png"] }
//! ```
//!
//! then in `mod.rs` change `#[cfg(any())]` on `mod image_impl;` to `#[cfg(target_os = "linux")]`
//! and make `linux.rs` call these three functions. Other formats answer None ("unknown").

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, ImageFormat};

use super::pixels::{area_scale, clear_verdict, fit, png_size, rgba_to_bgra};

/// (w, h, RGBA) of a PNG.
fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory_with_format(bytes, ImageFormat::Png).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some((w, h, img.into_raw()))
}

pub fn thumbnail(bytes: Vec<u8>, max: u32) -> Option<Vec<u8>> {
    png_size(&bytes)?;
    let (w, h, rgba) = decode(&bytes)?;
    let (tw, th) = fit(w, h, max);
    let scaled = if (tw, th) == (w, h) { rgba } else { area_scale(&rgba, w, h, tw, th) };
    let mut out = Vec::new();
    PngEncoder::new(&mut out).write_image(&scaled, tw, th, ExtendedColorType::Rgba8).ok()?;
    Some(out)
}

pub fn all_clear(files: Vec<Vec<u8>>) -> Vec<Option<bool>> {
    files.iter().map(|f| clear_verdict(f, decode)).collect()
}

pub fn squares(files: Vec<Vec<u8>>, side: u32) -> Vec<Option<Vec<u8>>> {
    files
        .iter()
        .map(|f| {
            png_size(f)?;
            let (w, h, rgba) = decode(f)?;
            let mut px = area_scale(&rgba, w, h, side, side);
            rgba_to_bgra(&mut px);
            Some(px)
        })
        .collect()
}
