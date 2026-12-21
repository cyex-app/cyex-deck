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

/// L157 For `--diagnose`: GStreamer's full version and, for each name, its rank (`None` when the
/// element isn't there), with this process's `GST_PLUGIN_FEATURE_RANK` applied. Starts
/// GStreamer in this process (a registry scan), so only the diagnose run calls it. `None`
/// when GStreamer doesn't load or start.
pub fn element_ranks(names: &[&str]) -> Option<(String, Vec<Option<u32>>)> {
    type Init = unsafe extern "C" fn(*mut i32, *mut *mut *mut libc::c_char, *mut *mut libc::c_void) -> i32;
    type VersionString = unsafe extern "C" fn() -> *mut libc::c_char;
    type Find = unsafe extern "C" fn(*const libc::c_char) -> *mut libc::c_void;
    type Rank = unsafe extern "C" fn(*mut libc::c_void) -> u32;
    type Unref = unsafe extern "C" fn(*mut libc::c_void);
    // SAFETY: a valid C string; null on failure, checked before use.
    let handle = unsafe { libc::dlopen(c"libgstreamer-1.0.so.0".as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
    if handle.is_null() {
        return None;
    }
    let sym = |name: &std::ffi::CStr| {
        // SAFETY: the handle is open; null when missing, checked by the caller.
        let p = unsafe { libc::dlsym(handle, name.as_ptr()) };
        (!p.is_null()).then_some(p)
    };
    let (init, vs, find, rank, unref) = (
        sym(c"gst_init_check")?,
        sym(c"gst_version_string")?,
        sym(c"gst_element_factory_find")?,
        sym(c"gst_plugin_feature_get_rank")?,
        sym(c"gst_object_unref")?,
    );
    // SAFETY: each symbol has the C signature of its type since GStreamer 1.0 (gboolean is i32,
    // guint u32); the handle stays open for the rest of the run.
    let (init, vs, find, rank, unref) = unsafe {
        (
            std::mem::transmute::<*mut libc::c_void, Init>(init),
            std::mem::transmute::<*mut libc::c_void, VersionString>(vs),
            std::mem::transmute::<*mut libc::c_void, Find>(find),
            std::mem::transmute::<*mut libc::c_void, Rank>(rank),
            std::mem::transmute::<*mut libc::c_void, Unref>(unref),
        )
    };
    // SAFETY: argc/argv may be null; the error out pointer may be null too.
    if unsafe { init(std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) } == 0 {
        return None;
    }
    // SAFETY: returns a newly allocated C string (leaked: one call per diagnose run).
    let version = unsafe {
        let p = vs();
        if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned() }
    };
    let ranks = names
        .iter()
        .map(|n| {
            let c = std::ffi::CString::new(*n).ok()?;
            // SAFETY: a valid C string; returns a new reference or null.
            let f = unsafe { find(c.as_ptr()) };
            if f.is_null() {
                return None;
            }
            // SAFETY: `f` is a GstElementFactory (a GstPluginFeature); released after the read.
            let r = unsafe { rank(f) };
            // SAFETY: as above, our own reference.
            unsafe { unref(f) };
            Some(r)
        })
        .collect();
    Some((version, ranks))
}

/// L81 Sets `GST_PLUGIN_FEATURE_RANK` for the web processes (see `feature_ranks`). Called
/// first in `main`, while the app has one thread.
pub fn tune_decoders() {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let distro = std::env::var("WSL_DISTRO_NAME").ok();
    let current = std::env::var("GST_PLUGIN_FEATURE_RANK").ok();
    let hw = super::hw_decode_asked(std::env::var(super::HW_DECODE_VAR).ok().as_deref());
    if let Some(v) = super::feature_ranks(current.as_deref(), super::is_wsl(&release, distro.as_deref()), hw) {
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
