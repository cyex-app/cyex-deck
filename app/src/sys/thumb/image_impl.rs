//! L14 L41 The Linux decode and encode around `pixels.rs`, with the `image` crate (PNG, JPEG,
//! WebP and GIF first frame). Linux uses it; on Windows it is compiled for the tests only, so the
//! same answers as the WIC side (`windows.rs`) are checked there too.

use std::io::Cursor;

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, ImageReader, Limits};

use super::pixels::{area_scale, clear_verdict, fit, rgba_to_bgra};

/// The most a decode may take: a side up to this, and this much memory in all (a 100 MP file
/// is refused before its pixels are read).
const MAX_SIDE: u32 = 16_384;
const MAX_ALLOC: u64 = 256 << 20;

/// (w, h, RGBA) of a PNG, JPEG, WebP or GIF (first frame). None when it won't decode or is too big.
fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let img = reader.decode().ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some((w, h, img.into_raw()))
}

pub fn thumbnail(bytes: Vec<u8>, max: u32) -> Option<Vec<u8>> {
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
            let (w, h, rgba) = decode(f)?;
            let mut px = area_scale(&rgba, w, h, side, side);
            rgba_to_bgra(&mut px);
            Some(px)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::thumb::pixels::PNG;

    /// A real 2x2 PNG (the one the WIC tests use).
    const TINY: [u8; 76] = [
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
        0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x06, 0x00, 0x00, 0x00, 0x72, 0xb6, 0x0d,
        0x24, 0x00, 0x00, 0x00, 0x13, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
        0x1f, 0x0a, 0x19, 0xc0, 0xcc, 0xff, 0xff, 0x01, 0x51, 0xc2, 0x08, 0xf8, 0xbc, 0x4f, 0x72, 0x0f,
        0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{}/src/sys/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).expect("fixture")
    }

    #[test]
    fn garbage_is_none() {
        assert!(thumbnail(vec![1, 2, 3], 96).is_none());
    }

    #[test]
    fn only_fully_clear_pngs_are_clear() {
        let files = ["marc-00.png", "marc-01.png", "marc-13.png", "marc-56.png"].map(fixture).to_vec();
        assert_eq!(all_clear(files), [Some(true), Some(false), Some(false), Some(true)]);
    }

    #[test]
    fn garbage_and_jpegs_are_unknown() {
        let png_garbage = [PNG.as_slice(), &[0; 16]].concat();
        let files = vec![vec![1, 2, 3], png_garbage, fixture("marc-26.jpg"), TINY.to_vec()];
        assert_eq!(all_clear(files), [None, None, None, Some(false)]);
        assert!(all_clear(Vec::new()).is_empty());
    }

    #[test]
    fn squares_are_side_by_side_bgra() {
        let out = squares(vec![TINY.to_vec(), vec![1, 2, 3]], 8);
        assert_eq!(out[0].as_ref().map(Vec::len), Some(8 * 8 * 4));
        assert!(out[1].is_none());
    }

    #[test]
    fn a_png_comes_back_as_a_png() {
        let out = thumbnail(TINY.to_vec(), 96).expect("a PNG decodes");
        assert_eq!(&out[..8], &PNG);
    }

    #[test]
    fn a_jpeg_decodes_and_shrinks() {
        let out = thumbnail(fixture("marc-26.jpg"), 16).expect("a JPEG decodes");
        assert_eq!(&out[..8], &PNG);
        let (w, h, _) = decode(&out).expect("the thumbnail is a PNG");
        assert!(w <= 16 && h <= 16);
        assert!(squares(vec![fixture("marc-26.jpg")], 8)[0].is_some());
    }

    #[test]
    fn a_gif_decodes() {
        // A 1x1 GIF.
        let gif = [
            0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff,
            0xff, 0xff, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00,
            0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3b,
        ];
        assert_eq!(decode(&gif).map(|(w, h, _)| (w, h)), Some((1, 1)));
    }

    #[test]
    fn a_huge_picture_is_refused_before_it_is_read() {
        // A real header claiming 40000 x 40000: the limit stops it.
        let mut big = TINY.to_vec();
        big[16..20].copy_from_slice(&40_000u32.to_be_bytes());
        big[20..24].copy_from_slice(&40_000u32.to_be_bytes());
        assert!(thumbnail(big, 96).is_none());
    }
}
