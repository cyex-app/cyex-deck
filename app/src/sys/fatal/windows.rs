//! The Windows side of `fatal` (L1).

pub fn show(title: &str, text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW,
    };
    use windows::core::HSTRING;

    let (text, title) = (HSTRING::from(text), HSTRING::from(title));
    // SAFETY: two valid wide strings that outlive the call, no owner window.
    let _ = unsafe { MessageBoxW(None, &text, &title, MB_OK | MB_ICONERROR | MB_SETFOREGROUND) };
}
