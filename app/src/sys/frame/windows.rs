//! The Windows side of `frame` (L1); the API and docs are in `mod.rs`.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClientRect, GetWindowLongW, GetWindowRect, IsIconic, IsZoomed, MINMAXINFO,
    WM_ENDSESSION, WM_GETMINMAXINFO, WM_NCCALCSIZE, WM_NCDESTROY, WM_QUERYENDSESSION, WS_CAPTION,
};

use super::{Centi, SESSION_END, min_track, outer_min, pack, unpack};

/// Width and height of the window and of its client area now (physical px). Equal (no
/// frame) when minimized or when either can't be read.
fn sizes(hwnd: HWND) -> ((i32, i32), (i32, i32)) {
    let (mut outer, mut inner) = (RECT::default(), RECT::default());
    // SAFETY: only reads the rectangles of the live window this proc was called for.
    let ok = unsafe {
        !IsIconic(hwnd).as_bool()
            && GetWindowRect(hwnd, &mut outer).is_ok()
            && GetClientRect(hwnd, &mut inner).is_ok()
    };
    if !ok {
        return ((0, 0), (0, 0));
    }
    let size = |r: RECT| (r.right - r.left, r.bottom - r.top);
    (size(outer), size(inner))
}

// V106-01 user32's own export (Windows 10 1607+); the `windows` crate has it behind a
// feature this app doesn't build.
#[link(name = "user32")]
unsafe extern "system" {
    fn GetDpiForWindow(hwnd: HWND) -> u32;
}

/// "cyex", next to Tauri's own subclass on the same window.
const ID: usize = 0x6379_6578;

/// V103-14 Fullscreen covers the whole monitor, also from a maximized window. tao keeps a
/// window maximized in fullscreen and gives a maximized frameless window only the
/// monitor's work area, so the taskbar's strip stayed empty next to the stream. This
/// answers WM_NCCALCSIZE first while the window is maximized and has no caption, which
/// tao takes away only for fullscreen: the client area is then the whole window, which
/// tao sized to the monitor. V106-01 WM_GETMINMAXINFO gets the zoom minimum (`data`) on
/// top of tao's. V108-N21 WM_QUERYENDSESSION and WM_ENDSESSION tell the app Windows is
/// ending the session (`on_session_end`), after tao answered. V110-F02/F03 Display, power,
/// session and drag messages are passed to `paint` first. Every other message goes on
/// to tao as before.
unsafe extern "system" fn on_message(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: Windows calls this with a live window on the thread that owns it; the
    // calls only read the window's state or pass the message on. For WM_GETMINMAXINFO,
    // a non-null `lparam` points to the MINMAXINFO Windows passes with this message,
    // valid and writable for the duration of the call and not aliased by anything else.
    // V110-F02/F03 Display, power, session and drag notices; read only, the message goes on.
    crate::sys::paint::on_message(msg, wparam, lparam);
    unsafe {
        if msg == WM_NCCALCSIZE
            && wparam.0 != 0
            && IsZoomed(hwnd).as_bool()
            && (GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0) == 0
        {
            return LRESULT(0);
        }
        if msg == WM_GETMINMAXINFO && lparam.0 != 0 {
            // tao fills its own minimum first.
            let result = DefSubclassProc(hwnd, msg, wparam, lparam);
            let min = min_track(unpack(data), GetDpiForWindow(hwnd));
            if min != (0, 0) {
                // The minimum is for the client area; Windows applies it to the whole window.
                let (window, client) = sizes(hwnd);
                let (w, h) = outer_min(min, window, client);
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                info.ptMinTrackSize.x = info.ptMinTrackSize.x.max(w);
                info.ptMinTrackSize.y = info.ptMinTrackSize.y.max(h);
            }
            return result;
        }
        if msg == WM_QUERYENDSESSION || msg == WM_ENDSESSION {
            let result = DefSubclassProc(hwnd, msg, wparam, lparam);
            // Query: ending unless the answer was no. End: wparam says whether it ends.
            let ending = if msg == WM_QUERYENDSESSION { result.0 != 0 } else { wparam.0 != 0 };
            if let Some(f) = SESSION_END.get() {
                f(ending);
            }
            return result;
        }
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(on_message), ID);
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

/// Sets the subclass, or replaces its data on a window that has it.
fn subclass(window: &tauri::WebviewWindow, data: usize) {
    let Ok(hwnd) = window.hwnd() else { return };
    // A window handle can't cross threads; its number can.
    let raw = hwnd.0 as isize;
    // The main thread runs these in order, so `attach` comes before the first minimum.
    let _ = window.run_on_main_thread(move || {
        // SAFETY: runs on the thread that owns the window, as subclassing requires.
        // Setting it again only updates the same subclass's data.
        if !unsafe { SetWindowSubclass(HWND(raw as _), Some(on_message), ID, data) }.as_bool() {
            eprintln!("sys: window subclass not set");
        }
    });
}

pub fn attach(window: &tauri::WebviewWindow) {
    subclass(window, 0);
}

pub fn set_min(window: &tauri::WebviewWindow, min: Centi) {
    subclass(window, pack(min));
}

/// W1 Minimized and maximized as Windows has them now. tao sets its own maximized flag only
/// on WM_SIZE, after the move event of the same change, so a maximize was saved as a
/// normal rect the size of the monitor.
pub fn state(window: &tauri::Window) -> Option<(bool, bool)> {
    let hwnd = window.hwnd().ok()?;
    // SAFETY: only reads the state of a live window.
    Some(unsafe { (IsIconic(hwnd).as_bool(), IsZoomed(hwnd).as_bool()) })
}
