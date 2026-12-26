//! V105-20 Downloads the installer, checks it against the release's SHA-256 and starts it
//! quietly. A file that doesn't match is deleted and never started. L30 On Linux the file is the
//! AppImage: it replaces the running one and the app starts again.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use cyex_core::version;
use cyex_twitch::github::CANCELLED;

use super::Updater;
use crate::busy::Busy;
use crate::auth::Auth;

use super::assets;
use super::sign::NO_MATCH;

const DOWNLOAD_FAILED: &str = "Download failed. Try again later.";
const NO_START: &str = "Couldn’t start the installer.";
/// V119-02 The new AppImage failed its trial start.
#[cfg(target_os = "linux")]
const WONT_RUN: &str = "The new version doesn’t start on this system, so this one stays.";

#[derive(Clone, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum UpdateProgress {
    Downloading { percent: u8 },
    Verifying,
    Restarting,
}

pub fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("cyex-deck-update")
}

pub async fn run(app: AppHandle, on: Channel<UpdateProgress>) -> Result<(), String> {
    let updater = app.state::<Updater>();
    let _busy = Busy::take(&updater.busy).ok_or("Wait for the download to finish.")?;
    // L156 Nix owns the files: nothing is downloaded or replaced.
    if assets::system_managed() {
        return Err("Update it through Nix.".into());
    }
    let update = super::available(&app).ok_or(DOWNLOAD_FAILED)?;
    // The installer must be this release's own, and the release newer than the running app.
    if !update
        .installer
        .as_ref()
        .is_some_and(|i| installable(std::env::consts::OS, &i.name, &update.version, &version::current()))
    {
        return Err(DOWNLOAD_FAILED.into());
    }
    let (Some(installer), Some(sha_url)) = (update.installer, update.sha256_url) else {
        return Err(DOWNLOAD_FAILED.into());
    };
    // V105-20 No `.sig` in the release: don't even download.
    let Some(sig_url) = update.sig_url else {
        return Err(super::sign::NOT_SIGNED.into());
    };
    // The name comes from GitHub: a plain file name or nothing.
    if installer.name.contains(['/', '\\', ':']) {
        return Err(DOWNLOAD_FAILED.into());
    }
    let http = app.state::<Auth>().http.clone();
    updater.stop.store(false, Ordering::Relaxed);
    // L30 Windows: the installer in the temp folder. Linux: next to the AppImage it replaces
    // (a .deb install has nothing to replace; the UI opens the release page for it).
    let appimage = assets::running_appimage();
    if cfg!(target_os = "linux") && appimage.is_none() {
        return Err(DOWNLOAD_FAILED.into());
    }
    let path = match &appimage {
        Some(a) => assets::partial_path(a),
        None => {
            let dir = temp_dir();
            fs::create_dir_all(&dir).map_err(|_| DOWNLOAD_FAILED)?;
            dir.join(&installer.name)
        }
    };
    // L39 Linux: the download opens the partial as a new file; a stale one (or a planted link) goes first.
    #[cfg(target_os = "linux")]
    if appimage.is_some() && path.symlink_metadata().is_ok() {
        fs::remove_file(&path).map_err(|_| DOWNLOAD_FAILED)?;
    }
    let mut last = u8::MAX;
    let got = http
        .download(&installer.url, &path, installer.size, &updater.stop, |done, total| {
            let percent = (done * 100).checked_div(total).unwrap_or(0).min(100) as u8;
            if percent != last {
                last = percent;
                let _ = on.send(UpdateProgress::Downloading { percent });
            }
        })
        .await;
    if let Err(e) = got {
        let _ = fs::remove_file(&path);
        // Stopped on purpose: back to the offer, no error.
        if matches!(&e, cyex_twitch::Error::Api { message, .. } if message == CANCELLED) {
            return Ok(());
        }
        return Err(DOWNLOAD_FAILED.into());
    }
    let _ = on.send(UpdateProgress::Verifying);
    let hash = match http.get_text(&sha_url, &[], 1024).await {
        Ok(text) => match sha_line(&text) {
            Some(h) => h,
            None => {
                let _ = fs::remove_file(&path);
                return Err(NO_MATCH.into());
            }
        },
        Err(_) => {
            let _ = fs::remove_file(&path);
            return Err(DOWNLOAD_FAILED.into());
        }
    };
    let check_path = path.clone();
    checked(&path, tauri::async_runtime::spawn_blocking(move || verify(&check_path, &hash)).await)?;
    // V105-20 Signed with the author's key, or it doesn't run. The `.sig` is small text.
    let sig = match http.get_text(&sig_url, &[], 2048).await {
        Ok(text) => text,
        Err(_) => {
            let _ = fs::remove_file(&path);
            return Err(DOWNLOAD_FAILED.into());
        }
    };
    let (sig_path, name) = (path.clone(), installer.name.clone());
    checked(
        &path,
        tauri::async_runtime::spawn_blocking(move || super::sign::verify(&sig_path, &name, Some(&sig))).await,
    )?;
    // V119-02 It has to start here before it replaces the one that does.
    #[cfg(target_os = "linux")]
    if appimage.is_some() {
        let part = path.clone();
        let tried = tauri::async_runtime::spawn_blocking(move || linux::try_start(&part)).await;
        if let Err(e) = tried.unwrap_or_else(|e| Err(e.to_string())) {
            crate::sys::diag::note(&format!("update {}: the new AppImage doesn't start, kept {}: {e}", update.version, env!("CARGO_PKG_VERSION")));
            let _ = fs::remove_file(&path);
            return Err(WONT_RUN.into());
        }
    }
    crate::settings::flush_now(&app);
    let _ = on.send(UpdateProgress::Restarting);
    #[cfg(target_os = "linux")]
    if let Some(target) = &appimage {
        linux::replace_and_restart(&path, target).map_err(|_| NO_START)?;
        app.exit(0);
        return Ok(());
    }
    std::process::Command::new(&path)
        .args(["/P", "/UPDATE", "/R"])
        .spawn()
        .map_err(|_| NO_START)?;
    app.exit(0);
    Ok(())
}

