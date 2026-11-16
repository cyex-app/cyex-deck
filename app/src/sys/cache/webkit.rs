//! L13 Where WebKitGTK keeps its disk cache: the paths, tested with Linux-shaped ones.

use std::path::{Path, PathBuf};

/// Folders of WebKitGTK's HTTP cache, in a cache root. UNVERIFIED on a real WebKitGTK: from
/// its source (`WebKitCache` is the network process's disk cache) and wry, which points both
/// the data and the cache base at the data folder it is given.
const CACHE_DIRS: &[&str] = &["WebKitCache", "CacheStorage"];

/// Names the engine may file its own cache under in `$XDG_CACHE_HOME` when no base was set.
const APP_NAMES: &[&str] = &["app.cyex.deck", "cyex-deck"];

/// Every place the cache may be: under the data folder, then under the XDG cache folder.
pub fn candidates(data_dir: &Path, xdg_cache: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = vec![data_dir.to_path_buf()];
    if let Some(xdg) = xdg_cache {
        roots.extend(APP_NAMES.iter().map(|n| xdg.join(n)));
    }
    roots
        .iter()
        .flat_map(|root| CACHE_DIRS.iter().map(move |d| root.join(d)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_folder_first_then_xdg() {
        let dirs = candidates(Path::new("/home/a/.local/share/app.cyex.deck"), Some(Path::new("/home/a/.cache")));
        assert_eq!(dirs[0], Path::new("/home/a/.local/share/app.cyex.deck/WebKitCache"));
        assert!(dirs.contains(&PathBuf::from("/home/a/.cache/app.cyex.deck/WebKitCache")));
        assert!(dirs.contains(&PathBuf::from("/home/a/.cache/cyex-deck/CacheStorage")));
        assert_eq!(dirs.len(), 6);
    }

    #[test]
    fn without_a_cache_home_only_the_data_folder() {
        assert_eq!(candidates(Path::new("/d"), None).len(), 2);
    }

    #[test]
    fn counts_what_is_there() {
        let dir = std::env::temp_dir().join(format!("cyex-test-wkcache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("WebKitCache/Version 17")).unwrap();
        std::fs::write(dir.join("WebKitCache/Version 17/a"), [0u8; 40]).unwrap();
        std::fs::write(dir.join("Cookies"), [0u8; 999]).unwrap();
        let size: u64 = candidates(&dir, None).iter().map(|d| crate::sys::cache::dir_size(d)).sum();
        assert_eq!(size, 40);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
