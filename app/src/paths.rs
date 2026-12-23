//! V102-02 Where the app keeps its files: `%APPDATA%\cyex-deck` (settings, plugins,
//! recordings and the rest) and `%LOCALAPPDATA%\cyex-deck` (the Twitch window's profiles,
//! toast pictures). Both are copied once from the old name's folders.
//!
//! T01 (v1.04 batch 2b) Test runs: `CYEX_DATA_DIR=<full path outside AppData>` puts all of
//! it, and the app windows' WebView2 folder, under that folder instead (`roaming`, `local`,
//! `webview`). Nothing is copied from the old folders then.
//!
//! L2 Linux: settings in `$XDG_CONFIG_HOME/cyex-deck` (default `~/.config`), the rest in
//! `$XDG_DATA_HOME/cyex-deck` (default `~/.local/share`). The webview's own data stays where
//! Tauri puts it (`$XDG_DATA_HOME/app.cyex.deck`); `$XDG_CACHE_HOME` is only kept out of test
//! folders. The old-name copy is Windows only: the old app never ran here.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::OnceLock;

use cyex_core::app::{OLD_SLUG, SLUG};
use cyex_settings::migrate::{self, Copied};
use crate::platform::Os;
use tauri::{AppHandle, Manager};

/// T01 The test switch.
pub const DATA_DIR_VAR: &str = "CYEX_DATA_DIR";

/// The folders this run uses, picked once on start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    /// `%APPDATA%\cyex-deck`, or `<test>\roaming`.
    pub config: PathBuf,
    /// `%LOCALAPPDATA%\cyex-deck`, or `<test>\local`.
    pub local: PathBuf,
    /// A test run's WebView2 folder for the app's own windows (`<test>\webview`); `None`
    /// leaves it to Tauri (`%LOCALAPPDATA%\app.cyex.deck`).
    pub webview: Option<PathBuf>,
}

impl Dirs {
    pub fn is_test(&self) -> bool {
        self.webview.is_some()
    }
}

static DIRS: OnceLock<Dirs> = OnceLock::new();

/// The system's own base folders, and the ones a test folder must stay out of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bases {
    /// `%APPDATA%` / `$XDG_CONFIG_HOME`.
    pub roaming: PathBuf,
    /// `%LOCALAPPDATA%` / `$XDG_DATA_HOME`.
    pub local: PathBuf,
    /// Folders a test folder may not sit in or above (T01, L2).
    pub guard: Vec<PathBuf>,
}

impl Bases {
    /// Windows: the two folders and their `AppData` parent.
    #[cfg(any(windows, test))]
    pub fn windows(roaming: &Path, local: &Path) -> Bases {
        let guard = [Some(roaming), Some(local), roaming.parent(), local.parent()]
            .into_iter()
            .flatten()
            .map(Path::to_path_buf)
            .collect();
        Bases { roaming: roaming.to_path_buf(), local: local.to_path_buf(), guard }
    }

    /// L2 Linux, from the XDG variables as they were read (`None` = unset) and `$HOME`. A
    /// relative value counts as unset (the XDG rule). The cache folder is only guarded.
    #[cfg(any(not(windows), test))]
    pub fn linux(
        config: Option<&OsStr>,
        data: Option<&OsStr>,
        cache: Option<&OsStr>,
        home: Option<&OsStr>,
    ) -> Result<Bases, String> {
        let pick = |var: Option<&OsStr>, tail: &[&str]| -> Result<PathBuf, String> {
            if let Some(v) = var.filter(|v| !v.is_empty()).map(PathBuf::from)
                && is_full(&v, Os::Linux)
            {
                return Ok(v);
            }
            match home.filter(|h| !h.is_empty()).map(PathBuf::from) {
                Some(h) if is_full(&h, Os::Linux) => Ok(tail.iter().fold(h, |p, c| p.join(c))),
                _ => Err("The home folder isn’t set.".to_owned()),
            }
        };
        let roaming = pick(config, &[".config"])?;
        let local = pick(data, &[".local", "share"])?;
        // L39 The cache folder is only a guard: without it (no HOME, no XDG_CACHE_HOME) the app still starts.
        let mut guard = vec![roaming.clone(), local.clone()];
        guard.extend(pick(cache, &[".cache"]).ok());
        Ok(Bases { guard, roaming, local })
    }
}

