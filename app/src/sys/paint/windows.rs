//! The Windows side of `paint` (L1); the API and docs are in `mod.rs`.

use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
    COREWEBVIEW2_PROCESS_FAILED_REASON, COREWEBVIEW2_PROCESS_KIND, COREWEBVIEW2_PROCESS_KIND_RENDERER,
    ICoreWebView2Environment13, ICoreWebView2ProcessExtendedInfoCollection, ICoreWebView2ProcessFailedEventArgs2,
};
use webview2_com::{GetProcessExtendedInfosCompletedHandler, ProcessFailedEventHandler, take_pwstr};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Power::{POWERBROADCAST_SETTING, RegisterPowerSettingNotification};
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::System::Threading::{
    INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_WINDOW_HANDLE, GetForegroundWindow, IsIconic, IsWindowVisible, PBT_APMRESUMEAUTOMATIC,
    PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE,
    WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::core::{BOOL, GUID, Interface, PWSTR};

use super::{Failure, Notice, notify};

/// GUID_CONSOLE_DISPLAY_STATE (SystemServices, a feature this app doesn't build).
/// Its data: 0 off, 1 on, 2 dimmed.
const CONSOLE_DISPLAY_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);

fn failure(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> Failure {
    match kind {
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => Failure::RenderExited,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => Failure::Unresponsive,
        COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => Failure::GpuExited,
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => Failure::BrowserExited,
        other => Failure::Other(other.0),
    }
}

/// Where the app's own pages come from.
const APP_PAGES: &str = "http://tauri.localhost";

/// The web engine, for the log.
pub const ENGINE: &str = "WebView2";
/// V118-10 WebView2 reports a hung renderer (`ProcessFailed`, UNRESPONSIVE) only once the user
/// clicks or types into it (90 s of an endless loop: nothing), so the watchdog restarts it here
/// too. Not in debug builds: a page stopped at a breakpoint looks the same.
pub const RESTARTS_HUNG: bool = !cfg!(debug_assertions);
/// L145 L146 The once-a-tick script to a page nobody looks at and held players: Linux only.
pub const WATCHES_PROCESS: bool = false;

/// L163 Not used on Windows (no hang restarts there).
pub fn web_process_on_disk() -> bool {
    false
}

/// V118-10 Ends the renderer that draws the app's own pages (a reload would wait for the hung
/// one; DevTools' `Page.crash` needs its main thread); `RenderExited` then reloads every window
/// it drew. Twitch's pages keep theirs. Older runtimes without the call: nothing happens, and
/// the watchdog's next step is the app's restart.
pub fn restart_hung(window: &tauri::WebviewWindow) {
    let _ = window.with_webview(|w| {
        let Ok(env) = w.environment().cast::<ICoreWebView2Environment13>() else { return };
        let handler = GetProcessExtendedInfosCompletedHandler::create(Box::new(|res, infos| {
            res?;
            // SAFETY: plain COM reads of the live collection, on the UI thread.
            for pid in infos.map(|i| unsafe { app_renderers(&i) }).transpose()?.unwrap_or_default() {
                end(pid);
            }
            Ok(())
        }));
        // SAFETY: a plain COM call; WebView2 keeps the handler until it ran.
        if let Err(e) = unsafe { env.GetProcessExtendedInfos(&handler) } {
            eprintln!("paint: process list: {e}");
        }
    });
}

/// The renderers with a frame of the app's own pages.
///
/// # Safety
/// On the UI thread, with a live collection.
unsafe fn app_renderers(infos: &ICoreWebView2ProcessExtendedInfoCollection) -> windows::core::Result<Vec<u32>> {
    let mut out = Vec::new();
    // SAFETY: the caller's; every out pointer is a local.
    unsafe {
        let mut n = 0;
        infos.Count(&mut n)?;
        for i in 0..n {
            let info = infos.GetValueAtIndex(i)?;
            let process = info.ProcessInfo()?;
            let (mut kind, mut pid) = (COREWEBVIEW2_PROCESS_KIND::default(), 0i32);
            process.Kind(&mut kind)?;
            process.ProcessId(&mut pid)?;
            if kind != COREWEBVIEW2_PROCESS_KIND_RENDERER {
                continue;
            }
            let frames = info.AssociatedFrameInfos()?.GetIterator()?;
            let mut more = BOOL::default();
            frames.HasCurrent(&mut more)?;
            while more.as_bool() {
                let mut url = PWSTR::null();
                frames.GetCurrent()?.Source(&mut url)?;
                if take_pwstr(url).starts_with(APP_PAGES) {
                    out.extend(u32::try_from(pid).ok());
                    break;
                }
                frames.MoveNext(&mut more)?;
            }
        }
    }
    Ok(out)
}

/// Ends a process and waits (up to 2 s) until it is gone.
fn end(pid: u32) {
    // SAFETY: the handle is ours and closed once.
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
            let _ = TerminateProcess(h, 1);
            let _ = WaitForSingleObject(h, 2000);
            let _ = CloseHandle(h);
        }
    }
}

