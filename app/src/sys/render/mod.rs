//! L123 L137 The web engine's renderer on Linux, chosen at the top of `main` so the web
//! processes inherit it. Windows: WebView2 chooses its own; nothing is set. L144 Pages on Linux
//! never get view transitions (`Platform::linux`).

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;
#[cfg(any(not(windows), test))]
mod after_hang;

pub use imp::{note_hang, tune_renderer};
#[cfg(not(windows))]
pub use imp::{after_hang_line, workarounds};
/// WebKitGTK's switch for its DMABUF renderer: set to anything but `0`, the renderer is off.
#[cfg(any(not(windows), test))]
const DMABUF_OFF: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
/// L137 The NVIDIA driver's switch for explicit sync on Wayland.
#[cfg(any(not(windows), test))]
const NV_EXPLICIT_SYNC_OFF: &str = "__NV_DISABLE_EXPLICIT_SYNC";
/// V117-01 WebKitGTK's switch that keeps DMA-BUF out of its GL video sink's caps (`1` or `true`).
#[cfg(any(not(windows), test))]
const DMABUF_SINK_OFF: &str = "WEBKIT_GST_DMABUF_SINK_DISABLED";
/// V118-08 WebKitGTK's switch for its GL video sink (only `1` counts): frames are converted and
/// uploaded by the CPU, so nothing of GStreamer's GL upload runs.
#[cfg(any(not(windows), test))]
const GL_SINK_OFF: &str = "WEBKIT_GST_DISABLE_GL_SINK";
/// V118-43 WebKitGTK's switch that has the CPU paint the page while the GPU still puts it and the video
/// together (anything but `0`).
#[cfg(any(not(windows), test))]
#[cfg_attr(windows, allow(dead_code))]
pub const CPU_PAINT: &str = "WEBKIT_SKIA_ENABLE_CPU_RENDERING";
/// V118-08 GStreamer's own switch for udmabuf in its GL upload, since 1.28.9 and 1.29.3 (any value counts).
#[cfg(any(not(windows), test))]
const UDMABUF_OFF: &str = "GST_DISABLE_UDMABUF";

/// L123 Whether to turn WebKit's DMABUF renderer off: only when there is no GPU render node
/// (`/dev/dri/renderD*`), so Mesa draws with llvmpipe, and the user hasn't set the variable
/// (theirs wins, `0` included). On llvmpipe each video frame went out as a new `udmabuf` that
/// was never freed (VM, WebKitGTK 2.52.6, Mesa 26.0: ~40 fds/s until "Too many open files"
/// and a reload loop); with the renderer off fds stay flat and the stream costs less (VM: CPU
/// 26 % against 62 % with the GL sink off, the other cure). A real GPU keeps WebKit's default.
#[cfg(any(not(windows), test))]
fn dmabuf_off(render_nodes: usize, current: Option<&str>) -> bool {
    render_nodes == 0 && current.is_none()
}

/// V118-18 Whether a virtual machine's card (virtio-gpu) has no 3D: bit 0 of its features,
/// `VIRTIO_GPU_F_VIRGL`, is off. It still has a render node, so Mesa draws with llvmpipe and
/// L123's leak returned: 100 MB of video buffers a second, the page out of memory every 24 s
/// (Ubuntu 26.04, GStreamer 1.28.2, WebKitGTK 2.52.6).
#[cfg(any(not(windows), test))]
fn virtio_without_3d(features: &str) -> bool {
    features.starts_with('0')
}

/// L137 Whether a DRM card is driven by NVIDIA's own driver: PCI vendor `0x10de` and the
/// device's driver link named `nvidia` (nouveau keeps WebKit's defaults). `cards` holds each
/// `/sys/class/drm/card*/device` as (vendor file, driver link name).
#[cfg(any(not(windows), test))]
fn nvidia(cards: &[(String, Option<String>)]) -> bool {
    cards.iter().any(|(vendor, driver)| {
        vendor.trim().eq_ignore_ascii_case("0x10de") && driver.as_deref() == Some("nvidia")
    })
}

/// V118-14 A graphics card as `/sys/class/drm` shows it: NVIDIA's own driver or not, and
/// whether a screen is connected to one of its outputs.
#[cfg(any(not(windows), test))]
struct Gpu {
    nvidia: bool,
    screen: bool,
}

/// V118-14 Whether NVIDIA's card only stands by, so none of its workarounds apply: a laptop in
/// Ubuntu's or Mint's "on-demand" (or power saving) mode, all screens on the other card, and
/// the app not sent to NVIDIA by hand (`offload`). `prime` is `/etc/prime-discrete`. Anything
/// unclear counts as NVIDIA drawing, as before: without its workarounds the window can stay
/// blank or the video green, with them needlessly on the page is drawn by the CPU.
#[cfg(any(not(windows), test))]
fn nvidia_stands_by(prime: Option<&str>, gpus: &[Gpu], offload: bool) -> bool {
    let mode = prime.map(str::trim);
    matches!(mode, Some("on-demand" | "off"))
        && !offload
        && gpus.iter().any(|g| !g.nvidia && g.screen)
        && !gpus.iter().any(|g| g.nvidia && g.screen)
}

