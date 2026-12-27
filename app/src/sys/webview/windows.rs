//! The Windows side of `webview` (L1): WebView2 calls. Docs of each call are here; the list is in `mod.rs`.

/// Asks the window's WebView2 to give memory back while it's hidden or minimized, and to
/// go back to normal once it's shown. Older WebView2 runtimes without it are left alone.
/// V107-H1 Also hides the WebView itself: WebView2 doesn't notice a minimized window, so
/// the page kept `visibilityState` "visible" and drew on. Hidden, it stops drawing, the
/// page sees `hidden` (players drop their quality after a minute, timers rest) and sound
/// plays on.
pub fn low_memory(window: &tauri::WebviewWindow, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        ICoreWebView2_19,
    };
    use windows::core::Interface;

    let level = if low {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    let _ = window.with_webview(move |w| {
        // SAFETY: plain COM calls on the controller Tauri hands us, on the UI thread.
        let controller = w.controller();
        // SAFETY: as above.
        if let Err(e) = unsafe { controller.SetIsVisible(!low) } {
            eprintln!("sys: webview visibility: {e}");
        }
        let set = unsafe { controller.CoreWebView2() }
            .and_then(|core| core.cast::<ICoreWebView2_19>())
            .and_then(|core| unsafe { core.SetMemoryUsageTargetLevel(level) });
        if let Err(e) = set {
            eprintln!("sys: memory level: {e}");
        }
    });
}

/// V1051-01 Lets the app's pages pick a speaker (`setSinkId`). Chromium only lists speakers
/// and allows the choice while the page may use the microphone, so `sound::permit` sets that
/// permission for the app's own origin around each pick, and back to the default after.
/// Nothing asks for the microphone. `done` runs once WebView2 has it, never on a failure.
pub fn allow_speaker_choice(window: &tauri::WebviewWindow, allow: bool, done: impl FnOnce() + Send + 'static) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        COREWEBVIEW2_PERMISSION_STATE_DEFAULT, ICoreWebView2_13, ICoreWebView2Profile4,
    };
    use webview2_com::SetPermissionStateCompletedHandler;
    use windows::core::{HSTRING, Interface};

    let Ok(url) = window.url() else { return };
    let origin = HSTRING::from(url.origin().ascii_serialization());
    let state = if allow {
        COREWEBVIEW2_PERMISSION_STATE_ALLOW
    } else {
        COREWEBVIEW2_PERMISSION_STATE_DEFAULT
    };
    let _ = window.with_webview(move |w| {
        let handler = SetPermissionStateCompletedHandler::create(Box::new(move |r| {
            if r.is_ok() {
                done();
            } else {
                eprintln!("sys: speaker choice: {r:?}");
            }
            Ok(())
        }));
        // SAFETY: plain COM calls on the controller Tauri hands us, on the UI thread.
        let set = unsafe { w.controller().CoreWebView2() }
            .and_then(|core| core.cast::<ICoreWebView2_13>())
            .and_then(|core| unsafe { core.Profile() })
            .and_then(|profile| profile.cast::<ICoreWebView2Profile4>())
            .and_then(|profile| unsafe {
                profile.SetPermissionState(COREWEBVIEW2_PERMISSION_KIND_MICROPHONE, &origin, state, &handler)
            });
        if let Err(e) = set {
            eprintln!("sys: speaker choice: {e}");
        }
    });
}

/// L163 Linux only (the watchdog's GTK note); WebView2 reports hangs itself.
pub fn script_note() -> String {
    String::new()
}

/// V118-25 The watchdog's question to a page.
pub async fn probe(window: &tauri::WebviewWindow) -> bool {
    run_script(window, "1").await.is_some()
}

/// V118-25 Only WebKitGTK's watchdog counts late answers.
pub fn last_probe_reply() -> Option<std::time::Instant> {
    None
}

/// V1051-02 Runs a script in a window's page and returns its result as JSON text, or `None`.
/// The result is never logged (it can hold a token).
pub async fn run_script(window: &tauri::WebviewWindow, script: impl AsRef<str> + Send + 'static) -> Option<String> {
    use std::sync::Mutex;
    use webview2_com::ExecuteScriptCompletedHandler;
    use windows::core::HSTRING;

    let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
    let tx = Mutex::new(Some(tx));
    window
        .with_webview(move |w| {
            // SAFETY: plain COM calls on the controller Tauri hands us, on the UI thread.
            let core = unsafe { w.controller().CoreWebView2() };
            let handler = ExecuteScriptCompletedHandler::create(Box::new(move |res, json| {
                let tx = tx.lock().unwrap_or_else(|p| p.into_inner()).take();
                if let Some(tx) = tx {
                    let _ = tx.send(res.is_ok().then_some(json));
                }
                Ok(())
            }));
            if let Ok(core) = core {
                // SAFETY: the script string and handler outlive the call.
                let _ = unsafe { core.ExecuteScript(&HSTRING::from(script.as_ref()), &handler) };
            }
        })
        .ok()?;
    tokio::time::timeout(std::time::Duration::from_secs(2), rx)
        .await
        .ok()?
        .ok()?
}

