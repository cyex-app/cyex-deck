//! V1052-02 How much disk the picture cache (the web engine's HTTP cache) takes.

use std::fs;
use std::path::Path;

#[cfg(any(target_os = "linux", test))]
mod webkit;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

/// Bytes in the engine's cache folders under the app's data folder. Missing folders count as 0.
pub fn picture_cache_size(data_dir: &Path) -> u64 {
    imp::cache_dirs(data_dir).iter().map(|dir| dir_size(dir)).sum()
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else { return 0 };
    entries
        .filter_map(Result::ok)
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}
