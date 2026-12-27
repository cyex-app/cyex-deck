//! V118-81 A kill while saving leaves the temp file of `write_atomic` behind (`<name>.tmp`).
//! At start, old ones go: only the app's own names in its own two folders. A young one may be
//! another running copy's write, so it stays. Plugins and everything else are never looked into.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use cyex_settings::Partition;

/// A save takes moments; anything this old is nobody's.
const OLD: Duration = Duration::from_secs(60 * 60);
/// Folders only the app writes into: every old `.tmp` below them goes.
const CONFIG_FOLDERS: &[&str] = &["settings/backups", "miner", "points", "recordings", "stats"];
const LOCAL_FOLDERS: &[&str] = &["toast-avatars"];
/// As deep as `stats\chat\<account>`.
const DEEP: u8 = 4;

/// Off the start's path.
pub fn start(config: PathBuf, local: PathBuf) {
    std::thread::spawn(move || sweep(&config, &local, SystemTime::now()));
}

fn sweep(config: &Path, local: &Path, now: SystemTime) {
    for p in Partition::ALL {
        drop_old(&config.join("settings").join(format!("{}.tmp", p.key())), now);
    }
    drop_old(&config.join("vod-positions.tmp"), now);
    for name in ["badge-art", "blocked-people", "feed-times", "uploads"] {
        drop_old(&local.join(format!("{name}.tmp")), now);
    }
    for (base, folders) in [(config, CONFIG_FOLDERS), (local, LOCAL_FOLDERS)] {
        for folder in folders {
            walk(&base.join(folder), now, DEEP);
        }
    }
}

/// Links aren't followed: an entry's own type says what it is.
fn walk(dir: &Path, now: SystemTime, deep: u8) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        if kind.is_dir() && deep > 1 {
            walk(&path, now, deep - 1);
        } else if kind.is_file() && path.extension().is_some_and(|x| x == "tmp") {
            drop_old(&path, now);
        }
    }
}

fn drop_old(path: &Path, now: SystemTime) {
    let old = std::fs::symlink_metadata(path)
        .ok()
        .filter(|m| m.is_file())
        .and_then(|m| m.modified().ok())
        .and_then(|at| now.duration_since(at).ok())
        .is_some_and(|age| age > OLD);
    if old {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn v118_81_only_old_temp_files_of_ours_go() {
        let dir = std::env::temp_dir().join(format!("cyex-leftovers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (config, local) = (dir.join("roaming"), dir.join("local"));
        let put = |p: PathBuf| {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, "half").unwrap();
            p
        };
        let ours = [
            put(config.join("settings/chat.tmp")),
            put(config.join("vod-positions.tmp")),
            put(config.join("points/42/7.tmp")),
            put(config.join("stats/chat/42/2026-12.tmp")),
            put(config.join("settings/backups/2026-12-24/general.tmp")),
            put(local.join("blocked-people.tmp")),
            put(local.join("toast-avatars/0a.tmp")),
        ];
        let others = [
            put(config.join("chat.json")),
            put(config.join("settings/mine.tmp")),
            put(config.join("plugins/x/data/chat.tmp")),
            put(config.join("points/42/7.jsonl")),
            put(local.join("chat.tmp")),
            put(local.join("twitch/main/chat.tmp")),
        ];
        sweep(&config, &local, SystemTime::now());
        assert!(ours.iter().chain(&others).all(|p| p.exists()), "young ones may still be written");
        sweep(&config, &local, SystemTime::now() + OLD * 2);
        let left: Vec<_> = ours.iter().filter(|p| p.exists()).collect();
        assert!(left.is_empty(), "{left:?}");
        assert!(others.iter().all(|p| p.exists()), "not ours");
        let _ = fs::remove_dir_all(&dir);
    }
}
