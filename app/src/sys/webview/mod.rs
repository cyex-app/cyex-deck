//! Calls into the web engine's own window (WebView2 on Windows): memory level, speaker
//! choice, a script run, the page's close request and the picture cache (V107-H1, V1051-01..03).
//! L52 Linux also reads and writes cookies and website data through WebKit's own managers
//! (`cookies`, `add_cookies`, `site_data`; L120 `delete_cookies`, `clear_cookies`); Windows
//! does that over the DevTools Protocol.
//! L80 Later app windows share the main window's web process (`share_process_of`).

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{
    allow_speaker_choice, clear_picture_cache, for_shared_process, in_shared_process, last_probe_reply, low_memory, on_page_close, on_steps, probe, run_script,
    script_note, share_process_of,
};
#[cfg(not(windows))]
pub use imp::{add_cookies, clear_cookies, cookies, delete_cookies, no_capture_plugin, site_data};

/// L52 One cookie as WebKit's jar holds it. `domain` keeps the leading dot of a domain cookie
/// (`.twitch.tv`); without it the cookie is for that host only. `expires`: Unix seconds, `None`
/// for a session cookie.
#[cfg(any(not(windows), test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JarCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub expires: Option<i64>,
    pub same_site: SameSite,
}

#[cfg(any(not(windows), test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SameSite {
    Lax,
    Strict,
    None,
}

/// L52 The answers for several addresses as one list: a cookie (name, domain, path) once.
#[cfg(any(not(windows), test))]
pub fn merge(lists: Vec<Vec<JarCookie>>) -> Vec<JarCookie> {
    let mut out: Vec<JarCookie> = Vec::new();
    for c in lists.into_iter().flatten() {
        if !out.iter().any(|o| o.name == c.name && o.domain == c.domain && o.path == c.path) {
            out.push(c);
        }
    }
    out
}