/// The release is newer than `current` and `name` is `cyex-deck_<version>` plus the update
/// suffix of `os` for exactly that version (an older signed file on a newer tag is a downgrade).
fn installable(os: &str, name: &str, release: &str, current: &version::Version) -> bool {
    let Some(want) = version::parse(release).filter(|v| v > current) else {
        return false;
    };
    assets::name_matches(os, name, &want)
}

/// A check that ran on the blocking pool. If the task itself failed (a panic), the file is
/// deleted too: nothing unchecked stays on disk.
fn checked<E>(path: &Path, joined: Result<Result<(), String>, E>) -> Result<(), String> {
    joined.unwrap_or_else(|_| {
        let _ = fs::remove_file(path);
        Err(NO_MATCH.into())
    })
}

/// The hash from a `.sha256` file: its first word, lowercase, 64 hex digits.
pub fn sha_line(text: &str) -> Option<String> {
    let word = text.split_whitespace().next()?.to_ascii_lowercase();
    (word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit())).then_some(word)
}

/// Hashes the file and compares; a file that doesn't match is deleted.
pub fn verify(path: &Path, want: &str) -> Result<(), String> {
    let got = hash_file(path).map_err(|_| NO_MATCH.to_owned());
    match got {
        Ok(h) if h == want => Ok(()),
        _ => {
            let _ = fs::remove_file(path);
            Err(NO_MATCH.into())
        }
    }
}

fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// L30 Linux only, std only, never compiled on Windows. The new file is made runnable and tried
/// with `--version` (V119-02); one that starts is renamed over the AppImage (atomic; the running
/// copy keeps its open file) and started once this process is gone (L39: waits for the PID, at
/// most 10 s), so the single-instance check doesn't meet the old process.
#[cfg(target_os = "linux")]
mod linux {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    /// The script gets the target as $0 and the PID as $1; nothing is interpolated into it.
    const RESTART: &str = "i=0; while kill -0 \"$1\" 2>/dev/null && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done; exec \"$0\"";

    /// V119-02 How long the trial start may take: a slow disk reads the whole start cold.
    const TRIAL: Duration = Duration::from_secs(30);

    /// V119-02 Makes the downloaded file runnable and starts it once, as the restart would.
    pub fn try_start(part: &Path) -> Result<(), String> {
        runnable(part).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(part);
        as_from_a_launcher(&mut cmd);
        crate::sys::trial::starts(cmd, TRIAL)
    }

