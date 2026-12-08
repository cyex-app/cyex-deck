//! L123 L137 The web engine's renderer on Linux, chosen at the top of `main` so the web
//! processes inherit it. Windows: WebView2 chooses its own; nothing is set. L144 Pages on Linux
//! never get view transitions (`Platform::linux`).

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::tune_renderer;

/// WebKitGTK's switch for its DMABUF renderer: set to anything but `0`, the renderer is off.
#[cfg(any(not(windows), test))]
const DMABUF_OFF: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
/// L137 The NVIDIA driver's switch for explicit sync on Wayland.
#[cfg(any(not(windows), test))]
const NV_EXPLICIT_SYNC_OFF: &str = "__NV_DISABLE_EXPLICIT_SYNC";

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

#[cfg(test)]
mod tests {
    use super::{DMABUF_OFF, NV_EXPLICIT_SYNC_OFF, dmabuf_off, nvidia, nvidia_switch};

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
