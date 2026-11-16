//! The Linux side of `process` (L1).

// L1 stub: scan /proc for (pid, ppid, comm).
pub fn processes() -> Vec<(u32, u32, String)> {
    Vec::new()
}

// L1 stub: WebKitGTK's helper processes (WebKitWebProcess, WebKitNetworkProcess).
pub fn is_webview_exe(_exe: &str) -> bool {
    false
}
