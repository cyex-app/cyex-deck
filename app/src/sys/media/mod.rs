//! L81 GStreamer choices for the web engine's video on Linux, set before any thread starts so
//! the web processes inherit them. Windows plays through WebView2 and has nothing to set.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::tune_decoders;

/// L81 Hardware decoders that reach the GPU through WSL's paravirtual driver (CUDA / Vulkan).
/// Under WSL WebKit picked `nvh264dec` (its rank beats `avdec_h264`), copied each frame to
/// system memory and back to GL, used ~100 MB more per player for the same CPU, and the
/// Windows GPU driver reset while it ran (2026/12/06). Ranked out there; GStreamer then uses
/// `avdec_h264`. Real Linux keeps GStreamer's own ranks.
#[cfg(any(not(windows), test))]
const WSL_NO_DECODERS: &[&str] = &[
    "nvh264dec",
    "nvh265dec",
    "nvav1dec",
    "nvvp9dec",
    "nvh264sldec",
    "nvh265sldec",
    "vulkanh264dec",
    "vulkanh265dec",
];

/// Whether this Linux runs inside WSL: its kernel release names Microsoft, or WSL set its
/// distro name.
#[cfg(any(not(windows), test))]
pub fn is_wsl(kernel_release: &str, distro_name: Option<&str>) -> bool {
    kernel_release.to_ascii_lowercase().contains("microsoft") || distro_name.is_some_and(|d| !d.is_empty())
}

/// The `GST_PLUGIN_FEATURE_RANK` to set, or `None` to leave it. The user's own value comes
/// last, so their entries win over ours.
#[cfg(any(not(windows), test))]
pub fn feature_ranks(current: Option<&str>, wsl: bool) -> Option<String> {
    if !wsl {
        return None;
    }
    let ours = WSL_NO_DECODERS.iter().map(|d| format!("{d}:NONE")).collect::<Vec<_>>().join(",");
    match current {
        Some(c) if !c.trim().is_empty() => Some(format!("{ours},{c}")),
        _ => Some(ours),
    }
}

/// L125 The plugin registry an AppImage run uses, or `None` to leave GStreamer's own. An
/// AppImage keeps its own file so a run never rewrites the shared `~/.cache/gstreamer-1.0`
/// registry with one another GStreamer version can't read. The user's own `GST_REGISTRY` wins.
#[cfg(any(not(windows), test))]
pub fn registry_file(
    appimage: Option<&str>,
    user_registry: bool,
    xdg_cache: Option<&str>,
    home: Option<&str>,
) -> Option<std::path::PathBuf> {
    if user_registry || appimage.is_none_or(|a| a.trim().is_empty()) {
        return None;
    }
    let cache = match xdg_cache.filter(|c| c.starts_with('/')) {
        Some(c) => std::path::PathBuf::from(c),
        None => std::path::Path::new(home.filter(|h| h.starts_with('/'))?).join(".cache"),
    };
    Some(cache.join("cyex-deck").join("gstreamer-registry.bin"))
}

#[cfg(test)]
mod tests {
    use super::{feature_ranks, is_wsl, registry_file};

    #[test]
    fn appimage_gets_its_own_registry() {
        let p = registry_file(Some("/x/a.AppImage"), false, None, Some("/home/u")).unwrap();
        assert_eq!(p, std::path::Path::new("/home/u/.cache/cyex-deck/gstreamer-registry.bin"));
        let p = registry_file(Some("/x/a.AppImage"), false, Some("/c"), Some("/home/u")).unwrap();
        assert_eq!(p, std::path::Path::new("/c/cyex-deck/gstreamer-registry.bin"));
    }

    #[test]
    fn other_runs_and_user_registries_are_left_alone() {
        assert_eq!(registry_file(None, false, None, Some("/home/u")), None);
        assert_eq!(registry_file(Some(" "), false, None, Some("/home/u")), None);
        assert_eq!(registry_file(Some("/x/a.AppImage"), true, None, Some("/home/u")), None);
        assert_eq!(registry_file(Some("/x/a.AppImage"), false, None, None), None);
    }

    #[test]
    fn wsl_is_found_by_kernel_or_distro() {
        assert!(is_wsl("6.6.87.2-microsoft-standard-WSL2", None));
        assert!(is_wsl("5.15.0", Some("Ubuntu-24.04")));
        assert!(!is_wsl("6.17.0-5-generic", None));
        assert!(!is_wsl("6.17.0-5-generic", Some("")));
    }

    #[test]
    fn real_linux_keeps_gstreamer_ranks() {
        assert_eq!(feature_ranks(None, false), None);
        assert_eq!(feature_ranks(Some("avdec_h264:MAX"), false), None);
    }

    #[test]
    fn wsl_ranks_out_gpu_decoders_and_the_user_wins() {
        let ours = feature_ranks(None, true).unwrap();
        assert!(ours.starts_with("nvh264dec:NONE,"));
        assert!(ours.contains("vulkanh264dec:NONE"));
        assert_eq!(feature_ranks(Some("  "), true).as_deref(), Some(ours.as_str()));
        let mixed = feature_ranks(Some("nvh264dec:MAX"), true).unwrap();
        assert!(mixed.ends_with(",nvh264dec:MAX"));
        assert!(mixed.starts_with(&ours));
    }
}