/// V1051-02 Calls `f` when the page asks to close its window (`window.close()`).
pub fn on_page_close(window: &tauri::WebviewWindow, f: impl Fn() + Send + 'static) {
    use webview2_com::WindowCloseRequestedEventHandler;

    let _ = window.with_webview(move |w| {
        // SAFETY: plain COM calls on the controller Tauri hands us, on the UI thread.
        let Ok(core) = (unsafe { w.controller().CoreWebView2() }) else {
            return;
        };
        let handler = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            f();
            Ok(())
        }));
        let mut token = 0i64;
        // SAFETY: WebView2 keeps the handler alive for as long as the page lives.
        let _ = unsafe { core.add_WindowCloseRequested(&handler, &mut token) };
    });
}

/// V1051-03 Empties WebView2's disk cache (emotes, badges, paints). The app's windows share
/// one profile, so clearing it from any window clears it for all.
pub async fn clear_picture_cache(window: &tauri::WebviewWindow) -> Result<(), String> {
    use std::sync::Mutex;
    use webview2_com::ClearBrowsingDataCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE, ICoreWebView2Profile2, ICoreWebView2_13,
    };
    use windows::core::Interface;

    let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
    let tx = Mutex::new(Some(tx));
    window
        .with_webview(move |w| {
            let finish = move |r: Result<(), String>| {
                if let Some(tx) = tx.lock().unwrap_or_else(|p| p.into_inner()).take() {
                    let _ = tx.send(r);
                }
            };
            // SAFETY: plain COM calls on the controller Tauri hands us, on the UI thread.
            let profile = unsafe { w.controller().CoreWebView2() }
                .and_then(|core| core.cast::<ICoreWebView2_13>())
                .and_then(|core| unsafe { core.Profile() })
                .and_then(|p| p.cast::<ICoreWebView2Profile2>());
            let profile = match profile {
                Ok(p) => p,
                Err(_) => return finish(Err("This WebView2 can’t clear its cache.".into())),
            };
            let done = std::sync::Arc::new(Mutex::new(Some(finish)));
            let on_done = done.clone();
            let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |res| {
                if let Some(f) = on_done.lock().unwrap_or_else(|p| p.into_inner()).take() {
                    f(res.map_err(|e| e.to_string()));
                }
                Ok(())
            }));
            // SAFETY: the handler outlives the call.
            let started = unsafe { profile.ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE, &handler) };
            if let Err(e) = started
                && let Some(f) = done.lock().unwrap_or_else(|p| p.into_inner()).take()
            {
                f(Err(e.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
    tokio::time::timeout(std::time::Duration::from_secs(15), rx)
        .await
        .map_err(|_| "Clearing took too long.".to_string())?
        .map_err(|_| "Clearing didn’t finish.".to_string())?
}

/// L80 Windows that open later join the main window's web process. Nothing to do here:
/// `--process-per-site` (`windows::BROWSER_ARGS`) already gives every app window one renderer.
pub fn share_process_of(_window: &tauri::WebviewWindow) {}

/// V118-26 Linux only: WebView2 says itself what a hung page did (`paint::Failure`).
pub fn on_steps(_window: &tauri::WebviewWindow, _f: fn(&str)) {}

/// L80 The builder as it is (see `share_process_of`).
pub fn in_shared_process(
    builder: tauri::WebviewWindowBuilder<'_, tauri::Wry, tauri::AppHandle>,
) -> tauri::WebviewWindowBuilder<'_, tauri::Wry, tauri::AppHandle> {
    builder
}

/// L80 Runs `f` where a new app window can join the shared web process. On Windows that is
/// right here: creating a window on the UI thread from a command deadlocks WebView2.
pub fn for_shared_process<R: Send + 'static>(
    app: &tauri::AppHandle,
    f: impl FnOnce(&tauri::AppHandle) -> R + Send + 'static,
) -> R {
    f(app)
}