    /// The environment the app itself was started with, without what its AppImage runtime set.
    /// Where that runs unpacked (no FUSE), the new one has to as well.
    fn as_from_a_launcher(cmd: &mut Command) -> &mut Command {
        // L52 The new run sets its own PULSE_PROP; ours would read as the user's there.
        crate::sys::audio::without_stream_name(cmd);
        for key in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
            cmd.env_remove(key);
        }
        if unpacked(std::env::var("APPDIR").ok().as_deref()) {
            cmd.env("APPIMAGE_EXTRACT_AND_RUN", "1");
        }
        cmd
    }

    /// Whether `appdir` is a folder the AppImage runtime unpacked itself into, not its mount.
    fn unpacked(appdir: Option<&str>) -> bool {
        appdir.and_then(|d| Path::new(d).file_name()?.to_str()).is_some_and(|n| n.starts_with("appimage_extracted_"))
    }

    /// Only a plain file we made ourselves is chmodded.
    fn runnable(part: &Path) -> std::io::Result<()> {
        if !std::fs::symlink_metadata(part)?.file_type().is_file() {
            return Err(std::io::Error::other("partial is not a regular file"));
        }
        std::fs::set_permissions(part, std::fs::Permissions::from_mode(0o755))
    }

    pub fn replace_and_restart(part: &Path, target: &Path) -> std::io::Result<()> {
        // Only a plain file we made ourselves is moved into place.
        runnable(part)?;
        std::fs::rename(part, target)?;
        let pid = std::process::id().to_string();
        as_from_a_launcher(&mut Command::new("sh"))
            .args(["-c", RESTART, &target.to_string_lossy(), &pid])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn file(name: &str, text: &str) -> std::path::PathBuf {
            let p = std::env::temp_dir().join(format!("cyex-{name}-{}", std::process::id()));
            std::fs::write(&p, text).unwrap();
            p
        }

        #[test]
        fn v119_02_a_download_is_tried_without_the_running_appimages_marks() {
            let good = file("try-good", "#!/bin/sh\n[ \"$1\" = --version ] && [ -z \"$APPIMAGE$APPDIR$ARGV0$OWD\" ]\n");
            assert_eq!(try_start(&good), Ok(()));
            let bad = file("try-bad", "#!/bin/sh\nexit 1\n");
            assert!(try_start(&bad).is_err());
            // An empty or cut file, and a link in its place.
            let empty = file("try-empty", "\u{7f}ELF");
            assert!(try_start(&empty).is_err());
            let link = std::env::temp_dir().join(format!("cyex-try-link-{}", std::process::id()));
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&good, &link).unwrap();
            assert!(try_start(&link).is_err());
            for p in [good, bad, empty, link] {
                let _ = std::fs::remove_file(p);
            }
        }

        #[test]
        fn v119_02_an_unpacked_appimage_is_told_by_its_folder() {
            assert!(unpacked(Some("/tmp/appimage_extracted_0a1b2c")));
            assert!(!unpacked(Some("/tmp/.mount_cyex-dAbCdE")));
            assert!(!unpacked(Some("")));
            assert!(!unpacked(None));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn only_the_releases_own_newer_installer() {
        let cur = version::parse("0.1.4").unwrap();
        assert!(installable("windows", "cyex-deck_0.1.5_x64-setup.exe", "0.1.5", &cur));
        assert!(!installable("windows", "cyex-deck_0.1.2_x64-setup.exe", "0.1.5", &cur));
        assert!(!installable("windows", "cyex-deck_0.1.4_x64-setup.exe", "0.1.4", &cur));
        assert!(!installable("windows", "cyex-deck_0.1.3_x64-setup.exe", "0.1.3", &cur));
        assert!(!installable("windows", "other.exe", "0.1.5", &cur));
    }

    #[test]
    fn tag_0_1_05_matches_the_0_1_5_installer() {
        let cur = version::parse("0.1.4").unwrap();
        assert!(installable("windows", "cyex-deck_0.1.5_x64-setup.exe", "0.1.05", &cur));
        assert!(!installable("windows", "cyex-deck_0.1.4_x64-setup.exe", "0.1.05", &cur));
    }

    #[test]
    fn hash_line() {
        let line = format!("{}  cyex-deck_0.1.5_x64-setup.exe\n", ABC.to_ascii_uppercase());
        assert_eq!(sha_line(&line).as_deref(), Some(ABC));
        assert_eq!(sha_line(ABC).as_deref(), Some(ABC));
        for junk in ["", "  \n", "<html>404</html>", "abc", &ABC[..63]] {
            assert!(sha_line(junk).is_none(), "{junk}");
        }
    }

    #[test]
    fn verify_matches_and_deletes_on_mismatch() {
        let path = std::env::temp_dir().join(format!("cyex-verify-test-{}.bin", std::process::id()));
        fs::write(&path, b"abc").unwrap();
        assert!(verify(&path, ABC).is_ok());
        assert!(path.exists());
        let wrong = "0".repeat(64);
        assert_eq!(verify(&path, &wrong), Err(NO_MATCH.to_owned()));
        assert!(!path.exists());
        // A file that isn't there doesn't match either.
        assert!(verify(&path, ABC).is_err());
    }
}
