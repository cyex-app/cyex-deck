//! L30 Which release asset updates which system, and whether this run can install it.
//! Windows: `cyex-deck_<v>_x64-setup.exe`. Linux: `cyex-deck_<v>_amd64.AppImage`, installed
//! only when the app itself runs from an AppImage (a `.deb` can't be replaced without root).
//! Pure: the callers pass the OS name and the environment value.

use std::path::{Path, PathBuf};

use cyex_core::version;
use cyex_twitch::github::{Download, Update};

/// The name that ends an update file for `os` (`std::env::consts::OS`).
pub fn suffix(os: &str) -> Option<&'static str> {
    match os {
        "windows" => Some("_x64-setup.exe"),
        "linux" => Some("_amd64.AppImage"),
        _ => None,
    }
}

/// `name` is `cyex-deck_<version>` + the suffix of `os`, for exactly `want`.
pub fn name_matches(os: &str, name: &str, want: &version::Version) -> bool {
    let Some(end) = suffix(os) else {
        return false;
    };
    name.strip_prefix("cyex-deck_")
        .and_then(|n| n.strip_suffix(end))
        .and_then(version::parse)
        .as_ref()
        == Some(want)
}

/// `$APPIMAGE` when it's an absolute path to a `.AppImage` file name, else None.
pub fn appimage_from_env(value: Option<&str>) -> Option<PathBuf> {
    let path = Path::new(value?);
    let name = path.file_name()?.to_str()?;
    (path.is_absolute() && name.len() > ".AppImage".len() && name.ends_with(".AppImage")).then(|| path.to_path_buf())
}

/// The running AppImage (Linux only; elsewhere None).
pub fn running_appimage() -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        // L39 The real file, so a symlinked AppImage is replaced where it lives, not the link.
        appimage_from_env(std::env::var("APPIMAGE").ok().as_deref()).map(|p| p.canonicalize().unwrap_or(p))
    } else {
        None
    }
}

/// L156 Set by the Nix package's wrapper: the store owns the files, so the app never replaces itself.
pub const NO_SELF_UPDATE: &str = "CYEX_NO_SELF_UPDATE";

/// L156 Whether a package manager owns this install (Nix), so updates come through it: checks
/// still say a version is out, but nothing is downloaded or offered. Linux only: `env` (the
/// value of `NO_SELF_UPDATE`) set to anything but empty or `0`, or else `exe` under
/// `/nix/store/` (a store path run without the wrapper).
pub fn managed(os: &str, env: Option<&str>, exe: Option<&Path>) -> bool {
    if os != "linux" {
        return false;
    }
    match env.map(str::trim) {
        Some("" | "0") | None => exe.is_some_and(|p| p.starts_with("/nix/store/")),
        Some(_) => true,
    }
}

/// L156 `managed` for this run (read once).
pub fn system_managed() -> bool {
    static MANAGED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *MANAGED.get_or_init(|| {
        let env = std::env::var(NO_SELF_UPDATE).ok();
        let exe = std::env::current_exe().ok();
        managed(std::env::consts::OS, env.as_deref(), exe.as_deref())
    })
}

/// The partial file next to the AppImage: the rename over it stays on one file system.
pub fn partial_path(appimage: &Path) -> PathBuf {
    appimage.with_file_name(".cyex-deck-update.part")
}

/// Fits the release the generic picker found (it knows the Windows installer) to `os`. Windows
/// and anything unknown come back untouched. Linux takes the AppImage and its `.sha256` and
/// `.sig` from the release's own asset list; `can_install` is false unless `appimage` (a
/// `.deb` install opens the release page instead).
pub fn adapt(body: &[u8], mut update: Update, os: &str, appimage: bool) -> Update {
    if os != "linux" {
        return update;
    }
    let found = version::parse(&update.version).and_then(|v| linux_assets(body, &v));
    let (installer, sha256_url, sig_url) = match found {
        Some((i, h, s)) => (Some(i), h, s),
        None => (None, None, None),
    };
    update.can_install = appimage && installer.is_some() && sha256_url.is_some();
    update.installer = installer;
    update.sha256_url = sha256_url;
    update.sig_url = sig_url;
    update
}

type Found = (Download, Option<String>, Option<String>);