/// L137 The variable to set to `1` for NVIDIA's driver, or `None`: on X11 WebKit's DMABUF
/// renderer off (blank or crashing windows), on Wayland the driver's explicit sync off
/// (protocol errors that close the app). A value the user set wins, as in L123.
#[cfg(any(not(windows), test))]
fn nvidia_switch(wayland: bool, dmabuf_set: bool, sync_set: bool) -> Option<&'static str> {
    match wayland {
        false if !dmabuf_set => Some(DMABUF_OFF),
        true if !sync_set => Some(NV_EXPLICIT_SYNC_OFF),
        _ => None,
    }
}

/// V117-01 Whether to keep DMA-BUF out of WebKit's video sink for NVIDIA's driver (X11 and
/// Wayland): only when the user hasn't set the switch (theirs wins, `0` included). The .deb on
/// the system's GStreamer 1.28 showed a green picture where the AppImage (its own 1.24) played
/// (Quadro P2200, driver 580, WebKitGTK 2.52.6, Hyprland). 1.28's `glupload` tries a new
/// udmabuf method before GL memory: each raw I420/NV12 frame from the software decoder
/// (avdec_h264) is copied into a linear udmabuf and handed on as DMA-BUF, which NVIDIA's
/// driver imports for YUV only as an external texture (WebKit bug 260654: green). Without
/// DMA-BUF in the sink's caps the frames go up as GL textures, as with 1.24.
///
/// V118-08 That switch alone left the picture green on 1.28.2 (the same tester, 0.1.16): the
/// GL upload also offers the decoder a udmabuf pool, whatever the sink takes, and imports
/// those frames itself. So by GStreamer's version: from 1.28.9 its own switch turns udmabuf
/// off, and the 1.28 (and 1.29) before it go without the GL sink, at more CPU. Older ones have
/// no udmabuf. A video switch the user set wins over all of them
/// (`WEBKIT_GST_DISABLE_GL_SINK=0 cyex-deck` starts without ours).
///
/// V118-28 Those versions now go without the DMABUF renderer instead: with it off (and the sink
/// switch on, as here) the picture was right on that tester's card, while the GL sink's switch
/// was never tried on NVIDIA. The page is then drawn by the CPU. Whoever sets the renderer's
/// switch themselves (`WEBKIT_DISABLE_DMABUF_RENDERER=0`) gets V118-08's choice.
#[cfg(any(not(windows), test))]
fn nvidia_video_switches(gstreamer: Option<(u32, u32, u32)>, set: impl Fn(&str) -> bool) -> Vec<&'static str> {
    if [DMABUF_SINK_OFF, GL_SINK_OFF, UDMABUF_OFF].into_iter().any(&set) {
        return Vec::new();
    }
    match gstreamer {
        Some(v) if v >= (1, 29, 3) || ((1, 28, 9)..(1, 29, 0)).contains(&v) => vec![DMABUF_SINK_OFF, UDMABUF_OFF],
        Some(v) if v >= (1, 28, 0) && set(DMABUF_OFF) => vec![DMABUF_SINK_OFF, GL_SINK_OFF],
        Some(v) if v >= (1, 28, 0) => vec![DMABUF_SINK_OFF, DMABUF_OFF],
        _ => vec![DMABUF_SINK_OFF],
    }
}

/// V118-43 Whether WebKit's DMABUF renderer runs this driver out of open files, which stops the page
/// for good. NVIDIA's driver up to its 580 branch keeps one file open for each further
/// `eglWaitSync` on a context before the next fence is made, and WebKitGTK before 2.54.4 waits once
/// for every tile the GPU painted, so two or more in a frame leak. A chat of moving emotes paints tiles
/// with every frame; once the open files we allow (L143) are gone, the page's main thread waits in the
/// driver without end. WebKit bug 332147 (skips the wait, 2.54.4). The
/// drivers: 580.82 to 580.196.07 leak, 590.48.01, 595.58.03, 595.91.07 and 615.71.09 don't (measured
/// with both kernel modules, github.com/unslothai/unsloth/pull/19186); older branches weren't measured
/// and count as leaking. Not simply every driver: 595.91.07 is reported to keep a core busy without
/// GPU drawing. `None`: unknown, so nothing. `CPU_PAINT` leaves no tile painted by the GPU, so nothing to
/// wait for; if a page still hangs, the next start goes without the renderer (V118-29), which makes no
/// fence at all.
#[cfg(any(not(windows), test))]
fn leaks_fences(driver: Option<&str>, webkit: (u32, u32, u32)) -> bool {
    let mut parts = driver.unwrap_or_default().trim().split('.').map(|p| p.parse::<u32>().ok());
    let version = (parts.next().flatten(), parts.next().flatten().unwrap_or(0));
    matches!(version, (Some(branch), minor) if (branch, minor) < (590, 48)) && webkit < (2, 54, 4)
}

