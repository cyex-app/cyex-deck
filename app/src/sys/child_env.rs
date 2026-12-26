//! V118-15 The environment for programs the app starts on Linux (a browser, the file manager, a
//! sound player, the updated app). They get the one the app was started with, without what
//! `main` sets for its web processes and without the AppImage's own folders: a browser started
//! with those looks for its modules in the AppImage, and the updated app took our old switches
//! for the user's.

use std::ffi::{OsStr, OsString};

/// One variable to change for the child: `None` takes it out.
type Change = (OsString, Option<OsString>);

/// V118-107 What the AppImage's start script sets without a folder in it: its light or dark theme
/// would show in a browser or file manager started here.
const SCRIPT_SETS: [&str; 2] = ["GTK_THEME", "GST_REGISTRY_REUSE_PLUGIN_SCANNER"];

/// What to change of `now` (the app's environment) given `start` (the one it was started with).
/// `appdir` is the AppImage's mount: entries under it leave a list, and a variable that held
/// nothing else goes.
fn changes(now: &[(OsString, OsString)], start: &[(OsString, OsString)], appdir: Option<&str>) -> Vec<Change> {
    let appdir = appdir.map(|d| d.trim_end_matches('/')).filter(|d| !d.is_empty());
    let mut out = Vec::new();
    for (key, value) in now {
        let theirs = start.iter().find(|(k, _)| k == key).map(|(_, v)| v);
        let wanted = theirs.and_then(|v| match appdir {
            Some(_) if SCRIPT_SETS.iter().any(|s| key == s) => None,
            Some(dir) => without_dir(v, dir),
            None => Some(v.clone()),
        });
        if wanted.as_ref() != Some(value) {
            out.push((key.clone(), wanted));
        }
    }
    out
}

/// A value without its `:`-separated entries under `dir`; `None` when nothing is left of it.
fn without_dir(value: &OsStr, dir: &str) -> Option<OsString> {
    let Some(text) = value.to_str() else { return Some(value.to_owned()) };
    let inside = |e: &str| e.strip_prefix(dir).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    if !text.split(':').any(inside) {
        return Some(value.to_owned());
    }
    let left: Vec<&str> = text.split(':').filter(|e| !inside(e) && !e.is_empty()).collect();
    (!left.is_empty()).then(|| left.join(":").into())
}

#[cfg(not(windows))]
static START: std::sync::OnceLock<Vec<(OsString, OsString)>> = std::sync::OnceLock::new();

/// Keeps the environment the app was started with. The first line of `main`.
#[cfg(not(windows))]
pub fn remember() {
    let _ = START.set(std::env::vars_os().collect());
}

#[cfg(windows)]
pub fn remember() {}

/// Gives `cmd` the user's environment (see the module's note).
#[cfg(not(windows))]
pub fn restore(cmd: &mut std::process::Command) {
    let Some(start) = START.get() else { return };
    let appdir = start.iter().find(|(k, _)| k == "APPDIR").and_then(|(_, v)| v.to_str());
    let now: Vec<_> = std::env::vars_os().collect();
    for (key, value) in changes(&now, start, appdir) {
        match value {
            Some(v) => cmd.env(key, v),
            None => cmd.env_remove(key),
        };
    }
    // V118-107 Our working folder is inside the AppImage: a browser would keep the mount in use.
    if appdir.is_some()
        && let Some(home) = start.iter().find(|(k, _)| k == "HOME").map(|(_, v)| std::path::Path::new(v)).filter(|h| h.is_dir())
    {
        cmd.current_dir(home);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect()
    }

    fn change(key: &str, value: Option<&str>) -> Change {
        (key.into(), value.map(Into::into))
    }

    #[test]
    fn v118_15_what_the_app_set_stays_out_and_the_users_own_comes_back() {
        let start = env(&[("HOME", "/home/a"), ("GST_PLUGIN_FEATURE_RANK", "vah264dec:300")]);
        let now = env(&[
            ("HOME", "/home/a"),
            ("GST_PLUGIN_FEATURE_RANK", "vah264dec:300,avdec_h264:400"),
            ("WEBKIT_GST_DISABLE_GL_SINK", "1"),
        ]);
        let got = changes(&now, &start, None);
        assert_eq!(got, [change("GST_PLUGIN_FEATURE_RANK", Some("vah264dec:300")), change("WEBKIT_GST_DISABLE_GL_SINK", None)]);
    }

    #[test]
    fn v118_15_the_appimages_folders_leave_the_lists() {
        let start = env(&[
            ("APPDIR", "/tmp/.mount_cyexAB"),
            ("APPIMAGE", "/home/a/cyex.AppImage"),
            ("GTK_PATH", "/tmp/.mount_cyexAB//usr/lib/gtk-3.0"),
            ("GTK_THEME", "Adwaita:light"),
            ("PATH", "/tmp/.mount_cyexAB/usr/bin:/usr/bin:/bin"),
            ("XDG_DATA_DIRS", "/tmp/.mount_cyexAB/usr/share:/usr/share:"),
            ("OTHER", "/tmp/.mount_cyexABC/x"),
        ]);
        let got = changes(&start.clone(), &start, Some("/tmp/.mount_cyexAB/"));
        assert_eq!(
            got,
            [
                change("APPDIR", None),
                change("GTK_PATH", None),
                change("GTK_THEME", None),
                change("PATH", Some("/usr/bin:/bin")),
                change("XDG_DATA_DIRS", Some("/usr/share")),
            ]
        );
    }

    #[test]
    fn v118_15_nothing_changes_without_an_appimage_or_switches() {
        let start = env(&[("PATH", "/usr/bin"), ("EMPTY", ""), ("GTK_THEME", "Mint-Y")]);
        assert!(changes(&start.clone(), &start, None).is_empty());
    }
}