/// V118-10 Ends the app's own WebView2 browser process and what runs below it, when even the
/// browser doesn't answer: the next start would join it and hang the same way.
pub async fn end_browser(window: &tauri::WebviewWindow) {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let _ = window.with_webview(|w| {
        let mut pid = 0u32;
        // SAFETY: plain COM calls on the controller Tauri hands us, on the UI thread.
        let known = unsafe { w.controller().CoreWebView2().and_then(|core| core.BrowserProcessId(&mut pid)) };
        let _ = tx.send(known.map(|()| pid).unwrap_or(0));
    });
    let pid = tokio::time::timeout(std::time::Duration::from_secs(2), rx).await.ok().and_then(Result::ok).unwrap_or(0);
    if pid != 0 {
        crate::sys::webview_tree(pid).into_iter().for_each(end);
    }
}

/// V118-S3 Calls `f` once when the window's WebView2 browser process has ended. `ProcessFailed` says
/// that too, but not always for a minimized window: it stayed grey for a minute after its return.
pub fn on_browser_end(window: &tauri::WebviewWindow, f: impl FnOnce() + Send + 'static) {
    let _ = window.with_webview(|w| {
        let mut pid = 0u32;
        // SAFETY: plain COM calls on the controller Tauri hands us, on the UI thread.
        let known = unsafe { w.controller().CoreWebView2().and_then(|core| core.BrowserProcessId(&mut pid)) };
        if known.is_ok() {
            on_end(pid, f);
        }
    });
}

/// Calls `f` on a thread of its own once process `pid` has ended; never when it can't be opened.
fn on_end(pid: u32, f: impl FnOnce() + Send + 'static) {
    // SAFETY: plain call; the handle is closed below.
    let Ok(h) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else { return };
    let h = h.0 as usize;
    let started = std::thread::Builder::new().name("browser-end".into()).stack_size(64 * 1024).spawn(move || {
        let h = HANDLE(h as *mut _);
        // SAFETY: our own open handle, closed once after the wait.
        let ended = unsafe {
            let r = WaitForSingleObject(h, INFINITE);
            let _ = CloseHandle(h);
            r == WAIT_OBJECT_0
        };
        if ended {
            f();
        }
    });
    if let Err(e) = started {
        eprintln!("paint: browser watch: {e}");
    }
}

/// V118-S1 Browser processes on `folder` (a WebView2 data folder) whose app is gone: a start on
/// the same folder waits for them, or fails with "in use" (0x800700AA).
fn left_on(folder: &std::path::Path) -> Vec<u32> {
    let own = std::env::current_exe().ok().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned())).unwrap_or_default();
    let mut left = crate::sys::process::left_behind(&own, &crate::sys::processes());
    left.retain(|pid| crate::sys::browsers::command_line(*pid).is_some_and(|line| on_folder(&line, folder)));
    left
}

/// Whether a command line is that of a WebView2 browser process on `folder` itself (not on one below
/// or beside it). Its helpers (`--type=`) don't hold the folder; the crash handler outlives every quit.
fn on_folder(line: &str, folder: &std::path::Path) -> bool {
    if line.contains("--type=") {
        return false;
    }
    let want = format!("--user-data-dir=\"{}\\ebwebview\"", folder.to_string_lossy().trim_end_matches('\\').to_lowercase());
    // Without a space in the path there may be no quotes.
    let bare = want.replace('"', "");
    let line = line.to_lowercase();
    line.contains(&want) || line.split_whitespace().any(|a| a == bare)
}

