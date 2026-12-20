//! L123 L137 The web engine's renderer on Linux, chosen at the top of `main` so the web
//! processes inherit it. Windows: WebView2 chooses its own; nothing is set. L144 Pages on Linux
//! never get view transitions (`Platform::linux`).

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::tune_renderer;
#[cfg(not(windows))]
pub use imp::workarounds;
/// WebKitGTK's switch for its DMABUF renderer: set to anything but `0`, the renderer is off.
#[cfg(any(not(windows), test))]
const DMABUF_OFF: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
/// L137 The NVIDIA driver's switch for explicit sync on Wayland.
#[cfg(any(not(windows), test))]
const NV_EXPLICIT_SYNC_OFF: &str = "__NV_DISABLE_EXPLICIT_SYNC";
/// V117-01 WebKitGTK's switch that keeps DMA-BUF out of its GL video sink's caps (`1` or `true`).
#[cfg(any(not(windows), test))]
const DMABUF_SINK_OFF: &str = "WEBKIT_GST_DMABUF_SINK_DISABLED";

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

/// L137 Whether a DRM card is driven by NVIDIA's own driver: PCI vendor `0x10de` and the
/// device's driver link named `nvidia` (nouveau keeps WebKit's defaults). `cards` holds each
/// `/sys/class/drm/card*/device` as (vendor file, driver link name).
#[cfg(any(not(windows), test))]
fn nvidia(cards: &[(String, Option<String>)]) -> bool {
    cards.iter().any(|(vendor, driver)| {
        vendor.trim().eq_ignore_ascii_case("0x10de") && driver.as_deref() == Some("nvidia")
    })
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
#[cfg(any(not(windows), test))]
fn nvidia_video_switch(sink_set: bool) -> Option<&'static str> {
    (!sink_set).then_some(DMABUF_SINK_OFF)
}

/// V117-01 The `--diagnose` line for the switches the app set itself (`set` = their names), in
/// words, so the debug report's redaction (long runs) keeps it readable.
#[cfg(any(not(windows), test))]
fn workaround_line(set: &[&str]) -> String {
    let words: Vec<&str> = set
        .iter()
        .map(|v| match *v {
            DMABUF_OFF => "web view without DMA-BUF renderer",
            NV_EXPLICIT_SYNC_OFF => "NVIDIA explicit sync off",
            DMABUF_SINK_OFF => "NVIDIA video without DMA-BUF (green picture fix)",
            other => other,
        })
        .collect();
    if words.is_empty() {
        "workarounds set by the app: none".into()
    } else {
        format!("workarounds set by the app: {} (to undo one, start with its switch set to 0)", words.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DMABUF_OFF, DMABUF_SINK_OFF, NV_EXPLICIT_SYNC_OFF, dmabuf_off, nvidia, nvidia_switch, nvidia_video_switch,
        workaround_line,
    };

    #[test]
    fn v117_01_nvidia_keeps_dmabuf_out_of_the_video_sink_unless_the_user_set_it() {
        assert_eq!(nvidia_video_switch(false), Some(DMABUF_SINK_OFF));
        assert_eq!(DMABUF_SINK_OFF, "WEBKIT_GST_DMABUF_SINK_DISABLED");
        // Theirs wins: `WEBKIT_GST_DMABUF_SINK_DISABLED=0` turns the fix off.
        assert_eq!(nvidia_video_switch(true), None);
    }

    #[test]
    fn v117_01_the_diagnose_line_names_each_workaround_in_words() {
        assert_eq!(workaround_line(&[]), "workarounds set by the app: none");
        let line = workaround_line(&[NV_EXPLICIT_SYNC_OFF, DMABUF_SINK_OFF]);
        assert!(line.contains("NVIDIA explicit sync off, NVIDIA video without DMA-BUF"), "{line}");
        assert!(!line.contains("WEBKIT_"), "{line}");
        assert!(workaround_line(&[DMABUF_OFF]).contains("web view without DMA-BUF renderer"));
    }

    #[test]
    fn l123_dmabuf_goes_off_only_without_a_render_node() {
        assert!(dmabuf_off(0, None));
        assert!(!dmabuf_off(1, None));
        assert!(!dmabuf_off(2, None));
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
