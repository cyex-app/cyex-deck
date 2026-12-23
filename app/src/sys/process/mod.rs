//! Which apps are running, for streamer mode (U4), and which of those are the web engine's
//! helpers below this app (V1051-01).

use std::collections::HashSet;

#[cfg(any(not(windows), test))]
mod apps;
#[cfg(any(target_os = "linux", test))]
mod proc;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

/// Every running process as (pid, parent pid, exe name). Empty if the OS won't say.
pub fn processes() -> Vec<(u32, u32, String)> {
    imp::processes()
}

/// Lowercased exe names of the running processes. Empty if the OS won't say.
pub fn running_exes() -> Vec<String> {
    processes().into_iter().map(|(_, _, exe)| exe.to_lowercase()).collect()
}

/// L12 The start time of process `pid` (clock ticks since boot), for the browser pick.
#[cfg(target_os = "linux")]
pub(super) fn start_time(stat: &str) -> Option<u64> {
    proc::start_time(stat)
}

/// V1051-01 `root` and the web engine's processes started below it. Only the engine's: a
/// browser the app opened a link in also starts as its child, and its sound isn't the app's.
/// L48 Only Windows' audio sessions ask; Linux has no per-process volume here.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn webview_tree(root: u32) -> HashSet<u32> {
    let procs: Vec<(u32, u32, bool)> = processes()
        .into_iter()
        .map(|(pid, parent, exe)| (pid, parent, imp::is_webview_exe(&exe)))
        .collect();
    tree(root, &procs)
}

/// `root` and every web engine process below it, from (pid, parent, is the engine's) rows.
#[cfg_attr(not(windows), allow(dead_code))]
fn tree(root: u32, procs: &[(u32, u32, bool)]) -> HashSet<u32> {
    let mut set = HashSet::from([root]);
    loop {
        let before = set.len();
        for &(pid, parent, webview) in procs {
            if webview && pid != parent && set.contains(&parent) {
                set.insert(pid);
            }
        }
        if set.len() == before {
            return set;
        }
    }
}

/// V118-S1 The web engine's browser processes that no running copy of this app owns any more: from
/// (pid, parent, exe name) rows, the engine's processes whose parent is neither one of them nor
/// runs `own` (this app's exe name). An app ended by force leaves its one behind for a while.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn left_behind(own: &str, procs: &[(u32, u32, String)]) -> Vec<u32> {
    let parent_exe = |pid: u32| procs.iter().find(|p| p.0 == pid).map(|p| p.2.as_str());
    procs
        .iter()
        .filter(|(_, _, exe)| imp::is_webview_exe(exe))
        .filter(|(_, parent, _)| {
            parent_exe(*parent).is_none_or(|exe| !imp::is_webview_exe(exe) && !exe.eq_ignore_ascii_case(own))
        })
        .map(|(pid, _, _)| *pid)
        .collect()
}

/// Whether one of `apps` (exe names, any case) is running.
pub fn any_running(apps: &[String]) -> bool {
    if apps.is_empty() {
        return false;
    }
    let running = running_exes();
    apps.iter().any(|a| running.iter().any(|r| is_app(a, r)))
}

/// Windows: the exe name, any case. Elsewhere `obs64.exe` and `obs` are the same app (L11).
fn is_app(setting: &str, running: &str) -> bool {
    #[cfg(windows)]
    {
        running.eq_ignore_ascii_case(setting.trim())
    }
    #[cfg(not(windows))]
    {
        apps::same_app(setting, running)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn sees_itself_running() {
        let me = std::env::current_exe().unwrap();
        let name = me.file_name().unwrap().to_string_lossy().to_string();
        assert!(running_exes().contains(&name.to_lowercase()));
        assert!(any_running(&[name.to_uppercase()]));
        assert!(!any_running(&["no-such-app-here.exe".into()]));
        assert!(!any_running(&[]));
    }

    #[cfg(windows)]
    #[test]
    fn the_tree_has_this_process() {
        assert!(webview_tree(std::process::id()).contains(&std::process::id()));
    }

    #[cfg(windows)]
    #[test]
    fn v118_s1_only_a_browser_without_its_app_is_left_behind() {
        let web = "msedgewebview2.exe";
        let row = |pid, parent, exe: &str| (pid, parent, exe.to_owned());
        let procs = [
            // A running copy with its browser and helper.
            row(1, 0, "Cyex-Deck.exe"),
            row(2, 1, web),
            row(3, 2, web),
            // Its app is gone; the helper goes with it.
            row(5, 4, web),
            row(6, 5, web),
            // The app's pid is another program's now.
            row(7, 0, "notepad.exe"),
            row(8, 7, web),
        ];
        assert_eq!(left_behind("cyex-deck.exe", &procs), [5, 8]);
    }

    #[test]
    fn only_webview2_below_the_app_is_ours() {
        // 1 the app, 2 WebView2's browser, 3 its audio, 4 a browser a link started, 5 its audio.
        let procs = [(1, 0, false), (2, 1, true), (3, 2, true), (4, 1, false), (5, 4, true), (6, 9, true)];
        let mut ours: Vec<_> = tree(1, &procs).into_iter().collect();
        ours.sort();
        assert_eq!(ours, [1, 2, 3]);
    }
}