/// V118-S1 Gives browser processes left on `folder` up to `wait` to end by themselves, then ends
/// them. Returns how many it ended. Nothing left (a normal start): one look at the process list.
pub fn clear_left_on(folder: &std::path::Path, wait: std::time::Duration) -> usize {
    let until = std::time::Instant::now() + wait;
    loop {
        let left = left_on(folder);
        if left.is_empty() {
            return 0;
        }
        if std::time::Instant::now() >= until {
            for pid in &left {
                crate::sys::webview_tree(*pid).into_iter().for_each(end);
            }
            return left.len();
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// V110-F01 Calls `f` with each `ProcessFailed` of this webview, with the reason and exit
/// code when the runtime has them (-1 when not). `f` runs on the UI thread.
pub fn on_process_failed(webview: &tauri::Webview, f: impl Fn(Failure, i32, i32) + Send + 'static) {
    let _ = webview.with_webview(move |w| {
        // SAFETY: plain COM calls on the controller Tauri hands us, on the UI thread.
        let Ok(core) = (unsafe { w.controller().CoreWebView2() }) else {
            return;
        };
        let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            // SAFETY: the args are live for this call; the out pointers are locals.
            unsafe { args.ProcessFailedKind(&mut kind)? };
            let (mut reason, mut code) = (COREWEBVIEW2_PROCESS_FAILED_REASON(-1), -1);
            if let Ok(args2) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
                // SAFETY: as above.
                unsafe {
                    let _ = args2.Reason(&mut reason);
                    let _ = args2.ExitCode(&mut code);
                }
            }
            f(failure(kind), reason.0, code);
            Ok(())
        }));
        let mut token = 0i64;
        // SAFETY: WebView2 keeps the handler alive for as long as the webview lives.
        if let Err(e) = unsafe { core.add_ProcessFailed(&handler, &mut token) } {
            eprintln!("paint: process failed handler: {e}");
        }
    });
}

/// V110-F01 The nudge: the webview's bounds one px narrower and back, its parent's
/// position again, and (unless the window is minimized or hidden) hidden and shown, so
/// WebView2 takes a new surface and frame clock. Runs on the UI thread.
pub fn nudge(webview: &tauri::Webview, done: impl FnOnce(Result<(), String>) + Send + 'static) {
    let sent = webview.with_webview(move |w| {
        let c = w.controller();
        // V110-F16 Every restoring call runs even when an earlier one failed, so a webview is
        // never left one px narrow or hidden; the first error is what comes back.
        let mut r: windows::core::Result<()> = Ok(());
        let mut keep = |x: windows::core::Result<()>| {
            if r.is_ok() {
                r = x;
            }
        };
        // SAFETY: plain COM calls on the controller Tauri hands us and plain reads of its
        // parent window, all on the UI thread; out pointers are locals.
        unsafe {
            let mut hwnd = HWND::default();
            keep(c.ParentWindow(&mut hwnd));
            let mut b = RECT::default();
            keep(c.Bounds(&mut b));
            if b.right - b.left > 1 {
                keep(c.SetBounds(RECT { right: b.right - 1, ..b }));
                keep(c.SetBounds(b));
            }
            keep(c.NotifyParentWindowPositionChanged());
            if !hwnd.is_invalid() && IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
                keep(c.SetIsVisible(false));
                keep(c.SetIsVisible(true));
            }
        }
        done(r.map_err(|e| e.to_string()));
    });
    if let Err(e) = sent {
        eprintln!("paint: nudge not sent: {e}");
    }
}

/// V118-22 Whether Windows is logging off or shutting down.
pub fn shutting_down() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
    // SAFETY: a plain query without pointers.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// V118-12 Linux only (see `Gate::wayland`).
pub fn on_wayland() -> bool {
    false
}

/// V118-12 Linux only: Windows' watchdog doesn't ask for input.
pub fn on_input(_window: &tauri::WebviewWindow, _f: impl Fn() + Send + 'static) {}

/// V118-27 Linux only: here `watch_display` hears `WM_DISPLAYCHANGE`.
pub fn on_screens(_window: &tauri::WebviewWindow, _f: fn(&str)) {}

/// Shown, not minimized: Windows' own state, readable from any thread.
pub fn shown(window: &tauri::Window) -> bool {
    let Ok(hwnd) = window.hwnd() else { return false };
    // SAFETY: only reads the state of a live window.
    unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() }
}

/// Whether the window should be sending frames now: shown (L74 Wayland narrows this).
pub fn painting(window: &tauri::Window) -> bool {
    shown(window)
}

