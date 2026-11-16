//! The Linux side of `cache` (L1, L13): WebKitGTK's disk cache.

use std::path::{Path, PathBuf};

use super::webkit::candidates;

/// The cache folders for the app's data folder. Uses: `std::env::var_os`.
pub fn cache_dirs(data_dir: &Path) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let xdg = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| home.map(|h| h.join(".cache")));
    candidates(data_dir, xdg.as_deref())
}
