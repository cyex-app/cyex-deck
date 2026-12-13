//! The Linux side of `media` (L81); the rules are in `mod.rs`.

use std::sync::OnceLock;

/// L153 Whether this run's GStreamer and WebKitGTK take low latency (`low_latency_stack`).
/// Read once: the libraries don't change while the app runs.
pub fn low_latency_works() -> bool {
    static WORKS: OnceLock<bool> = OnceLock::new();
    *WORKS.get_or_init(|| super::low_latency_stack(gstreamer_version(), Some(webkit_version())))
}

/// The WebKitGTK the app runs on (an AppImage's own or the system's).
fn webkit_version() -> (u32, u32) {
    unsafe extern "C" {
        fn webkit_get_major_version() -> std::ffi::c_uint;
        fn webkit_get_minor_version() -> std::ffi::c_uint;
    }
    // SAFETY: plain getters of the WebKitGTK library the app links; no arguments.
    unsafe { (webkit_get_major_version(), webkit_get_minor_version()) }
}

/// The GStreamer WebKit plays with: the one its library pulled in (an AppImage finds its own
/// through the binary's run path). `None` when it doesn't load.
fn gstreamer_version() -> Option<(u32, u32)> {
    type Version = unsafe extern "C" fn(*mut u32, *mut u32, *mut u32, *mut u32);
    // SAFETY: a valid C string; null on failure, checked before use.
    let handle = unsafe { libc::dlopen(c"libgstreamer-1.0.so.0".as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
    if handle.is_null() {
        return None;
    }
    // SAFETY: the handle is open; null when the symbol is missing, checked before use.
    let sym = unsafe { libc::dlsym(handle, c"gst_version".as_ptr()) };
    if sym.is_null() {
        return None;
    }
    // SAFETY: `gst_version(guint *major, guint *minor, guint *micro, guint *nano)` since GStreamer
    // 1.0; guint is u32 on Linux. The handle stays open (the web engine uses the library too).
    let version: Version = unsafe { std::mem::transmute::<*mut libc::c_void, Version>(sym) };
    let (mut major, mut minor, mut micro, mut nano) = (0, 0, 0, 0);
    // SAFETY: four valid out pointers.
    unsafe { version(&mut major, &mut minor, &mut micro, &mut nano) };
    Some((major, minor))
}

/// L81 Sets `GST_PLUGIN_FEATURE_RANK` for the web processes (see `feature_ranks`). Called
/// first in `main`, while the app has one thread.
pub fn tune_decoders() {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let distro = std::env::var("WSL_DISTRO_NAME").ok();
    let current = std::env::var("GST_PLUGIN_FEATURE_RANK").ok();
    if let Some(v) = super::feature_ranks(current.as_deref(), super::is_wsl(&release, distro.as_deref())) {
        // SAFETY: called at the top of main, before any other thread exists.
        unsafe { std::env::set_var("GST_PLUGIN_FEATURE_RANK", v) };
    }
    // L125 An AppImage keeps its own plugin registry (see `registry_file`).
    let user_registry = std::env::var_os("GST_REGISTRY_1_0").is_some() || std::env::var_os("GST_REGISTRY").is_some();
    let (appimage, xdg, home) = (std::env::var("APPIMAGE").ok(), std::env::var("XDG_CACHE_HOME").ok(), std::env::var("HOME").ok());
    let file = super::registry_file(appimage.as_deref(), user_registry, xdg.as_deref(), home.as_deref());
    if let Some(file) = file.filter(|f| f.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok())) {
        // SAFETY: as above.
        unsafe { std::env::set_var("GST_REGISTRY_1_0", file) };
    }
}