/// A full path for `os`: `/home/me` counts on Linux even where the host is Windows (tests).
fn is_full(path: &Path, os: Os) -> bool {
    match os {
        Os::Windows => path.is_absolute(),
        Os::Linux => path.has_root(),
    }
}

/// T01 Picks the folders. A test folder must be a full path and must not sit inside any of
/// the real ones (`Bases::guard`): Claude's packaged shells see a merged `AppData` that
/// writes through to the real files (DECISIONS, v1.04 batch 3).
pub fn choose(var: Option<&OsStr>, bases: &Bases, os: Os) -> Result<Dirs, String> {
    let Some(var) = var.filter(|v| !v.is_empty()) else {
        return Ok(Dirs {
            config: bases.roaming.join(SLUG),
            local: bases.local.join(SLUG),
            webview: None,
        });
    };
    let dir = PathBuf::from(var);
    let plain = dir
        .components()
        .all(|c| !matches!(c, Component::ParentDir | Component::CurDir));
    if !is_full(&dir, os) || !plain {
        return Err(format!(
            "{DATA_DIR_VAR} needs a full path without `.` or `..`: {}",
            dir.display()
        ));
    }
    if bases.guard.iter().any(|base| inside(&dir, base)) {
        let what = match os {
            Os::Windows => "AppData",
            Os::Linux => "the real data folders",
        };
        return Err(format!("{DATA_DIR_VAR} must be outside {what}: {}", dir.display()));
    }
    Ok(Dirs {
        config: dir.join("roaming"),
        local: dir.join("local"),
        webview: Some(dir.join("webview")),
    })
}

/// `path` is `base` or below it, ignoring case and a `\\?\` prefix (Windows paths).
fn inside(path: &Path, base: &Path) -> bool {
    let parts = |p: &Path| -> Vec<String> {
        p.components()
            .filter(|c| !matches!(c, Component::CurDir))
            .map(|c| match c {
                Component::Prefix(p) => match p.kind() {
                    Prefix::Disk(d) | Prefix::VerbatimDisk(d) => {
                        format!("{}:", d.to_ascii_lowercase() as char)
                    }
                    _ => p.as_os_str().to_string_lossy().to_lowercase(),
                },
                c => c.as_os_str().to_string_lossy().to_lowercase(),
            })
            .collect()
    };
    let (path, base) = (parts(path), parts(base));
    !base.is_empty() && path.len() >= base.len() && path[..base.len()] == base[..]
}

/// T01 Runs first on start: reads the switch once. An unusable test folder stops the app
/// rather than falling back to the real folders; so does a folder it can't make.
pub fn init(app: &AppHandle) -> &'static Dirs {
    let dirs = DIRS.get_or_init(|| pick(app).unwrap_or_else(|e| fail(None, &e)));
    if let Some(webview) = &dirs.webview {
        // V110-F82 A long data path starts the process but WebView2 never opens a window.
        if cfg!(windows) && webview_path_too_long(webview) {
            fail(Some(&dirs.config), "That folder’s path is too long.");
        }
        eprintln!(
            "paths: test data folder: settings {}, local {}, webview {}",
            dirs.config.display(),
            dirs.local.display(),
            webview.display()
        );
        for d in [&dirs.config, &dirs.local, webview] {
            if let Err(e) = std::fs::create_dir_all(d) {
                fail(Some(d), &why(d, &e));
            }
        }
    }
    dirs
}

/// V110-F82 WebView2 puts its own folders (and long cache file names) below this one; a
/// 218-character data path worked, 293 never showed a window.
const WEBVIEW_PATH_MAX: usize = 240;