fn linux_assets(body: &[u8], v: &version::Version) -> Option<Found> {
    let releases: serde_json::Value = serde_json::from_slice(body).ok()?;
    let release = releases.as_array()?.iter().find(|r| {
        r["draft"] != true && r["tag_name"].as_str().and_then(version::parse).as_ref() == Some(v)
    })?;
    let assets = release["assets"].as_array()?;
    let url_of = |name: &str| {
        assets
            .iter()
            .find(|a| a["name"].as_str() == Some(name))
            .and_then(|a| a["browser_download_url"].as_str())
            .map(str::to_owned)
    };
    let a = assets.iter().find(|a| a["name"].as_str().is_some_and(|n| name_matches("linux", n, v)))?;
    let name = a["name"].as_str()?.to_owned();
    let download = Download {
        url: url_of(&name)?,
        size: a["size"].as_u64().unwrap_or(0),
        name: name.clone(),
    };
    Some((download, url_of(&format!("{name}.sha256")), url_of(&format!("{name}.sig"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = r#"[{"tag_name":"v0.1.10","html_url":"https://github.com/x","draft":false,"prerelease":false,
        "assets":[{"name":"cyex-deck_0.1.10_x64-setup.exe","browser_download_url":"https://x/w","size":5},
                  {"name":"cyex-deck_0.1.10_amd64.AppImage","browser_download_url":"https://x/a","size":9},
                  {"name":"cyex-deck_0.1.10_amd64.AppImage.sha256","browser_download_url":"https://x/a.sha","size":1},
                  {"name":"cyex-deck_0.1.10_amd64.AppImage.sig","browser_download_url":"https://x/a.sig","size":1}]}]"#;

    fn update() -> Update {
        let cur = version::parse("0.1.9").unwrap();
        cyex_twitch::github::pick(BODY.as_bytes(), &cur, true, None).unwrap().unwrap()
    }

    #[test]
    fn names_per_system() {
        let v = version::parse("0.1.10").unwrap();
        assert!(name_matches("windows", "cyex-deck_0.1.10_x64-setup.exe", &v));
        assert!(name_matches("linux", "cyex-deck_0.1.10_amd64.AppImage", &v));
        assert!(!name_matches("linux", "cyex-deck_0.1.10_x64-setup.exe", &v));
        assert!(!name_matches("windows", "cyex-deck_0.1.10_amd64.AppImage", &v));
        assert!(!name_matches("linux", "cyex-deck_0.1.9_amd64.AppImage", &v));
        assert!(!name_matches("linux", "other_0.1.10_amd64.AppImage", &v));
        assert!(!name_matches("macos", "cyex-deck_0.1.10_amd64.AppImage", &v));
    }

    #[test]
    fn appimage_env() {
        let ok = if cfg!(windows) { "C:\\u\\cyex.AppImage" } else { "/home/u/cyex.AppImage" };
        assert_eq!(appimage_from_env(Some(ok)), Some(PathBuf::from(ok)));
        for bad in [None, Some(""), Some("cyex.AppImage"), Some("/home/u/cyex"), Some("/home/u/.AppImage")] {
            assert!(appimage_from_env(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn partial_sits_next_to_the_appimage() {
        let p = partial_path(Path::new("/opt/a/cyex.AppImage"));
        assert_eq!(p.file_name().unwrap(), ".cyex-deck-update.part");
        assert_eq!(p.parent(), Path::new("/opt/a/cyex.AppImage").parent());
    }

    #[test]
    fn windows_is_untouched() {
        let u = update();
        assert_eq!(adapt(BODY.as_bytes(), u.clone(), "windows", false), u);
    }

    #[test]
    fn linux_takes_the_appimage_when_running_from_one() {
        let u = adapt(BODY.as_bytes(), update(), "linux", true);
        assert!(u.can_install);
        let i = u.installer.unwrap();
        assert_eq!((i.name.as_str(), i.url.as_str(), i.size), ("cyex-deck_0.1.10_amd64.AppImage", "https://x/a", 9));
        assert_eq!(u.sha256_url.as_deref(), Some("https://x/a.sha"));
        assert_eq!(u.sig_url.as_deref(), Some("https://x/a.sig"));
    }

    #[test]
    fn linux_deb_gets_the_release_page_only() {
        let u = adapt(BODY.as_bytes(), update(), "linux", false);
        assert!(!u.can_install);
    }

    #[test]
    fn nix_owns_the_install() {
        let store = Path::new("/nix/store/abc-cyex-deck-0.1.15/bin/.cyex-deck-wrapped");
        let home = Path::new("/usr/bin/cyex-deck");
        // The wrapper's variable wins; "0" or empty fall back to the path.
        assert!(managed("linux", Some("1"), Some(home)));
        assert!(managed("linux", Some("nix"), None));
        assert!(!managed("linux", Some("0"), Some(home)));
        assert!(!managed("linux", Some(" "), Some(home)));
        assert!(managed("linux", Some("0"), Some(store)));
        // No variable: only a store path counts.
        assert!(managed("linux", None, Some(store)));
        assert!(!managed("linux", None, Some(home)));
        assert!(!managed("linux", None, Some(Path::new("/nix/storefront/cyex-deck"))));
        assert!(!managed("linux", None, None));
        // Never on Windows.
        assert!(!managed("windows", Some("1"), Some(store)));
    }

    #[test]
    fn linux_without_an_appimage_asset_cannot_install() {
        let body = BODY.replace("_amd64.AppImage", "_arm64.AppImage");
        let u = adapt(body.as_bytes(), update(), "linux", true);
        assert!(!u.can_install && u.installer.is_none() && u.sig_url.is_none());
    }
}
