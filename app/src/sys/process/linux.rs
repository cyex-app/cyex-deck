//! The Linux side of `process` (L1, L11): /proc.

use std::fs;

use super::proc::{exe_name, is_webkit_helper, parse_stat};

/// Every running process as (pid, parent pid, program name). Empty if /proc is unreadable.
/// Uses: `std::fs::{read_dir, read_to_string, read_link}`.
pub fn processes() -> Vec<(u32, u32, String)> {
    let Ok(dir) = fs::read_dir("/proc") else { return Vec::new() };
    dir.filter_map(Result::ok)
        .filter_map(|e| {
            let pid: u32 = e.file_name().to_str()?.parse().ok()?;
            let (ppid, comm) = parse_stat(&fs::read_to_string(e.path().join("stat")).ok()?)?;
            let link = fs::read_link(e.path().join("exe")).ok();
            let link = link.as_ref().and_then(|p| p.to_str());
            Some((pid, ppid, exe_name(link, &comm)))
        })
        .collect()
}

/// WebKitGTK's helper processes.
#[allow(dead_code)] // L48 Only `webview_tree` asks, and only Windows calls that.
pub fn is_webview_exe(exe: &str) -> bool {
    is_webkit_helper(exe)
}
