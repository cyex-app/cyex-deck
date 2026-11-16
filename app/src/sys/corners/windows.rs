//! The Windows side of `corners` (L1).

/// V105-18 Windows 11's small rounded corners (4 px) for pop-ups. Windows 10 ignores it.
pub fn small_corners(window: &tauri::WebviewWindow) {
    use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUNDSMALL, DwmSetWindowAttribute};
    let Ok(hwnd) = window.hwnd() else { return };
    let pref = DWMWCP_ROUNDSMALL;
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
