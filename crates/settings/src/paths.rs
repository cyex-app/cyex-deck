//! L35 Settings that hold a file path, moved between systems. This crate knows no platform
//! beyond `cfg!(windows)`, read in the two functions at the bottom; the rest takes the system
//! as an argument so both are tested on any host.

/// A path as Windows writes it: it starts with a drive (`C:\`, `C:/`) or a share (`\\`), or holds
/// `%APPDATA%`, `%LOCALAPPDATA%` or `%USERPROFILE%`. A lone backslash or `%` is a valid Linux name (L39).
pub(crate) fn looks_windows(path: &str) -> bool {
    let b = path.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    let lower = path.to_ascii_lowercase();
    let var = ["%appdata%", "%localappdata%", "%userprofile%"].iter().any(|v| lower.contains(v));
    drive || path.starts_with("\\\\") || var
}

/// A plain absolute Unix path. `//host` and anything with control characters is refused,
/// like a Windows share is (V110-F87), and so is `/C:/…`, what a Windows `file:///C:/…` URL
/// turns into on Linux (L36).
pub(crate) fn is_unix_abs(path: &str) -> bool {
    path.len() > 1
        && path.starts_with('/')
        && !path.starts_with("//")
        && !looks_windows(&path[1..])
        && !path.chars().any(char::is_control)
}

/// `X:\…` or `X:/…` and nothing else (V110-F87): not a share, a device path or a relative one.
pub(crate) fn is_drive_path(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() > 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && matches!(b[2], b'\\' | b'/')
        && !path.chars().any(char::is_control)
}

/// Whether `path` is a local absolute path on the system `windows` says.
pub(crate) fn is_local_abs(windows: bool, path: &str) -> bool {
    if windows { is_drive_path(path) } else { is_unix_abs(path) }
}

/// Whether a path on this system came from the other one. Never on Windows.
pub(crate) fn foreign_on(windows: bool, path: &str) -> bool {
    !windows && looks_windows(path)
}

/// A Windows-looking path on Linux. Always false on Windows.
pub fn foreign_path(path: &str) -> bool {
    foreign_on(cfg!(windows), path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_paths_are_told_apart() {
        for p in [r"C:\a\b.wav", "D:/x.mp3", r"\\host\share", "%APPDATA%/x", "/x/%LocalAppData%/y"] {
            assert!(looks_windows(p), "{p}");
        }
        for p in ["", "/home/me/a.wav", "~/x", "relative/dir", "50%", "/srv/100%/a", "/srv/50%/x%", r"a\b", r"/srv/a\b","/mnt/c:/x"] {
            assert!(!looks_windows(p), "{p}");
        }
    }

    #[test]
    fn foreign_only_off_windows() {
        assert!(foreign_on(false, r"C:\obs"));
        assert!(!foreign_on(true, r"C:\obs"));
        assert!(!foreign_on(true, "/home/me"));
        assert!(!foreign_on(false, "/home/me"));
        assert!(!foreign_on(false, ""));
    }

    #[test]
    fn local_absolute_paths_per_system() {
        assert!(is_local_abs(true, r"C:\a.wav") && is_local_abs(true, "C:/a.wav"));
        assert!(!is_local_abs(true, "/home/me/a.wav"));
        assert!(is_local_abs(false, "/home/me/a.wav"));
        // L39 A backslash in a Linux name is just a name.
        assert!(is_local_abs(false, r"/a\b.wav"));
        for bad in [r"C:\a.wav", "//host/a.wav", "/", "rel/a.wav", "/a\n.wav", "", "/C:/a.wav"] {
            assert!(!is_local_abs(false, bad), "{bad}");
        }
    }
}
