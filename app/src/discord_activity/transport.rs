//! V116-10 Where the Discord client listens. Windows: the named pipes `\\.\pipe\discord-ipc-0`
//! to `-9`. Unix: sockets `discord-ipc-0` to `-9` under `$XDG_RUNTIME_DIR` (then `$TMPDIR`,
//! `$TMP`, `$TEMP`, `/tmp`), also in the Flatpak (`app/com.discordapp.Discord/`) and Snap
//! (`snap.discord/`) folders under each.
//!
//! Linux: built and tested against a fake Discord on a real Unix socket (`unix_tests.rs`:
//! plain, Flatpak and Snap folders, a stale socket skipped, a Discord that quits). Not yet
//! checked against a real Discord (deb, Flatpak, Snap). A connect has no timeout of its own: a
//! Unix socket refuses at once when nobody listens; only a Discord whose accept queue is full
//! could hold it.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// A connected pipe or socket.
pub trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

/// The places to try, in order, and how to open one.
pub trait Endpoints: Send + Sync {
    fn paths(&self) -> Vec<PathBuf>;
    fn open(&self, path: &Path) -> io::Result<Box<dyn Stream>>;
}

const SLOTS: u8 = 10;

#[cfg(windows)]
pub struct System;

#[cfg(windows)]
impl Endpoints for System {
    fn paths(&self) -> Vec<PathBuf> {
        (0..SLOTS)
            .map(|n| PathBuf::from(format!(r"\\.\pipe\discord-ipc-{n}")))
            .collect()
    }

    fn open(&self, path: &Path) -> io::Result<Box<dyn Stream>> {
        let f = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
        Ok(Box::new(f))
    }
}

#[cfg(unix)]
pub struct System;

#[cfg(unix)]
impl Endpoints for System {
    fn paths(&self) -> Vec<PathBuf> {
        unix_paths(|k| std::env::var_os(k).map(PathBuf::from))
    }

    fn open(&self, path: &Path) -> io::Result<Box<dyn Stream>> {
        let s = std::os::unix::net::UnixStream::connect(path)?;
        Ok(Box::new(s))
    }
}

/// Folders under a base where Discord builds put their socket: the plain one, Flatpak, Snap.
const UNIX_SUBDIRS: [&str; 3] = ["", "app/com.discordapp.Discord", "snap.discord"];

/// Every socket path to try, from the environment `var` gives. Bases without a value are
/// skipped; the same base twice is tried once.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn unix_paths(var: impl Fn(&str) -> Option<PathBuf>) -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = Vec::new();
    for k in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Some(b) = var(k).filter(|b| !b.as_os_str().is_empty()) {
            bases.push(b);
        }
    }
    bases.push(PathBuf::from("/tmp"));
    let mut seen: Vec<PathBuf> = Vec::new();
    bases.retain(|b| {
        let keep = !seen.contains(b);
        seen.push(b.clone());
        keep
    });
    let mut out = Vec::new();
    for b in &bases {
        for sub in UNIX_SUBDIRS {
            let dir = if sub.is_empty() { b.clone() } else { b.join(sub) };
            out.extend((0..SLOTS).map(|n| dir.join(format!("discord-ipc-{n}"))));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_paths_cover_plain_flatpak_and_snap_under_each_base() {
        let env = |k: &str| match k {
            "XDG_RUNTIME_DIR" => Some(PathBuf::from("/run/user/1000")),
            "TMPDIR" => Some(PathBuf::from("/tmp")),
            "TMP" => Some(PathBuf::new()),
            _ => None,
        };
        let p = unix_paths(env);
        // Two bases (/tmp once), three folders, ten slots.
        assert_eq!(p.len(), 2 * 3 * 10);
        assert_eq!(p[0], Path::new("/run/user/1000").join("discord-ipc-0"));
        assert!(
            p.contains(
                &Path::new("/run/user/1000")
                    .join("app/com.discordapp.Discord")
                    .join("discord-ipc-0")
            )
        );
        assert!(
            p.contains(
                &Path::new("/run/user/1000")
                    .join("snap.discord")
                    .join("discord-ipc-9")
            )
        );
        assert_eq!(p[30], Path::new("/tmp").join("discord-ipc-0"));
    }

    #[test]
    fn unix_paths_fall_back_to_tmp() {
        let p = unix_paths(|_| None);
        assert_eq!(p.len(), 30);
        assert_eq!(p[0], Path::new("/tmp").join("discord-ipc-0"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_tries_ten_pipes() {
        let p = System.paths();
        assert_eq!(p.len(), 10);
        assert_eq!(p[0], PathBuf::from(r"\\.\pipe\discord-ipc-0"));
    }
}
