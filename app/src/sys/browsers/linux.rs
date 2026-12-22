//! The Linux side of `browsers` (L1, L12). The logic is in `xdg.rs`.
//!
//! Wayland (and X11 without new dependencies) can't say which window was on top, so the
//! browser started last stands in for it; none found: the caller opens the default one
//! (`xdg-open` through the opener plugin).

use std::fs;
use std::path::{Path, PathBuf};

use super::xdg::{Entry, Proc, launch_for, newest_browser, normalize, parse_cmdline, parse_desktop};
use super::{Launch, is_browser};

/// Where `.desktop` files live; the user's own first, so they win.
fn app_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| home.as_ref().map(|h| h.join(".local/share")));
    let mut dirs: Vec<PathBuf> = data.iter().map(|d| d.join("applications")).collect();
    dirs.extend(home.iter().map(|h| h.join(".local/share/flatpak/exports/share/applications")));
    // L64 The desktop's own list too (`XDG_DATA_DIRS`), and snap's folder even without it:
    // Ubuntu's Firefox and Chromium are snaps.
    let listed = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    dirs.extend(listed.split(':').filter(|d| d.starts_with('/')).map(|d| PathBuf::from(d).join("applications")));
    dirs.extend(
        [
            "/usr/local/share/applications",
            "/usr/share/applications",
            "/var/lib/flatpak/exports/share/applications",
            "/var/lib/snapd/desktop/applications",
        ]
        .map(PathBuf::from),
    );
    let mut seen = Vec::new();
    dirs.retain(|d| {
        let new = !seen.contains(d);
        seen.push(d.clone());
        new
    });
    dirs
}

/// L59 Whether any browser is installed. WSL and bare systems have none, and `gio open` still
/// exits 0 there, so a failed open can't be told from a good one afterwards.
pub fn any_browser() -> bool {
    !installed().is_empty()
}

/// The browsers installed, one per program name. Uses: `std::fs::{read_dir, read_to_string}`.
fn installed() -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for dir in app_dirs() {
        let Ok(files) = fs::read_dir(dir) else { continue };
        let mut files: Vec<_> = files.filter_map(Result::ok).map(|e| e.path()).collect();
        files.sort();
        for path in files.iter().filter(|p| p.extension().is_some_and(|e| e == "desktop")) {
            let Some(entry) = fs::read_to_string(path).ok().as_deref().and_then(parse_desktop) else {
                continue;
            };
            if !entry.stem.is_empty() && !out.iter().any(|e| e.stem == entry.stem) {
                out.push(entry);
            }
        }
    }
    out
}

/// Running processes that look like browsers, with their command line and start time.
/// Uses: `std::fs::read`, `read_to_string`.
fn browsers(installed: &[String]) -> Vec<Proc> {
    crate::sys::processes()
        .into_iter()
        .filter(|(_, _, exe)| is_browser(&normalize(exe), installed))
        .filter_map(|(pid, _, exe)| {
            let dir = Path::new("/proc").join(pid.to_string());
            let stat = fs::read_to_string(dir.join("stat")).ok()?;
            Some(Proc {
                pid,
                exe,
                argv: parse_cmdline(&fs::read(dir.join("cmdline")).ok()?),
                start: super::super::process::start_time(&stat)?,
            })
        })
        .collect()
}

/// The browser (and profile) in use, from the newest running one. Uses: `std::fs::read_link`.
pub fn last_browser() -> Option<Launch> {
    let entries = installed();
    let stems: Vec<String> = entries.iter().map(|e| e.stem.clone()).collect();
    let procs = browsers(&stems);
    let p = newest_browser(&procs, &stems)?;
    let link = fs::read_link(format!("/proc/{}/exe", p.pid)).ok();
    Some(launch_for(p, link.as_deref(), &entries, Path::is_file))
}