fn webview_path_too_long(webview: &Path) -> bool {
    webview.as_os_str().len() > WEBVIEW_PATH_MAX
}

/// The text of the start-up error box.
pub fn folder_message(path: Option<&Path>, reason: &str) -> String {
    let mut chars = reason.trim().chars();
    let reason: String = chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default();
    match path {
        Some(p) => format!(
            "cyex deck can’t open its settings folder:\n{}\n\n{reason}",
            p.display()
        ),
        None => format!("cyex deck can’t open its settings folder.\n\n{reason}"),
    }
}

/// Why `path` can't be made or opened, in plain words.
pub fn why(path: &Path, err: &std::io::Error) -> String {
    if let Some(file) = path.ancestors().find(|p| p.is_file()) {
        return format!("A file is in the way: {}", file.display());
    }
    match err.kind() {
        // V110-F82 Windows answers a make-folder in a read-only one with "already exists".
        std::io::ErrorKind::PermissionDenied
        | std::io::ErrorKind::ReadOnlyFilesystem
        | std::io::ErrorKind::AlreadyExists => "No permission to write there.".into(),
        _ => os_text(&err.to_string()),
    }
}

/// The OS text without its ` (os error 3)` tail.
fn os_text(text: &str) -> String {
    let text = match text.rfind(" (os error ") {
        Some(i) if text.ends_with(')') => &text[..i],
        _ => text,
    };
    text.trim().to_string()
}

/// V107-N9b Opens `dir` in Explorer, making it first. One text for every "Open folder".
pub fn open_folder(app: &AppHandle, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| why(dir, &e))?;
    crate::sys::browsers::open_path(app, &dir.to_string_lossy())
        .map_err(|e| {
            eprintln!("paths: couldn't open {}: {e}", dir.display());
            "Couldn’t open the folder.".to_owned()
        })
}

/// Shows the start-up error box, then quits with exit code 2.
pub fn fail(path: Option<&Path>, reason: &str) -> ! {
    let text = folder_message(path, reason);
    eprintln!("paths: {}", text.replace('\n', " "));
    crate::sys::fatal::show("cyex deck", &text);
    std::process::exit(2);
}

fn pick(app: &AppHandle) -> Result<Dirs, String> {
    choose(std::env::var_os(DATA_DIR_VAR).as_deref(), &bases(app)?, os())
}

/// V116-42 The folders from the environment alone, for `cyex-deck --report` (no Tauri).
pub fn env_dirs() -> Result<Dirs, String> {
    #[cfg(windows)]
    let bases = {
        let var = |k: &str| std::env::var_os(k).map(PathBuf::from).ok_or_else(|| format!("{k} isn’t set."));
        Bases::windows(&var("APPDATA")?, &var("LOCALAPPDATA")?)
    };
    #[cfg(not(windows))]
    let bases = {
        let var = |k: &str| std::env::var_os(k);
        Bases::linux(
            var("XDG_CONFIG_HOME").as_deref(),
            var("XDG_DATA_HOME").as_deref(),
            var("XDG_CACHE_HOME").as_deref(),
            var("HOME").as_deref(),
        )?
    };
    choose(std::env::var_os(DATA_DIR_VAR).as_deref(), &bases, os())
}

const fn os() -> Os {
    if cfg!(windows) { Os::Windows } else { Os::Linux }
}

#[cfg(windows)]
fn bases(app: &AppHandle) -> Result<Bases, String> {
    let path = app.path();
    let roaming = path.config_dir().map_err(|e| e.to_string())?;
    let local = path.local_data_dir().map_err(|e| e.to_string())?;
    Ok(Bases::windows(&roaming, &local))
}

#[cfg(not(windows))]
fn bases(_app: &AppHandle) -> Result<Bases, String> {
    let var = |k: &str| std::env::var_os(k);
    Bases::linux(
        var("XDG_CONFIG_HOME").as_deref(),
        var("XDG_DATA_HOME").as_deref(),
        var("XDG_CACHE_HOME").as_deref(),
        var("HOME").as_deref(),
    )
}

