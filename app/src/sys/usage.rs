//! V116-42 CPU time and memory of a set of the app's own processes (the app and its WebView2
//! processes), for the debug report. Never another app's: the caller passes the pids.

use std::collections::HashSet;

/// One process's totals: CPU time (s, user + kernel) and private memory (bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub cpu_s: f64,
    pub private: u64,
}

/// The app and its WebView2 processes.
#[cfg(windows)]
pub fn own_pids() -> HashSet<u32> {
    super::webview_tree(std::process::id())
}

/// The app and the WebKit processes below it (`/proc`).
#[cfg(target_os = "linux")]
pub fn own_pids() -> HashSet<u32> {
    let rows: Vec<(u32, u32, bool)> = std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(|pid| {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            let (name, rest) = stat.split_once(" (")?.1.rsplit_once(") ")?;
            let ppid = rest.split_whitespace().nth(1)?.parse().ok()?;
            Some((pid, ppid, name.starts_with("WebKit")))
        })
        .collect();
    let mut set = HashSet::from([std::process::id()]);
    loop {
        let before = set.len();
        for &(pid, parent, webkit) in &rows {
            if webkit && set.contains(&parent) {
                set.insert(pid);
            }
        }
        if set.len() == before {
            return set;
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn own_pids() -> HashSet<u32> {
    HashSet::from([std::process::id()])
}

/// V118-26 What a process of ours is, from its name in `/proc`.
#[cfg(any(target_os = "linux", test))]
fn role(name: &str) -> &'static str {
    match name {
        n if n.starts_with("WebKitWeb") => "web",
        n if n.starts_with("WebKitNetwork") => "network",
        n if n.starts_with("WebKitGPU") => "gpu",
        n if n.starts_with("WebKit") => "webkit",
        _ => "app",
    }
}

/// V118-26 Which process is which (Linux): role and shared memory in bytes (`RssShmem`), where
/// pictures and video wait that no process counts as its own.
#[cfg(target_os = "linux")]
pub fn roles(pids: &HashSet<u32>) -> Vec<(u32, &'static str, u64)> {
    pids.iter()
        .filter_map(|&pid| {
            let s = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
            let field = |key: &str| s.lines().find_map(|l| l.strip_prefix(key)).map(str::trim);
            let kb: u64 = field("RssShmem:").and_then(|v| v.split_whitespace().next()?.parse().ok()).unwrap_or(0);
            Some((pid, if pid == std::process::id() { "app" } else { role(field("Name:")?) }, kb * 1024))
        })
        .collect()
}

#[cfg(not(target_os = "linux"))]
pub fn roles(_pids: &HashSet<u32>) -> Vec<(u32, &'static str, u64)> {
    Vec::new()
}

/// V118-19 The open files of the process that has the most (Linux): video buffers that are never
/// let go show up there, not in its memory (V118-18).
#[cfg(target_os = "linux")]
pub fn most_open_files(pids: &HashSet<u32>) -> Option<usize> {
    pids.iter().filter_map(|pid| Some(std::fs::read_dir(format!("/proc/{pid}/fd")).ok()?.count())).max()
}

#[cfg(not(target_os = "linux"))]
pub fn most_open_files(_pids: &HashSet<u32>) -> Option<usize> {
    None
}

/// V118-43 Whether a link in `/proc/<pid>/fd` is a GPU fence.
#[cfg(any(target_os = "linux", test))]
pub fn is_fence(link: &str) -> bool {
    link.contains("sync_file")
}

/// V118-43 The most GPU fences one process has open (Linux). NVIDIA's 580 driver leaks them until no
/// file can be opened and the page stops for good (`sys::render`), so thousands here are the proof.
#[cfg(target_os = "linux")]
pub fn most_fences(pids: &HashSet<u32>) -> Option<usize> {
    let fences = |pid: &u32| {
        let files = std::fs::read_dir(format!("/proc/{pid}/fd")).ok()?;
        Some(files.flatten().filter(|e| std::fs::read_link(e.path()).is_ok_and(|l| is_fence(&l.to_string_lossy()))).count())
    };
    pids.iter().filter_map(fences).max()
}

#[cfg(not(target_os = "linux"))]
pub fn most_fences(_pids: &HashSet<u32>) -> Option<usize> {
    None
}

/// Each pid's usage; pids Windows won't open are left out.
#[cfg(windows)]
pub fn read(pids: &HashSet<u32>) -> Vec<(u32, Usage)> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    let secs = |f: FILETIME| ((u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)) as f64 / 1e7;
    let mut out = Vec::with_capacity(pids.len());
    for &pid in pids {
        // SAFETY: opening a process for limited queries takes no pointers; closed below.
        let Ok(h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
            continue;
        };
        let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        // SAFETY: `h` is a live process handle; the four FILETIMEs are live locals.
        let times = unsafe { GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) }.is_ok();
        let mut mem = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        // SAFETY: `mem` is a live PROCESS_MEMORY_COUNTERS_EX with `cb` set to its size, which
        // the call accepts in place of the plain struct it is an extension of.
        let memory = unsafe {
            K32GetProcessMemoryInfo(h, (&raw mut mem).cast::<PROCESS_MEMORY_COUNTERS>(), mem.cb)
        }
        .as_bool();
        // SAFETY: `h` came from OpenProcess and is closed once.
        let _ = unsafe { CloseHandle(h) };
        if times {
            out.push((
                pid,
                Usage {
                    cpu_s: secs(k) + secs(u),
                    private: if memory { mem.PrivateUsage as u64 } else { 0 },
                },
            ));
        }
    }
    out
}

/// Linux: user + system time from `/proc/<pid>/stat` (100 ticks a second, as on every
/// Linux the app supports) and anonymous memory from `/proc/<pid>/status`.
#[cfg(target_os = "linux")]
pub fn read(pids: &HashSet<u32>) -> Vec<(u32, Usage)> {
    const TICKS: f64 = 100.0;
    pids.iter()
        .filter_map(|&pid| {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            let rest = stat.rsplit_once(") ")?.1;
            let f: Vec<&str> = rest.split_whitespace().collect();
            let ticks = f.get(11)?.parse::<f64>().ok()? + f.get(12)?.parse::<f64>().ok()?;
            let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
            let kb = status
                .lines()
                .find_map(|l| l.strip_prefix("RssAnon:"))
                .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
                .unwrap_or(0);
            Some((pid, Usage { cpu_s: ticks / TICKS, private: kb * 1024 }))
        })
        .collect()
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn read(_pids: &HashSet<u32>) -> Vec<(u32, Usage)> {
    Vec::new()
}

/// `cyex-deck --report` from a terminal: the app is a GUI program, so its printed path goes
/// to the terminal that started it only once attached to it. Nothing when there is none.
#[cfg(windows)]
pub fn attach_console() {
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: takes no pointers; fails harmlessly without a parent console.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

#[cfg(not(windows))]
pub fn attach_console() {}

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    use super::*;

    #[test]
    fn reads_this_process() {
        let me = std::process::id();
        let got = read(&HashSet::from([me]));
        assert_eq!(got.len(), 1);
        assert!(got[0].1.private > 0);
        assert!(got[0].1.cpu_s >= 0.0);
        assert!(own_pids().contains(&me));
    }

    #[test]
    fn v118_26_a_process_is_named_by_what_it_does() {
        // `/proc` cuts names to 15 letters.
        assert_eq!(["WebKitWebProces", "WebKitNetworkPr", "WebKitGPUProces", "cyex-deck"].map(role), ["web", "network", "gpu", "app"]);
    }
}
