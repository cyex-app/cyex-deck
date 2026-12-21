//! L14 Thumbnail maths on plain pixels, no decoder: sizes, the PNG header, area averaging,
//! the "all clear" test. Same answers as the WIC side (`windows.rs`); tested on Windows too.
//! `image_impl.rs` decodes and encodes around these.

pub const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
/// V106-24 Bigger than this a side counts as visible, unread.
pub const CLEAR_MAX: u32 = 2048;

/// Width and height from a PNG's header; None if it isn't one.
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if !bytes.starts_with(&PNG) || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let side = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let (w, h) = (side(16)?, side(20)?);
    (w > 0 && h > 0).then_some((w, h))
}

/// `w` x `h` scaled to fit a `max` square, never up.
pub fn fit(w: u32, h: u32, max: u32) -> (u32, u32) {
    if w <= max && h <= max {
        return (w, h);
    }
    let scale = f64::from(max) / f64::from(w.max(h));
    (
        ((f64::from(w) * scale).round() as u32).max(1),
        ((f64::from(h) * scale).round() as u32).max(1),
    )
}

/// V106-24 Whether every pixel of a PNG is fully see-through. `decode` gives (w, h, RGBA).
/// Only PNGs; None when it won't decode; a side over `CLEAR_MAX` is visible without reading.
pub fn clear_verdict(bytes: &[u8], decode: impl Fn(&[u8]) -> Option<(u32, u32, Vec<u8>)>) -> Option<bool> {
    let (w, h) = png_size(bytes)?;
    if w > CLEAR_MAX || h > CLEAR_MAX {
        return Some(false);
    }
    let (_, _, rgba) = decode(bytes)?;
    Some(rgba.iter().skip(3).step_by(4).all(|&a| a == 0))
}

/// RGBA `src` (`w` x `h`) averaged down (or, if larger, stretched) to `tw` x `th`: every
/// output pixel is the area-weighted mean of the source it covers, colour weighted by alpha.
pub fn area_scale(src: &[u8], w: u32, h: u32, tw: u32, th: u32) -> Vec<u8> {
    let (w, h, tw, th) = (w as usize, h as usize, tw as usize, th as usize);
    let mut out = vec![0u8; tw * th * 4];
    if src.len() < w * h * 4 || w == 0 || h == 0 {
        return out;
    }
    let span = |n: usize, t: usize, i: usize| {
        let (a, b) = (i as f64 * n as f64 / t as f64, (i + 1) as f64 * n as f64 / t as f64);
        (a, b, a.floor() as usize, (b.ceil() as usize).min(n))
    };
    for ty in 0..th {
        let (y0, y1, ya, yb) = span(h, th, ty);
        for tx in 0..tw {
            let (x0, x1, xa, xb) = span(w, tw, tx);
            let (mut rgb, mut alpha, mut total) = ([0f64; 3], 0f64, 0f64);
            for sy in ya..yb {
                let wy = (sy as f64 + 1.0).min(y1) - (sy as f64).max(y0);
                for sx in xa..xb {
                    let weight = wy * ((sx as f64 + 1.0).min(x1) - (sx as f64).max(x0));
                    let p = &src[(sy * w + sx) * 4..][..4];
                    let a = f64::from(p[3]) / 255.0;
                    for c in 0..3 {
                        rgb[c] += weight * a * f64::from(p[c]);
                    }
                    alpha += weight * a;
                    total += weight;
                }
            }
            let o = &mut out[(ty * tw + tx) * 4..][..4];
            if alpha > 0.0 {
                for c in 0..3 {
                    o[c] = (rgb[c] / alpha).round() as u8;
                }
                o[3] = (alpha / total * 255.0).round() as u8;
            }
        }
    }
    out
}