fn dirs(app: &AppHandle) -> tauri::Result<&'static Dirs> {
    if let Some(d) = DIRS.get() {
        return Ok(d);
    }
    let picked = pick(app).map_err(|_| tauri::Error::UnknownPath)?;
    Ok(DIRS.get_or_init(|| picked))
}

/// The folders of this run where no `AppHandle` is at hand. `None` before `init`.
pub fn current() -> Option<&'static Dirs> {
    DIRS.get()
}

/// The app windows' WebView2 folder in a test run.
pub fn webview(app: &AppHandle) -> Option<PathBuf> {
    dirs(app).ok()?.webview.clone()
}

/// Browser caches in the Twitch window's profiles: they refill on their own, so they
/// aren't copied. Sign-ins and cookies are.
const CACHES: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "GraphiteDawnCache",
    "GrShaderCache",
    "ShaderCache",
    "Crashpad",
];

/// `%APPDATA%\cyex-deck` (L2 Linux: `$XDG_CONFIG_HOME/cyex-deck`; T01: `<test>\roaming`).
pub fn config(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(dirs(app)?.config.clone())
}

/// `%LOCALAPPDATA%\cyex-deck` (L2 Linux: `$XDG_DATA_HOME/cyex-deck`; T01: `<test>\local`).
pub fn local(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(dirs(app)?.local.clone())
}

/// L2 Chatterino's settings folder under the system's data folder (`%APPDATA%`,
/// `$XDG_DATA_HOME`), where it keeps them on each system.
pub fn chatterino_settings(app: &AppHandle) -> Option<PathBuf> {
    let data = app.path().data_dir().ok()?;
    Some(chatterino_under(&data, os()))
}

fn chatterino_under(data: &Path, os: Os) -> PathBuf {
    let name = match os {
        Os::Windows => "Chatterino2",
        Os::Linux => "chatterino",
    };
    data.join(name).join("Settings")
}

/// Runs first on every start; does something only on the first start under the new name.
/// The main window's own browser storage (Tauri's folder named after the bundle id) isn't
/// copied: it's mostly cache and holds only the theme it starts with and the emote menu's
/// last page, which come back on their own. T01 Never in a test run.
pub fn migrate(app: &AppHandle) {
    // L2 The old name never ran on Linux.
    if !cfg!(windows) || dirs(app).is_ok_and(Dirs::is_test) {
        return;
    }
    let path = app.path();
    for (base, skip) in [(path.config_dir(), &[][..]), (path.local_data_dir(), CACHES)] {
        let Ok(base) = base else { continue };
        match migrate::copy_once(&base.join(OLD_SLUG), &base.join(SLUG), skip) {
            Ok(Copied::Yes) => eprintln!("paths: copied {} from the old folder", base.join(SLUG).display()),
            Ok(_) => {}
            Err(e) => eprintln!(
                "paths: couldn't copy the old folder into {}: {e}",
                base.join(SLUG).display()
            ),
        }
    }
}

