//! The Windows side of `corners` (L1).

/// V117-23 Windows 11's frame corners for the look; pop-ups (`None`) always use the small
/// frame. Windows 10 ignores the preference.
pub fn set_corners(window: &tauri::WebviewWindow, look: Option<cyex_settings::schema::Corners>) {
    use cyex_settings::schema::Corners;
    use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT, DWMWCP_ROUND, DWMWCP_ROUNDSMALL, DwmSetWindowAttribute};
    let Ok(hwnd) = window.hwnd() else { return };
    let pref = match look {
        None => DWMWCP_ROUNDSMALL,
        Some(Corners::Sharp) => DWMWCP_DEFAULT,
        Some(Corners::Rounded) => DWMWCP_ROUND,
    };
    // SAFETY: a live window handle and a 4-byte value of the attribute's type.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&pref).cast(),
            std::mem::size_of_val(&pref) as u32,
        )
    };
}
