//! L81 GStreamer choices for the web engine's video on Linux, set before any thread starts so
//! the web processes inherit them. Windows plays through WebView2 and has nothing to set.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{low_latency_works, scan_ahead, scanned, scanning, tune_decoders};
#[cfg(not(windows))]
pub use imp::{element_ranks, gstreamer_version};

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

/// L157 GPU video decoders a real Linux may have. GStreamer 1.24 ranks the `va` decoders
/// `PRIMARY + 1` (257, gst-plugins-bad `sys/va/plugin.c`), above `avdec_h264` (256), and so does
/// `nvcodec` once NVIDIA's driver is there: the .deb on Ubuntu 24.04 / Mint 22 (which depends on
/// plugins-bad) decoded every stream on the GPU, a path nobody tested, while the AppImage (L139)
/// and every test run decoded in software. 0.1.14 report (Mint 22.3, .deb): "a lot of stream
/// stalling". These go under `avdec_h264`, not out (`MARGINAL`): with no software decoder they
/// still play. `CYEX_HW_DECODE=1` keeps GStreamer's own ranks.
#[cfg(any(not(windows), test))]
pub const GPU_DECODERS: &[&str] = &[
    "vah264dec",
    "vah265dec",
    "vaav1dec",
    "vavp9dec",
    "vaapih264dec",
    "vaapih265dec",
    "vaapiav1dec",
    "vaapivp9dec",
    // L162 gstreamer1.0-vaapi's bin (vaapidecode + postproc) ranks itself above the decoders.
    "vaapidecodebin",
    "nvh264dec",
    "nvh265dec",
    "nvav1dec",
    "nvvp9dec",
    "nvh264sldec",
    "nvh265sldec",
    "vulkanh264dec",
    "vulkanh265dec",
    "msdkh264dec",
    "msdkh265dec",
    "qsvh264dec",
    "qsvh265dec",
    "v4l2slh264dec",
    "v4l2h264dec",
];

/// L157 The switch that keeps GPU decoding (GStreamer's own ranks) on real Linux.
#[cfg(not(windows))]
pub const HW_DECODE_VAR: &str = "CYEX_HW_DECODE";

/// L157 Whether the user asked for GPU decoding: `CYEX_HW_DECODE` set to anything but empty,
/// `0`, `off` or `no`.
#[cfg(any(not(windows), test))]
pub fn hw_decode_asked(value: Option<&str>) -> bool {
    value.is_some_and(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "" | "0" | "off" | "no" | "false"))
}

/// The `GST_PLUGIN_FEATURE_RANK` to set, or `None` to leave it. The user's own value comes
/// last, so their entries win over ours. WSL: its GPU decoders out (L81). Real Linux (L157):
/// GPU decoders under the software one unless `hw` (the user asked for them).
#[cfg(any(not(windows), test))]
pub fn feature_ranks(current: Option<&str>, wsl: bool, hw: bool) -> Option<String> {
    let ours = if wsl {
        WSL_NO_DECODERS.iter().map(|d| format!("{d}:NONE")).collect::<Vec<_>>().join(",")
    } else if !hw {
        GPU_DECODERS.iter().map(|d| format!("{d}:MARGINAL")).collect::<Vec<_>>().join(",")
    } else {
        return None;
    };
    match current {
        Some(c) if !c.trim().is_empty() => Some(format!("{ours},{c}")),
        _ => Some(ours),
    }
}

/// L157 The decoder GStreamer's autoplugging takes among `found` (name, rank): the highest rank,
/// then the name in order (`gst_plugin_feature_rank_compare_func`). Rank 0 is never autoplugged.
#[cfg(any(not(windows), test))]
pub fn autoplugged<'a>(found: &[(&'a str, u32)]) -> Option<&'a str> {
    found
        .iter()
        .filter(|(_, rank)| *rank > 0)
        .min_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)))
        .map(|(name, _)| *name)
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
    use super::{autoplugged, feature_ranks, hw_decode_asked, is_wsl, low_latency_stack, registry_file};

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
    fn l157_real_linux_keeps_gstreamer_ranks_only_when_asked() {
        assert_eq!(feature_ranks(None, false, true), None);
        assert_eq!(feature_ranks(Some("avdec_h264:MAX"), false, true), None);
    }

    #[test]
    fn l157_real_linux_puts_gpu_decoders_under_software() {
        let ours = feature_ranks(None, false, false).unwrap();
        assert!(ours.starts_with("vah264dec:MARGINAL,"));
        for d in ["vaapih264dec", "nvh264dec", "vulkanh264dec", "v4l2h264dec"] {
            assert!(ours.contains(&format!("{d}:MARGINAL")), "{d}");
        }
        assert!(!ours.contains("avdec"));
        // The user's own entries come last and win.
        let mixed = feature_ranks(Some("vah264dec:MAX"), false, false).unwrap();
        assert!(mixed.starts_with(&ours) && mixed.ends_with(",vah264dec:MAX"));
    }

    #[test]
    fn l157_hw_decode_switch() {
        for on in ["1", "yes", "on", "auto", " 1 "] {
            assert!(hw_decode_asked(Some(on)), "{on}");
        }
        for off in ["", "0", "off", "NO", "false"] {
            assert!(!hw_decode_asked(Some(off)), "{off}");
        }
        assert!(!hw_decode_asked(None));
    }

    #[test]
    fn l157_autoplugging_takes_rank_then_name() {
        // GStreamer 1.24 on Mint 22 with a VA driver: the GPU decoder wins.
        assert_eq!(autoplugged(&[("avdec_h264", 256), ("vah264dec", 257), ("openh264dec", 64)]), Some("vah264dec"));
        // After L157's ranks.
        assert_eq!(autoplugged(&[("avdec_h264", 256), ("vah264dec", 64), ("openh264dec", 64)]), Some("avdec_h264"));
        // A tie goes to the name first in order; rank 0 never.
        assert_eq!(autoplugged(&[("vah264dec", 64), ("openh264dec", 64)]), Some("openh264dec"));
        assert_eq!(autoplugged(&[("nvh264dec", 0)]), None);
        assert_eq!(autoplugged(&[]), None);
    }

    #[test]
    fn wsl_ranks_out_gpu_decoders_and_the_user_wins() {
        let ours = feature_ranks(None, true, false).unwrap();
        assert!(ours.starts_with("nvh264dec:NONE,"));
        assert!(ours.contains("vulkanh264dec:NONE"));
        assert_eq!(feature_ranks(None, true, true).as_deref(), Some(ours.as_str()));
        assert_eq!(feature_ranks(Some("  "), true, false).as_deref(), Some(ours.as_str()));
        let mixed = feature_ranks(Some("nvh264dec:MAX"), true, false).unwrap();
        assert!(mixed.ends_with(",nvh264dec:MAX"));
        assert!(mixed.starts_with(&ours));
    }
}