/// The window the user works in now.
pub fn foreground(window: &tauri::Window) -> bool {
    let Ok(hwnd) = window.hwnd() else { return false };
    // SAFETY: takes nothing, returns a handle that is only compared.
    unsafe { GetForegroundWindow() == hwnd }
}

/// V110-F03 Asks Windows to tell the main window when the monitor turns on or off and
/// when the session is locked or unlocked. Both end with the window.
pub fn watch_display(window: &tauri::WebviewWindow) {
    let Ok(hwnd) = window.hwnd() else { return };
    // SAFETY: a live top-level window handle; the GUID outlives the call. The handles
    // returned live as long as the window, which is the app's.
    unsafe {
        if let Err(e) = RegisterPowerSettingNotification(
            HANDLE(hwnd.0),
            &CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        ) {
            eprintln!("paint: monitor notices: {e}");
        }
        if let Err(e) = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) {
            eprintln!("paint: session notices: {e}");
        }
    }
}

/// V110-F02/F03 Called by the window subclass (`frame`) for every message, before it
/// goes on. Only reads; never answers a message.
pub fn on_message(msg: u32, wparam: WPARAM, lparam: LPARAM) {
    let notice = match msg {
        WM_DISPLAYCHANGE => Some(Notice::DisplayChanged),
        WM_DPICHANGED => Some(Notice::DpiChanged),
        WM_ENTERSIZEMOVE => Some(Notice::SizeMoveStart),
        WM_EXITSIZEMOVE => Some(Notice::SizeMoveEnd),
        WM_WTSSESSION_CHANGE => match wparam.0 as u32 {
            WTS_SESSION_LOCK => Some(Notice::Lock),
            WTS_SESSION_UNLOCK => Some(Notice::Unlock),
            _ => None,
        },
        WM_POWERBROADCAST => match wparam.0 as u32 {
            PBT_APMSUSPEND => Some(Notice::Suspend),
            PBT_APMRESUMEAUTOMATIC => Some(Notice::Resume),
            PBT_POWERSETTINGCHANGE if lparam.0 != 0 => {
                // SAFETY: for PBT_POWERSETTINGCHANGE, lparam points to a
                // POWERBROADCAST_SETTING valid for this call; the data is read only
                // when it holds at least one byte.
                let s = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
                (s.PowerSetting == CONSOLE_DISPLAY_STATE && s.DataLength >= 1).then(|| match s.Data[0] {
                    0 => Notice::MonitorOff,
                    _ => Notice::MonitorOn,
                })
            }
            _ => None,
        },
        _ => None,
    };
    if let Some(n) = notice {
        notify(n);
    }
}

#[cfg(test)]
mod tests {
    use super::{on_end, on_folder};
    use std::path::Path;
    use std::time::Duration;

    #[test]
    fn v118_s3_the_end_of_a_process_is_noticed() {
        let mut child = std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        on_end(child.id(), move || tx.send(()).unwrap());
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "it still runs");
        child.kill().unwrap();
        rx.recv_timeout(Duration::from_secs(10)).expect("told");
        let _ = child.wait();
    }

    #[test]
    fn v118_s1_a_browser_is_matched_by_its_whole_folder() {
        let dir = Path::new(r"C:\Users\Me\AppData\Local\cyex.deck");
        let line = |d: &str| format!(r#""C:\x\msedgewebview2.exe" --embedded-browser-webview=1 --user-data-dir="{d}" --lang=en"#);
        assert!(on_folder(&line(r"C:\Users\Me\AppData\Local\cyex.deck\EBWebView"), dir));
        assert!(on_folder(&line(r"c:\users\me\appdata\local\CYEX.deck\EBWebView"), dir));
        assert!(on_folder(r"x.exe --user-data-dir=C:\Users\Me\AppData\Local\cyex.deck\EBWebView --lang=en", dir));
        let dir_line = line(r"C:\Users\Me\AppData\Local\cyex.deck\EBWebView");
        assert!(!on_folder(&format!("{dir_line} --type=crashpad-handler"), dir));
        // A sign-in window's profile below it, another app, a longer name.
        assert!(!on_folder(&line(r"C:\Users\Me\AppData\Local\cyex.deck\twitch\EBWebView"), dir));
        assert!(!on_folder(&line(r"C:\Users\Me\AppData\Local\other\EBWebView"), dir));
        assert!(!on_folder(&line(r"C:\Users\Me\AppData\Local\cyex.deck2\EBWebView"), dir));
    }
}
