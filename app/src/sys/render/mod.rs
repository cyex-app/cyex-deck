//! L123 L124 The web engine's renderer on Linux, chosen at the top of `main` so the web
//! processes inherit it. Windows: WebView2 chooses its own; nothing is set and pages keep
//! view transitions.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

#[cfg(not(windows))]
pub use imp::page_cross_fades;
pub use imp::tune_renderer;

/// WebKitGTK's switch for its DMABUF renderer: set to anything but `0`, the renderer is off.
#[cfg(not(windows))]
const DMABUF_OFF: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
/// WebKitGTK's switch for accelerated compositing, read the same way.
#[cfg(not(windows))]
const COMPOSITING_OFF: &str = "WEBKIT_DISABLE_COMPOSITING_MODE";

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

/// L124 Whether pages may run `document.startViewTransition`: not while WebKit's DMABUF
/// renderer or its compositing is off, where the first one crashes the app process (null
/// pointer in libwebkit2gtk under the run loop, 2.52.6; the theme switch's cross-fade).
#[cfg(any(not(windows), test))]
fn view_transitions(dmabuf: Option<&str>, compositing: Option<&str>) -> bool {
    let off = |v: Option<&str>| v.is_some_and(|v| v != "0");
    !off(dmabuf) && !off(compositing)
}

#[cfg(test)]
mod tests {
    use super::{dmabuf_off, view_transitions};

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

    #[test]
    fn l124_no_view_transitions_with_the_renderer_or_compositing_off() {
        assert!(view_transitions(None, None));
        assert!(view_transitions(Some("0"), Some("0")));
        assert!(!view_transitions(Some("1"), None));
        assert!(!view_transitions(Some(""), None));
        assert!(!view_transitions(None, Some("1")));
    }
}