/// V117-01 The `--diagnose` line for the switches the app set itself (`set` = their names), in
/// words, so the debug report's redaction (long runs) keeps it readable.
#[cfg(any(not(windows), test))]
fn workaround_line(set: &[&str]) -> String {
    let words: Vec<&str> = set
        .iter()
        .map(|v| match *v {
            DMABUF_OFF => "web view without DMA-BUF renderer (page drawn by the CPU)",
            NV_EXPLICIT_SYNC_OFF => "NVIDIA explicit sync off",
            DMABUF_SINK_OFF => "NVIDIA video without DMA-BUF (green picture fix)",
            GL_SINK_OFF => "NVIDIA video without the GL sink (green picture fix for GStreamer 1.28)",
            UDMABUF_OFF => "GStreamer without udmabuf (green picture fix)",
            CPU_PAINT => "page painted by the CPU (NVIDIA fence leak)",
            other => other,
        })
        .collect();
    if words.is_empty() {
        "workarounds set by the app: none".into()
    } else {
        format!("workarounds set by the app: {} (to undo a video one, start with WEBKIT_GST_DISABLE_GL_SINK=0; any other, with its switch set to 0)", words.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DMABUF_OFF, DMABUF_SINK_OFF, GL_SINK_OFF, NV_EXPLICIT_SYNC_OFF, UDMABUF_OFF, dmabuf_off, leaks_fences, nvidia, nvidia_stands_by, nvidia_switch,
        nvidia_video_switches, virtio_without_3d,
        workaround_line,
    };

    #[test]
    fn v117_01_nvidia_keeps_dmabuf_out_of_the_video_sink_unless_the_user_set_it() {
        assert_eq!(nvidia_video_switches(Some((1, 24, 2)), |_| false), [DMABUF_SINK_OFF]);
        assert_eq!(DMABUF_SINK_OFF, "WEBKIT_GST_DMABUF_SINK_DISABLED");
        // Theirs wins: `WEBKIT_GST_DMABUF_SINK_DISABLED=0` turns the fix off.
        assert!(nvidia_video_switches(Some((1, 24, 2)), |s| s == DMABUF_SINK_OFF).is_empty());
    }

    /// The Mint tester: GStreamer 1.28.2, 0.1.16 with the switch above, still green.
    #[test]
    fn v118_08_gstreamer_1_28_needs_more_than_the_dmabuf_switch() {
        let on = |v| nvidia_video_switches(v, |_| false);
        assert_eq!((GL_SINK_OFF, UDMABUF_OFF), ("WEBKIT_GST_DISABLE_GL_SINK", "GST_DISABLE_UDMABUF"));
        for v in [(1, 28, 0), (1, 28, 2), (1, 28, 8), (1, 29, 1), (1, 29, 2)] {
            // V118-28 What the tester's card proved, unless the user chose the renderer.
            assert_eq!(on(Some(v)), [DMABUF_SINK_OFF, DMABUF_OFF], "{v:?}");
            assert_eq!(nvidia_video_switches(Some(v), |s| s == DMABUF_OFF), [DMABUF_SINK_OFF, GL_SINK_OFF], "{v:?}");
        }
        for v in [(1, 28, 9), (1, 28, 12), (1, 29, 3), (1, 30, 0), (2, 0, 0)] {
            assert_eq!(on(Some(v)), [DMABUF_SINK_OFF, UDMABUF_OFF], "{v:?}");
        }
        for v in [None, Some((1, 22, 0)), Some((1, 26, 11))] {
            assert_eq!(on(v), [DMABUF_SINK_OFF], "{v:?}");
        }
        for theirs in [DMABUF_SINK_OFF, GL_SINK_OFF, UDMABUF_OFF] {
            assert!(nvidia_video_switches(Some((1, 28, 2)), |s| s == theirs).is_empty(), "{theirs}");
        }
    }

    #[test]
    fn v118_43_drivers_before_590_48_leak_fences_until_webkit_2_54_4() {
        // The Mint tester, and Ubuntu 22.04's WebKit.
        assert!(leaks_fences(Some("580.196.07\n"), (2, 52, 6)));
        assert!(leaks_fences(Some("580.173.02"), (2, 50, 4)));
        assert!(leaks_fences(Some("535.309.01"), (2, 54, 3)));
        assert!(!leaks_fences(Some("580.196.07"), (2, 54, 4)));
        assert!(leaks_fences(Some("590.44.01"), (2, 52, 6)));
        assert!(!leaks_fences(Some("590.48.01"), (2, 52, 6)));
        assert!(!leaks_fences(Some("595.91.07"), (2, 52, 6)));
        assert!(!leaks_fences(Some("615.71.09"), (2, 52, 6)));
        for unknown in [None, Some(""), Some("nvidia")] {
            assert!(!leaks_fences(unknown, (2, 52, 6)));
        }
    }

    #[test]
    fn v117_01_the_diagnose_line_names_each_workaround_in_words() {
        assert_eq!(workaround_line(&[]), "workarounds set by the app: none");
        let line = workaround_line(&[NV_EXPLICIT_SYNC_OFF, DMABUF_SINK_OFF]);
        assert!(line.contains("NVIDIA explicit sync off, NVIDIA video without DMA-BUF"), "{line}");
        // The names stay in words; only the hint on undoing them names a switch.
        assert!(!line.split(" (to undo").next().unwrap_or_default().contains("WEBKIT_"), "{line}");
        assert!(workaround_line(&[DMABUF_OFF]).contains("web view without DMA-BUF renderer"));
    }

    #[test]
    fn l123_dmabuf_goes_off_only_without_a_render_node() {
        assert!(dmabuf_off(0, None));
        assert!(!dmabuf_off(1, None));
        assert!(!dmabuf_off(2, None));
    }

    #[test]
    fn v118_18_a_virtual_card_without_3d_is_no_gpu() {
        assert!(virtio_without_3d("0100000000000000000000000000110010000000\n"));
        assert!(!virtio_without_3d("1100000000000000000000000000110010000000\n"));
        assert!(!virtio_without_3d(""));
    }

    #[test]
    fn l123_the_users_own_value_wins() {
        assert!(!dmabuf_off(0, Some("0")));
        assert!(!dmabuf_off(0, Some("1")));
        assert!(!dmabuf_off(0, Some("")));
    }

    fn card(vendor: &str, driver: Option<&str>) -> (String, Option<String>) {
        (vendor.to_owned(), driver.map(str::to_owned))
    }

    #[test]
    fn l137_only_nvidias_own_driver_counts() {
        assert!(nvidia(&[card("0x10de\n", Some("nvidia"))]));
        assert!(nvidia(&[card("0x8086\n", Some("i915")), card("0x10DE", Some("nvidia"))]));
        assert!(!nvidia(&[card("0x10de\n", Some("nouveau"))]));
        assert!(!nvidia(&[card("0x10de\n", None)]));
        assert!(!nvidia(&[card("0x1002\n", Some("amdgpu"))]));
        assert!(!nvidia(&[]));
    }

    #[test]
    fn v118_14_a_hybrid_laptop_keeps_gpu_drawing_while_nvidia_stands_by() {
        let gpu = |nvidia, screen| super::Gpu { nvidia, screen };
        let laptop = [gpu(false, true), gpu(true, false)];
        assert!(nvidia_stands_by(Some("on-demand\n"), &laptop, false));
        assert!(nvidia_stands_by(Some("off"), &laptop, false));
        // NVIDIA mode, sent to NVIDIA by hand, or a system that doesn't say: as before.
        assert!(!nvidia_stands_by(Some("on"), &laptop, false));
        assert!(!nvidia_stands_by(Some("on-demand"), &laptop, true));
        assert!(!nvidia_stands_by(None, &laptop, false));
        // A screen on the NVIDIA card (a desktop with both, or an external one), or none seen.
        assert!(!nvidia_stands_by(Some("on-demand"), &[gpu(false, true), gpu(true, true)], false));
        assert!(!nvidia_stands_by(Some("on-demand"), &[gpu(false, false), gpu(true, true)], false));
        assert!(!nvidia_stands_by(Some("on-demand"), &[gpu(false, false), gpu(true, false)], false));
        assert!(!nvidia_stands_by(Some("on-demand"), &[gpu(true, false)], false));
    }

    #[test]
    fn l137_x11_turns_dmabuf_off_wayland_explicit_sync() {
        assert_eq!(nvidia_switch(false, false, false), Some(DMABUF_OFF));
        assert_eq!(nvidia_switch(true, false, false), Some(NV_EXPLICIT_SYNC_OFF));
    }

    #[test]
    fn l137_the_users_own_value_wins() {
        assert_eq!(nvidia_switch(false, true, false), None);
        assert_eq!(nvidia_switch(true, false, true), None);
        assert_eq!(nvidia_switch(false, false, true), Some(DMABUF_OFF));
        assert_eq!(nvidia_switch(true, true, false), Some(NV_EXPLICIT_SYNC_OFF));
    }
}
