//! The Linux side of `browsers` (L1).

use super::Launch;

// L1 stub: the top-most browser window (X11 stacking order; Wayland has none, so the default browser) and its /proc cmdline.
pub fn last_browser() -> Option<Launch> {
    None
}
