//! V115-ST1 Daily copies of the files that change (the current month and the side files),
//! 3 days kept. Any delete empties them: a backup must not bring deleted data back.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::files::Paths;

pub const KEEP: usize = 3;

fn days(paths: &Paths) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(paths.backups())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// Copies `files` into `backups\<day>\` once that day, then keeps the newest 3 days.
pub fn daily(paths: &Paths, day: &str, files: &[PathBuf]) -> io::Result<()> {
    let dir = paths.backups().join(day);
    if dir.exists() {
        return Ok(());
    }
    let mut any = false;
    for f in files.iter().filter(|f| f.is_file()) {
        let Some(rel) = paths.rel(f) else { continue };
        let to = dir.join(rel);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(f, &to)?;
        any = true;
    }
    if !any {
        return Ok(());
    }
    let all = days(paths);
    for old in all.iter().take(all.len().saturating_sub(KEEP)) {
        fs::remove_dir_all(old)?;
    }
    Ok(())
}

/// Backup copies of `path`, newest first.
pub fn copies_of(paths: &Paths, path: &Path) -> Vec<PathBuf> {
    let Some(rel) = paths.rel(path) else {
        return Vec::new();
    };
    days(paths).into_iter().rev().map(|d| d.join(rel)).filter(|p| p.is_file()).collect()
}

pub fn empty(paths: &Paths) -> io::Result<()> {
    match fs::remove_dir_all(paths.backups()) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
