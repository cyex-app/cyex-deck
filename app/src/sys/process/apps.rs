//! L11 The same app on both systems: settings keep Windows-style names (`obs64.exe`), Linux
//! lists `obs`.

/// Names that are one app: the first is what `canon` returns.
const SAME: &[&[&str]] = &[
    &["obs", "obs64", "obs32", "obs-studio"],
    &["streamlabs obs", "streamlabs", "streamlabs-desktop", "slobs"],
];

/// Lowercase, no `.exe`, one name per app.
fn canon(name: &str) -> String {
    let n = name.trim().to_lowercase();
    let n = n.strip_suffix(".exe").unwrap_or(&n);
    SAME.iter()
        .find(|group| group.contains(&n))
        .map_or_else(|| n.to_owned(), |group| group[0].to_owned())
}

/// Whether the running process `running` is the app `setting` names (any case, with or
/// without `.exe`).
#[cfg(any(not(windows), test))]
pub fn same_app(setting: &str, running: &str) -> bool {
    let s = canon(setting);
    !s.is_empty() && s == canon(running)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_names_match_linux_ones() {
        assert!(same_app("obs64.exe", "obs"));
        assert!(same_app("obs.exe", "obs"));
        assert!(same_app("obs32.exe", "OBS"));
        assert!(same_app(" Streamlabs OBS.exe ", "streamlabs-desktop"));
        assert!(same_app("Discord.exe", "discord"));
        assert!(same_app("vMix64.exe", "vmix64"));
    }

    #[test]
    fn other_apps_dont() {
        assert!(!same_app("obs64.exe", "obsidian"));
        assert!(!same_app("obs64.exe", "firefox"));
        assert!(!same_app("", ""));
        assert!(!same_app(".exe", ""));
    }
}
