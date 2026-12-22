//! L136 Whether the tray library loads. On Linux Tauri's tray goes through libappindicator-sys
//! 0.9, which loads `libayatana-appindicator3.so.1` or `libappindicator3.so.1` itself and
//! panics when neither is there; with `panic = "abort"` the app died at start (an AppImage
//! without the library, a distro without the package). Asked first, the app just has no tray
//! then. Windows: always true.

/// Whether one of the two libraries loads, in libappindicator-sys' order and with its flags
/// (`RTLD_LAZY | RTLD_LOCAL`). The handle stays open: the tray loads the same library next.
#[cfg(not(windows))]
pub fn loads() -> bool {
    const NAMES: [&std::ffi::CStr; 2] = [c"libayatana-appindicator3.so.1", c"libappindicator3.so.1"];
    NAMES.iter().any(|name| {
        // SAFETY: a valid C string; dlopen returns null on failure and nothing is called through it.
        let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
        !handle.is_null()
    })
}

#[cfg(windows)]
pub fn loads() -> bool {
    true
}
