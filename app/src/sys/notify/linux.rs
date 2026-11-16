//! The Linux side of `notify` (L1).

use super::{Click, Toast};

// L1 stub: org.freedesktop.Notifications over D-Bus (zbus): summary, body, icon, one action, ActionInvoked.
pub fn show(_toast: &Toast<'_>, _on_click: impl Fn(Click) + Send + 'static) -> Result<(), String> {
    Ok(())
}