/// Runs on every start, after `migrate` (which may have just copied it): deletes
/// `%APPDATA%\cyex-deck\.env`, unused since the client ID is built in (V103-01). Only that
/// file; `%APPDATA%\cyex-viewer` is never touched.
pub fn remove_old_env(app: &AppHandle) {
    let Ok(dir) = config(app) else { return };
    match migrate::remove_old_env(&dir) {
        Ok(true) => eprintln!("paths: deleted the old .env"),
        Ok(false) => {}
        Err(e) => eprintln!("paths: couldn't delete the old .env: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bases() -> Bases {
        Bases::windows(
            Path::new(r"C:\Users\me\AppData\Roaming"),
            Path::new(r"C:\Users\me\AppData\Local"),
        )
    }

    #[cfg(windows)]
    fn win(var: &str) -> Result<Dirs, String> {
        choose(Some(OsStr::new(var)), &bases(), Os::Windows)
    }

    #[test]
    fn unset_or_empty_keeps_the_normal_folders() {
        let b = bases();
        for var in [None, Some(OsStr::new(""))] {
            let d = choose(var, &b, Os::Windows).unwrap();
            assert_eq!(d.config, b.roaming.join("cyex-deck"));
            assert_eq!(d.local, b.local.join("cyex-deck"));
            assert!(!d.is_test());
        }
    }

    // `C:\` paths are full paths only on a Windows host.
    #[cfg(windows)]
    #[test]
    fn a_test_folder_takes_everything() {
        let d = win(r"A:\repo\target\test-data").unwrap();
        assert_eq!(d.config, PathBuf::from(r"A:\repo\target\test-data\roaming"));
        assert_eq!(d.local, PathBuf::from(r"A:\repo\target\test-data\local"));
        assert_eq!(
            d.webview,
            Some(PathBuf::from(r"A:\repo\target\test-data\webview"))
        );
        // Forward slashes are fine.
        assert!(win("A:/repo/target/test-data").unwrap().is_test());
    }

    // `C:\` paths are full paths only on a Windows host.
    #[cfg(windows)]
    #[test]
    fn appdata_and_odd_paths_are_refused() {
        for bad in [
            r"C:\Users\me\AppData\Roaming\cyex-deck",
            r"c:\users\ME\appdata\local\Packages\x",
            r"C:\Users\me\AppData\LocalLow\x",
            r"C:\Users\me\AppData",
            r"\\?\C:\Users\me\AppData\Roaming\x",
            r"target\test-data",
            r"A:\repo\..\Users\me",
        ] {
            assert!(win(bad).is_err(), "{bad}");
        }
        // A sibling whose name only starts the same is fine.
        assert!(win(r"C:\Users\me\AppDataTest").is_ok());
    }

    fn linux_bases() -> Bases {
        Bases::linux(None, None, None, Some(OsStr::new("/home/me"))).unwrap()
    }

    #[test]
    fn l2_linux_folders_follow_xdg() {
        let b = linux_bases();
        assert_eq!(b.roaming, PathBuf::from("/home/me/.config"));
        assert_eq!(b.local, PathBuf::from("/home/me/.local/share"));
        let d = choose(None, &b, Os::Linux).unwrap();
        assert_eq!(d.config, PathBuf::from("/home/me/.config/cyex-deck"));
        assert_eq!(d.local, PathBuf::from("/home/me/.local/share/cyex-deck"));
        // Set variables win; relative or empty ones count as unset.
        let b = Bases::linux(
            Some(OsStr::new("/cfg")),
            Some(OsStr::new("relative/data")),
            Some(OsStr::new("")),
            Some(OsStr::new("/home/me")),
        )
        .unwrap();
        assert_eq!(b.roaming, PathBuf::from("/cfg"));
        assert_eq!(b.local, PathBuf::from("/home/me/.local/share"));
        assert!(b.guard.contains(&PathBuf::from("/home/me/.cache")));
        // Without a home the variables have to cover everything.
        assert!(Bases::linux(None, None, None, None).is_err());
        let all = [OsStr::new("/c"), OsStr::new("/d"), OsStr::new("/k")];
        assert!(Bases::linux(Some(all[0]), Some(all[1]), Some(all[2]), None).is_ok());
        // L39 No cache folder at all is fine; a colon in a path is too.
        let b = Bases::linux(Some(all[0]), Some(all[1]), None, None).unwrap();
        assert_eq!(b.guard, vec![PathBuf::from("/c"), PathBuf::from("/d")]);
        let b = Bases::linux(Some(OsStr::new("/srv/a:b")), None, None, Some(OsStr::new("/home/me"))).unwrap();
        assert_eq!(b.roaming, PathBuf::from("/srv/a:b"));
        assert!(choose(Some(OsStr::new("/work/t:1")), &linux_bases(), Os::Linux).is_ok());
    }

    #[test]
    fn l2_linux_test_folders_follow_the_same_rules() {
        let b = linux_bases();
        let lin = |v: &str| choose(Some(OsStr::new(v)), &b, Os::Linux);
        let d = lin("/work/repo/target/test-data").unwrap();
        assert_eq!(d.config, PathBuf::from("/work/repo/target/test-data/roaming"));
        assert_eq!(d.webview, Some(PathBuf::from("/work/repo/target/test-data/webview")));
        for bad in [
            "/home/me/.config/cyex-deck",
            "/home/me/.local/share",
            "/home/me/.cache/x",
            "target/test-data",
            "/work/../home/me",
        ] {
            assert!(lin(bad).is_err(), "{bad}");
        }
        assert!(lin("/home/me/.config").unwrap_err().contains("real data folders"));
        // A sibling is fine, and so is a folder in the home folder outside the real ones.
        assert!(lin("/home/me/.configs").is_ok());
        assert!(lin("/home/me/test").is_ok());
    }

    #[test]
    fn l2_chatterino_has_a_folder_per_system() {
        assert_eq!(
            chatterino_under(Path::new("/home/me/.local/share"), Os::Linux),
            PathBuf::from("/home/me/.local/share/chatterino/Settings")
        );
        // A Linux host joins with `/`.
        #[cfg(windows)]
        assert_eq!(
            chatterino_under(Path::new(r"C:\Users\me\AppData\Roaming"), Os::Windows),
            PathBuf::from(r"C:\Users\me\AppData\Roaming\Chatterino2\Settings")
        );
    }

    #[test]
    fn the_error_box_reads_plainly() {
        let p = Path::new(r"A:\data\roaming");
        assert_eq!(
            folder_message(Some(p), r"A file is in the way: A:\data"),
            "cyex deck can’t open its settings folder:\nA:\\data\\roaming\n\nA file is in the way: A:\\data"
        );
        assert_eq!(
            folder_message(None, " settings aren't valid"),
            "cyex deck can’t open its settings folder.\n\nSettings aren't valid"
        );
    }

    #[test]
    fn os_error_numbers_are_dropped() {
        assert_eq!(
            os_text("The system cannot find the path specified. (os error 3)"),
            "The system cannot find the path specified."
        );
        assert_eq!(os_text("odd (text)"), "odd (text)");
    }

    #[test]
    fn a_file_in_the_way_is_named() {
        let file = std::env::temp_dir().join(format!("cyex-paths-test-{}", std::process::id()));
        std::fs::write(&file, b"").unwrap();
        let dir = file.join("roaming");
        let err = std::fs::create_dir_all(&dir).unwrap_err();
        let text = why(&dir, &err);
        let _ = std::fs::remove_file(&file);
        assert_eq!(text, format!("A file is in the way: {}", file.display()));
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert_eq!(
            why(Path::new(r"Q:\nowhere\x"), &denied),
            "No permission to write there."
        );
    }

    /// V110-F82 Windows reports a make-folder in a read-only folder as "already exists".
    #[cfg(windows)]
    #[test]
    fn v110_f82_a_read_only_folder_gets_the_short_line() {
        let err = std::io::Error::from_raw_os_error(183);
        assert_eq!(why(Path::new(r"Q:\nowhere\x"), &err), "No permission to write there.");
    }

    /// L36 Linux says EACCES (13) or EROFS (30).
    #[cfg(not(windows))]
    #[test]
    fn l36_a_read_only_folder_gets_the_short_line() {
        for code in [13, 30] {
            let err = std::io::Error::from_raw_os_error(code);
            assert_eq!(why(Path::new("/nowhere/x"), &err), "No permission to write there.", "{code}");
        }
    }

    #[test]
    fn v110_f82_a_long_data_path_is_caught() {
        assert!(!webview_path_too_long(Path::new(&format!(r"C:\{}\webview", "a".repeat(200)))));
        assert!(webview_path_too_long(Path::new(&format!(r"C:\{}\webview", "a".repeat(250)))));
    }
}