/// RGBA to BGRA, in place.
pub fn rgba_to_bgra(px: &mut [u8]) {
    for p in px.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn fits_a_square_and_never_scales_up() {
        assert_eq!(fit(1920, 1080, 96), (96, 54));
        assert_eq!(fit(100, 400, 96), (24, 96));
        assert_eq!(fit(50, 20, 96), (50, 20));
        assert_eq!(fit(10_000, 1, 96), (96, 1));
    }

    #[test]
    fn header_sizes() {
        assert_eq!(png_size(&TINY), Some((2, 2)));
        assert!(png_size(&fixture("marc-26.jpg")).is_none());
        assert!(png_size(&[1, 2, 3]).is_none());
        assert!(png_size(&[PNG.as_slice(), &[0; 16]].concat()).is_none());
        for f in ["marc-00.png", "marc-01.png", "marc-13.png", "marc-56.png"] {
            assert!(png_size(&fixture(f)).is_some(), "{f}");
        }
    }

    #[test]
    fn clear_means_every_alpha_zero() {
        let some_alpha = |_: &[u8]| Some((2, 2, vec![9, 9, 9, 0, 9, 9, 9, 0, 9, 9, 9, 0, 9, 9, 9, 1]));
        assert_eq!(clear_verdict(&TINY, some_alpha), Some(false));
        let all_zero = |_: &[u8]| Some((2, 2, [5, 5, 5, 0].repeat(4)));
        assert_eq!(clear_verdict(&TINY, all_zero), Some(true));
        // No alpha channel in the file: the decoder fills 255.
        assert_eq!(clear_verdict(&TINY, |_| Some((2, 2, [0, 0, 0, 255].repeat(4)))), Some(false));
    }

    #[test]
    fn garbage_and_jpegs_are_unknown() {
        let png_garbage = [PNG.as_slice(), &[0; 16]].concat();
        let never = |_: &[u8]| -> Option<(u32, u32, Vec<u8>)> { None };
        assert_eq!(clear_verdict(&[1, 2, 3], never), None);
        assert_eq!(clear_verdict(&png_garbage, never), None);
        assert_eq!(clear_verdict(&fixture("marc-26.jpg"), never), None);
        // A real header the decoder can't read.
        assert_eq!(clear_verdict(&TINY, never), None);
    }

    #[test]
    fn big_pngs_count_as_visible_unread() {
        let mut big = TINY.to_vec();
        big[16..20].copy_from_slice(&3000u32.to_be_bytes());
        assert_eq!(clear_verdict(&big, |_| panic!("not read")), Some(false));
    }

    #[test]
    fn averages_an_area() {
        // 2x2 -> 1x1: two opaque white, two opaque black pixels give grey.
        let px = [255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255];
        assert_eq!(area_scale(&px, 2, 2, 1, 1), [128, 128, 128, 255]);
        // Same size: unchanged.
        assert_eq!(area_scale(&px, 2, 2, 2, 2), px);
        // Stretched: every output pixel a copy of its source.
        let one = [10, 20, 30, 255];
        assert_eq!(area_scale(&one, 1, 1, 2, 2), one.repeat(4));
    }

    #[test]
    fn clear_pixels_dont_bleed_colour() {
        let px = [200, 0, 0, 255, 0, 255, 0, 0];
        assert_eq!(area_scale(&px, 2, 1, 1, 1), [200, 0, 0, 128]);
    }

    #[test]
    fn uneven_ratios_weigh_by_area() {
        // 3x1 -> 2x1: the middle pixel is split between both outputs.
        let px = [0, 0, 0, 255, 90, 90, 90, 255, 180, 180, 180, 255];
        assert_eq!(area_scale(&px, 3, 1, 2, 1), [30, 30, 30, 255, 150, 150, 150, 255]);
    }

    #[test]
    fn short_input_is_blank_not_a_panic() {
        assert_eq!(area_scale(&[1, 2], 4, 4, 2, 2), vec![0; 16]);
    }

    #[test]
    fn bgra_swaps_red_and_blue() {
        let mut px = [1, 2, 3, 4, 5, 6, 7, 8];
        rgba_to_bgra(&mut px);
        assert_eq!(px, [3, 2, 1, 4, 7, 6, 5, 8]);
    }
}
