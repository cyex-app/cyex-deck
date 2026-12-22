//! The Windows side of `cache` (L1): WebView2's folders.

use std::path::{Path, PathBuf};

/// Folders `clear_picture_cache` empties, inside a profile's `Default` folder.
const CACHE_DIRS: &[&str] = &["Cache", "Code Cache"];

/// The cache folders under a WebView2 data folder (the app's own, with or without the
/// `EBWebView` level).
pub fn cache_dirs(data_dir: &Path) -> Vec<PathBuf> {
    [data_dir.join("EBWebView"), data_dir.to_path_buf()]
        .iter()
        .flat_map(|root| CACHE_DIRS.iter().map(move |d| root.join("Default").join(d)))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::sys::cache::picture_cache_size;

    fn put(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0u8; bytes]).unwrap();
    }

    #[test]
    fn counts_the_cache_folders_only() {
        let dir = std::env::temp_dir().join(format!("cyex-test-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        put(&dir.join("EBWebView/Default/Cache/Cache_Data/f_1"), 100);
        put(&dir.join("EBWebView/Default/Cache/index"), 20);
        put(&dir.join("EBWebView/Default/Code Cache/js/a"), 3);
        put(&dir.join("EBWebView/Default/Cookies"), 9_999);
        assert_eq!(picture_cache_size(&dir), 123);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_folder_is_zero() {
        assert_eq!(picture_cache_size(Path::new("Z:/does/not/exist")), 0);
    }
}
