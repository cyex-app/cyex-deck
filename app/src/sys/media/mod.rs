//! L81 GStreamer choices for the web engine's video on Linux, set before any thread starts so
//! the web processes inherit them. Windows plays through WebView2 and has nothing to set.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{low_latency_works, tune_decoders};

/// L153 The oldest media stack Twitch's low latency is used on: GStreamer 1.24 with WebKitGTK
/// 2.52 (Ubuntu 24.04's, played clean). Low latency appends the segment still being made in
/// pieces as it arrives, plus Twitch's prefetch segments; the AppImage's own stack (GStreamer
/// 1.20, WebKitGTK 2.50.4 from the 22.04 build host) decoded that without its reference frames
/// (grey smeared blocks, "Missing reference picture" from avdec_h264) and stalled ("Stream
/// stalled. Trying again…"); 0.1.13 stayed broken, 0.1.12 broke too and mostly recovered
/// (2026/12/13, WSL, low latency on: 4 of 4 runs of 0.1.13, 3 of 5 of 0.1.12; off: 0 of 3, and
/// no decoder errors at all).
/// Older stacks play as with the setting off.
#[cfg(any(not(windows), test))]
const LOW_LATENCY_GST: (u32, u32) = (1, 24);
#[cfg(any(not(windows), test))]
const LOW_LATENCY_WEBKIT: (u32, u32) = (2, 52);

/// L153 Whether low latency may be used with this GStreamer and WebKitGTK (major, minor); an
/// unknown version counts as too old.
#[cfg(any(not(windows), test))]
pub fn low_latency_stack(gstreamer: Option<(u32, u32)>, webkit: Option<(u32, u32)>) -> bool {
    gstreamer.is_some_and(|v| v >= LOW_LATENCY_GST) && webkit.is_some_and(|v| v >= LOW_LATENCY_WEBKIT)
}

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
    use super::{feature_ranks, is_wsl, low_latency_stack, registry_file};

    #[test]
    fn l153_low_latency_needs_gstreamer_1_24_and_webkitgtk_2_52() {
        // The 0.1.12/0.1.13 AppImage: GStreamer 1.20, WebKitGTK 2.50.4.
        assert!(!low_latency_stack(Some((1, 20)), Some((2, 50))));
        // Ubuntu 24.04 (.deb): GStreamer 1.24, WebKitGTK 2.52.
        assert!(low_latency_stack(Some((1, 24)), Some((2, 52))));
        assert!(low_latency_stack(Some((1, 28)), Some((2, 54))));
        assert!(low_latency_stack(Some((2, 0)), Some((3, 0))));
        // Either one too old, or not known.
        assert!(!low_latency_stack(Some((1, 22)), Some((2, 52))));
        assert!(!low_latency_stack(Some((1, 24)), Some((2, 50))));
        assert!(!low_latency_stack(None, Some((2, 52))));
        assert!(!low_latency_stack(Some((1, 24)), None));
    }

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
