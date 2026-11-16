//! The Windows side of `notify` (L1): WinRT toasts.

use tauri_winrt_notification::{IconCrop, Toast as Winrt};

use super::{Click, Toast};

/// The installer gives the Start menu shortcut this id (tauri.conf `identifier`), which
/// Windows needs to show an app's toasts.
const APP_ID: &str = cyex_core::app::ID;

/// What the pop-up's button is called when it comes back as the activation argument.
const ACTION: &str = "action";

pub fn show(toast: &Toast<'_>, on_click: impl Fn(Click) + Send + 'static) -> Result<(), String> {
    let mut win = Winrt::new(app_id()).title(toast.title).sound(None).on_activated(move |arg| {
        // The body gives no argument; the button gives `ACTION`.
        on_click(if arg.as_deref() == Some(ACTION) { Click::Button } else { Click::Body });
        Ok(())
    });
    if let Some(label) = toast.button {
        win = win.add_button(label, ACTION);
    }
    if !toast.body.is_empty() {
        win = win.text1(toast.body);
    }
    if let Some(path) = toast.image {
        win = win.icon(path, IconCrop::Circular, "");
    }
    win.show().map_err(|e| e.to_string())
}

/// A build run from `target\` has no Start menu shortcut, so Windows wouldn't know the
/// app's id; borrow PowerShell's, as Tauri's own notification plugin does.
fn app_id() -> &'static str {
    let dev = std::env::current_exe()
        .ok()
        .is_some_and(|p| p.components().any(|c| c.as_os_str() == "target"));
    if dev { Winrt::POWERSHELL_APP_ID } else { APP_ID }
}
