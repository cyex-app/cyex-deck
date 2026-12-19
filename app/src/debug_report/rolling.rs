//! V116-42 The recording's file: one line per event, appended. Past half the cap the file
//! moves to `<name>.old` (replacing the older one), so both together stay under the cap.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Both files together at most this (bytes).
pub const CAP: u64 = 50 * 1024 * 1024;

pub fn old(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".old");
    path.with_file_name(name)
}

/// Appends `line` (one line, no newline) to `path`, rotating first when it would pass `cap / 2`.
pub fn append(path: &Path, line: &str, cap: u64) -> std::io::Result<()> {
    let half = cap / 2;
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if size > 0 && size + line.len() as u64 + 1 > half {
        fs::rename(path, old(path))?;
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{line}")
}

/// Both files' text, oldest first.
#[cfg(test)]
pub fn read_all(path: &Path) -> String {
    let mut s = fs::read_to_string(old(path)).unwrap_or_default();
    s.push_str(&fs::read_to_string(path).unwrap_or_default());
    s
}

/// Both files' size (bytes).
pub fn size(path: &Path) -> u64 {
    [path.to_path_buf(), old(path)].iter().filter_map(|p| fs::metadata(p).ok()).map(|m| m.len()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_under_the_cap_and_keeps_the_newest() {
        let dir = std::env::temp_dir().join(format!("cyex-rolling-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("diagnostics.jsonl");
        let cap = 1000;
        for i in 0..200 {
            append(&path, &format!("line {i:04} xxxxxxxxxxxxxxxxxx"), cap).unwrap();
            assert!(size(&path) <= cap, "over the cap at {i}");
        }
        let all = read_all(&path);
        assert!(all.ends_with("line 0199 xxxxxxxxxxxxxxxxxx\n"));
        assert!(!all.contains("line 0000"), "the oldest went");
        assert!(old(&path).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
