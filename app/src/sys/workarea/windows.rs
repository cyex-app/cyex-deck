//! The Windows side of `workarea` (L1); the API and docs are in `mod.rs`.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};

use super::{Rect, target};

fn rect(r: RECT) -> Rect {
    Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

/// Sizes `window` to its monitor's work area (`taskbar`) or the whole monitor.
pub fn set(window: &tauri::WebviewWindow, taskbar: bool) {
    let Ok(hwnd) = window.hwnd() else { return };
    let raw = hwnd.0 as isize;
    // The window's thread does the resize, as the other window calls here do.
    let _ = window.run_on_main_thread(move || {
        let hwnd = HWND(raw as _);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: reads the monitor of a live window into `info`, which is sized as the call requires.
        let ok = unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) }.as_bool();
        if !ok {
            return;
        }
        let r = target(rect(info.rcMonitor), rect(info.rcWork), taskbar);
        // SAFETY: moves a live window on its own thread; no activation, no z-order change.
        let _ = unsafe {
            SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOZORDER)
        };
    });
}
