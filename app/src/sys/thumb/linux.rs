//! The Linux side of `thumb` (L1).

// L1 stub; L14 logic is ready in `image_impl.rs` (PNG only, image crate), waiting for its Cargo line.
pub fn thumbnail(_bytes: Vec<u8>, _max: u32) -> Option<Vec<u8>> {
    None
}

/// V106-24 Unknown, so every image shows.
// L1 stub: decode PNGs and test every pixel's alpha.
pub fn all_clear(files: Vec<Vec<u8>>) -> Vec<Option<bool>> {
    vec![None; files.len()]
}

/// V108-C10 Nothing to compare, so every badge shows.
// L1 stub: decode and area-average each file to `side` x `side` BGRA.
pub fn squares(files: Vec<Vec<u8>>, _side: u32) -> Vec<Option<Vec<u8>>> {
    vec![None; files.len()]
}
