//! The Linux side of `cache` (L1).

use std::path::{Path, PathBuf};

// L1 stub: WebKitGTK's cache folders (under the XDG cache dir and the data dir).
pub fn cache_dirs(_data_dir: &Path) -> Vec<PathBuf> {
    Vec::new()
}
