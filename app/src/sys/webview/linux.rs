//! The Linux side of `webview` (L1, L15): WebKitGTK calls through `with_webview`, which hands
//! over the `webkit2gtk::WebView` on the GTK thread. Docs of each call are in `windows.rs`.
//! L52 Cookies and website data through WebKit's own managers: wry's cookie API drops a
//! domain cookie's leading dot. Never compiled on Windows; the logic these calls need is in
//! plain code elsewhere (`windows/cookies.rs`).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use javascriptcore::ValueExt;
use webkit2gtk::gio::Cancellable;
use webkit2gtk::glib::prelude::ObjectExt;
use webkit2gtk::{
    CookieManagerExt, DeviceInfoPermissionRequest, GeolocationPermissionRequest, MediaKeySystemPermissionRequest,
    NotificationPermissionRequest, PermissionRequest, PermissionRequestExt, SettingsExt, UserContentManagerExt, UserMediaPermissionRequest, WebViewExt, WebsiteData, WebsiteDataManagerExt, WebsiteDataManagerExtManual, WebsiteDataTypes, glib,
};

use super::{JarCookie, SameSite};

/// L134 Removes the media device API before any page script runs, in every frame: WebKit asks
/// the desktop's camera portal ("Allow app to use the camera?") from `enumerateDevices` and
/// `getUserMedia` themselves, before any permission request. Second layer behind the settings
/// in `no_capture`.
const NO_DEVICES: &str = "(() => { for (const o of [Navigator.prototype, navigator]) { try { Object.defineProperty(o, 'mediaDevices', { get: () => undefined, configurable: false }); } catch {} } for (const k of ['getUserMedia', 'webkitGetUserMedia']) { try { delete Navigator.prototype[k]; } catch {} } })();";

/// L134 The plugin that applies `no_capture` and `NO_DEVICES` to every webview.
pub fn no_capture_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("no-capture")
        .js_init_script_on_all_frames(NO_DEVICES)
        .on_webview_ready(|w| no_capture(&w))
        .build()
}

/// L134 The app never captures anything: no camera, microphone or screen, no device list, no
/// location, no web notifications (its own go through the desktop) and no DRM. Media
/// capture and WebRTC are off in every webview and those requests are refused, so neither the
/// app's pages nor a Twitch page can make the desktop ask for the camera. Other requests keep
/// WebKit's default.
fn no_capture(webview: &tauri::Webview) {
    let _ = webview.with_webview(|w| {
        let view = w.inner();
        if let Some(s) = view.settings() {
            s.set_enable_media_stream(false);
            s.set_enable_webrtc(false);
            s.set_enable_mock_capture_devices(false);
        }
        view.connect_permission_request(|_, req| {
            if refused(req) {
                req.deny();
                return true;
            }
            false
        });
    });
}

fn refused(req: &PermissionRequest) -> bool {
    req.is::<UserMediaPermissionRequest>()
        || req.is::<DeviceInfoPermissionRequest>()
        || req.is::<GeolocationPermissionRequest>()
        || req.is::<NotificationPermissionRequest>()
        || req.is::<MediaKeySystemPermissionRequest>()
}

/// L15 No memory level in WebKitGTK, so nothing to give back. The window is not hidden here:
/// GTK unmaps a minimized window's view, and WebKit reports `hidden` to the page by itself.
pub fn low_memory(_window: &tauri::WebviewWindow, _low: bool) {}

/// L15 WebKitGTK has no microphone-permission gate on `setSinkId`/`enumerateDevices` output
/// labels the way Chromium has, so there is nothing to allow; `done` runs at once. Whether
/// `setSinkId` exists at all is for the page to test (the picker hides when it doesn't).
pub fn allow_speaker_choice(_window: &tauri::WebviewWindow, _allow: bool, done: impl FnOnce() + Send + 'static) {
    done();
}

/// L163 When the last `run_script` was asked for, reached WebKit on the GTK thread, and got its
/// reply: ms on `clock_ms`, 0 = not yet. The watchdog's log tells a busy GTK main loop (asked,
/// never sent) from a web process that doesn't answer (sent, no reply).
static SCRIPT_ASKED: AtomicU64 = AtomicU64::new(0);
static SCRIPT_SENT: AtomicU64 = AtomicU64::new(0);
static SCRIPT_REPLIED: AtomicU64 = AtomicU64::new(0);

fn clock_ms() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    u64::try_from(START.get_or_init(std::time::Instant::now).elapsed().as_millis()).unwrap_or(u64::MAX).max(1)
}

/// V118-25 When the app's own page last answered a [`probe`], also one given up on.
static PROBE_REPLIED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// V118-25 The watchdog's question to an app page (never a sign-in or Twitch window: those have a
/// web process of their own). A page kept busy by a chat full of moving emotes answers after more
/// than the 2 s waited here; that answer still counts, see [`last_probe_reply`].
pub async fn probe(window: &tauri::WebviewWindow) -> bool {
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    SCRIPT_ASKED.store(clock_ms(), Ordering::Relaxed);
    let asked = window.with_webview(move |w| {
        SCRIPT_SENT.store(clock_ms(), Ordering::Relaxed);
        w.inner().evaluate_javascript("1", None, None, None::<&Cancellable>, move |res| {
            SCRIPT_REPLIED.store(clock_ms(), Ordering::Relaxed);
            if res.is_ok() {
                *PROBE_REPLIED.lock().unwrap_or_else(|p| p.into_inner()) = Some(std::time::Instant::now());
            }
            let _ = tx.send(res.is_ok());
        });
    });
    asked.is_ok() && tokio::time::timeout(Duration::from_secs(2), rx).await.is_ok_and(|r| r == Ok(true))
}

/// V118-25 The last answer to a probe, however late.
pub fn last_probe_reply() -> Option<std::time::Instant> {
    *PROBE_REPLIED.lock().unwrap_or_else(|p| p.into_inner())
}

/// L163 Where the last script stands, for the watchdog's "no answer" line.
pub fn script_note() -> String {
    let (now, asked, sent, replied) = (
        clock_ms(),
        SCRIPT_ASKED.load(Ordering::Relaxed),
        SCRIPT_SENT.load(Ordering::Relaxed),
        SCRIPT_REPLIED.load(Ordering::Relaxed),
    );
    script_state(now, asked, sent, replied)
}

/// The words of `script_note`, from the four clock readings.
fn script_state(now: u64, asked: u64, sent: u64, replied: u64) -> String {
    let ago = |t: u64| if t == 0 { "never".to_owned() } else { format!("{} ms ago", now.saturating_sub(t)) };
    let gtk = if sent < asked {
        format!("GTK loop: the last script, asked {}, never reached WebKit", ago(asked))
    } else {
        format!("GTK loop: the last script reached WebKit {} ms after the ask", sent - asked)
    };
    format!("{gtk}; last reply {}", ago(replied))
}

/// L15 Runs a script in the page (main world) and returns its result as JSON text, or `None`.
/// `undefined` comes back as `null`, as WebView2 does. The result is never logged.
pub async fn run_script(window: &tauri::WebviewWindow, script: impl AsRef<str> + Send + 'static) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
    SCRIPT_ASKED.store(clock_ms(), Ordering::Relaxed);
    window
        .with_webview(move |w| {
            // L163 On the GTK thread now: how long the ask waited for the main loop.
            SCRIPT_SENT.store(clock_ms(), Ordering::Relaxed);
            w.inner()
                .evaluate_javascript(script.as_ref(), None, None, None::<&Cancellable>, move |res| {
                    SCRIPT_REPLIED.store(clock_ms(), Ordering::Relaxed);
                    let json = res
                        .ok()
                        .map(|v| v.to_json(0).map_or_else(|| "null".to_owned(), |s| s.to_string()));
                    let _ = tx.send(json);
                });
        })
        .ok()?;
    tokio::time::timeout(std::time::Duration::from_secs(2), rx).await.ok()?.ok()?
}

/// L15 Calls `f` when the page asks to close its window (`window.close()`): WebKit's `close` signal.
pub fn on_page_close(window: &tauri::WebviewWindow, f: impl Fn() + Send + 'static) {
    let _ = window.with_webview(move |w| {
        w.inner().connect_close(move |_| f());
    });
}

/// L15 Empties WebKit's disk cache. The windows share one website data manager (private
/// ones have their own and are not touched).
pub async fn clear_picture_cache(window: &tauri::WebviewWindow) -> Result<(), String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
    window
        .with_webview(move |w| {
            let Some(manager) = w.inner().website_data_manager() else {
                let _ = tx.send(Err("This WebKit can’t clear its cache.".into()));
                return;
            };
            // TimeSpan(0): everything, not only what is older than a span.
            manager.clear(WebsiteDataTypes::DISK_CACHE, glib::TimeSpan(0), None::<&Cancellable>, move |r| {
                let _ = tx.send(r.map_err(|e| e.to_string()));
            });
        })
        .map_err(|e| e.to_string())?;
    tokio::time::timeout(std::time::Duration::from_secs(15), rx)
        .await
        .map_err(|_| "Clearing took too long.".to_string())?
        .map_err(|_| "Clearing didn’t finish.".to_string())?
}

/// L52 The cookies WebKit would send to each of `urls`, merged, read
/// from the window's own cookie manager, so a domain cookie keeps its dot. `None`: no answer.
pub async fn cookies(window: &tauri::WebviewWindow, urls: Vec<String>) -> Option<Vec<JarCookie>> {
    let n = urls.len();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Option<Vec<JarCookie>>>();
    window
        .with_webview(move |w| {
            let Some(jar) = w.inner().website_data_manager().and_then(|m| m.cookie_manager()) else {
                let _ = tx.send(None);
                return;
            };
            for url in urls {
                let tx = tx.clone();
                jar.cookies(&url, None::<&Cancellable>, move |r| {
                    let _ = tx.send(r.ok().map(|list| list.into_iter().map(from_soup).collect()));
                });
            }
        })
        .ok()?;
    let read = async {
        let mut lists = Vec::with_capacity(n);
        for _ in 0..n {
            lists.push(rx.recv().await??);
        }
        Some(lists)
    };
    let lists = tokio::time::timeout(Duration::from_secs(5), read).await.ok()??;
    Some(super::merge(lists))
}

/// L52 Writes `list` into the window's cookie jar as given: `.twitch.tv` stays a domain
/// cookie. `true` when every one went in.
pub async fn add_cookies(window: &tauri::WebviewWindow, list: Vec<JarCookie>) -> bool {
    let n = list.len();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<bool>();
    let asked = window.with_webview(move |w| {
        let Some(jar) = w.inner().website_data_manager().and_then(|m| m.cookie_manager()) else {
            let _ = tx.send(false);
            return;
        };
        for c in &list {
            let tx = tx.clone();
            let Some(mut cookie) = to_soup(c) else {
                let _ = tx.send(false);
                continue;
            };
            jar.add_cookie(&mut cookie, None::<&Cancellable>, move |r| {
                let _ = tx.send(r.is_ok());
            });
        }
    });
    if asked.is_err() {
        return false;
    }
    let all = async {
        for _ in 0..n {
            if !rx.recv().await.unwrap_or(false) {
                return false;
            }
        }
        true
    };
    tokio::time::timeout(Duration::from_secs(5), all).await.unwrap_or(false)
}

/// L120 Deletes each of `list` (as read by `cookies`: libsoup matches a cookie by name,
/// value and path within its domain). `true` when every one went.
pub async fn delete_cookies(window: &tauri::WebviewWindow, list: Vec<JarCookie>) -> bool {
    let n = list.len();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<bool>();
    let asked = window.with_webview(move |w| {
        let Some(jar) = w.inner().website_data_manager().and_then(|m| m.cookie_manager()) else {
            let _ = tx.send(false);
            return;
        };
        for c in &list {
            let tx = tx.clone();
            let Some(mut cookie) = to_soup(c) else {
                let _ = tx.send(false);
                continue;
            };
            jar.delete_cookie(&mut cookie, None::<&Cancellable>, move |r| {
                let _ = tx.send(r.is_ok());
            });
        }
    });
    if asked.is_err() {
        return false;
    }
    let all = async {
        for _ in 0..n {
            if !rx.recv().await.unwrap_or(false) {
                return false;
            }
        }
        true
    };
    tokio::time::timeout(Duration::from_secs(5), all).await.unwrap_or(false)
}

/// L120 Clears every cookie of the window's profile (its website data manager), awaited: what
/// `Network.clearBrowserCookies` does on Windows. `true` when WebKit says it's done.
pub async fn clear_cookies(window: &tauri::WebviewWindow) -> bool {
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    let asked = window.with_webview(move |w| {
        let Some(manager) = w.inner().website_data_manager() else {
            let _ = tx.send(false);
            return;
        };
        manager.clear(WebsiteDataTypes::COOKIES, glib::TimeSpan(0), None::<&Cancellable>, move |r| {
            let _ = tx.send(r.is_ok());
        });
    });
    if asked.is_err() {
        return false;
    }
    tokio::time::timeout(Duration::from_secs(5), rx).await.is_ok_and(|r| r.unwrap_or(false))
}

/// L52 How many website-data records (WebKit keeps one per site: cookies, dotted ones too,
/// local storage, IndexedDB, caches…) the sites `pick` takes hold; with `remove` they are
/// deleted first and the count is what went. `None`: WebKit didn't answer. L120 `cookies`
/// false: every type but cookies (fetched and removed alike).
pub async fn site_data(
    window: &tauri::WebviewWindow,
    pick: impl Fn(&str) -> bool + Send + 'static,
    remove: bool,
    cookies: bool,
) -> Option<usize> {
    let types = if cookies { WebsiteDataTypes::ALL } else { WebsiteDataTypes::ALL.difference(WebsiteDataTypes::COOKIES) };
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<usize>>();
    window
        .with_webview(move |w| {
            let Some(manager) = w.inner().website_data_manager() else {
                let _ = tx.send(None);
                return;
            };
            let remover = manager.clone();
            manager.fetch(types, None::<&Cancellable>, move |r| {
                let Ok(records) = r else {
                    let _ = tx.send(None);
                    return;
                };
                let picked: Vec<WebsiteData> = records.into_iter().filter(|d| d.name().is_some_and(|n| pick(&n))).collect();
                let count = picked.len();
                if !remove || count == 0 {
                    let _ = tx.send(Some(count));
                    return;
                }
                let refs: Vec<&WebsiteData> = picked.iter().collect();
                remover.remove(types, &refs, None::<&Cancellable>, move |r| {
                    let _ = tx.send(r.ok().map(|()| count));
                });
            });
        })
        .ok()?;
    tokio::time::timeout(Duration::from_secs(15), rx).await.ok()?.ok()?
}

fn from_soup(mut c: soup::Cookie) -> JarCookie {
    let text = |s: Option<glib::GString>| s.map(|s| s.to_string()).unwrap_or_default();
    let name = text(c.name());
    let value = text(c.value());
    let domain = text(c.domain());
    let path = c.path().map_or_else(|| "/".to_owned(), |p| p.to_string());
    JarCookie {
        name,
        value,
        domain,
        path,
        secure: c.is_secure(),
        http_only: c.is_http_only(),
        expires: c.expires().map(|t| t.to_unix()),
        same_site: match c.same_site_policy() {
            soup::SameSitePolicy::Strict => SameSite::Strict,
            soup::SameSitePolicy::None => SameSite::None,
            _ => SameSite::Lax,
        },
    }
}

/// A session cookie unless it has an end (max-age -1 is "no end").
fn to_soup(c: &JarCookie) -> Option<soup::Cookie> {
    let mut s = soup::Cookie::new(&c.name, &c.value, &c.domain, &c.path, -1);
    s.set_secure(c.secure);
    s.set_http_only(c.http_only);
    s.set_same_site_policy(match c.same_site {
        SameSite::Strict => soup::SameSitePolicy::Strict,
        SameSite::None => soup::SameSitePolicy::None,
        SameSite::Lax => soup::SameSitePolicy::Lax,
    });
    if let Some(t) = c.expires {
        s.set_expires(&glib::DateTime::from_unix_utc(t).ok()?);
    }
    Some(s)
}

thread_local! {
    /// L80 The main window's view, kept on the GTK thread: later app windows are created
    /// related to it, so they run in its web process.
    static SHARED: std::cell::RefCell<Option<webkit2gtk::WebView>> = const { std::cell::RefCell::new(None) };
}

/// L80 Remembers `window`'s view so later app windows share its web process. WebKitGTK gives
/// every view its own process (~145 MB each, measured in WSL 2026/12/06); WebView2 keeps the
/// app's windows in one renderer (`--process-per-site`), so this is the same model.
/// `CYEX_OWN_WEB_PROCESSES` set: every window keeps a process of its own (to rule this out).
pub fn share_process_of(window: &tauri::WebviewWindow) {
    if std::env::var_os("CYEX_OWN_WEB_PROCESSES").is_some() {
        return;
    }
    let _ = window.with_webview(|w| SHARED.with(|s| *s.borrow_mut() = Some(w.inner())));
}

/// V118-26 The page's steps (`ui/src/lib/steps.ts`) go to `f`, one line each. Only for the app's own
/// windows. A message goes out while the page's script still runs, so it is here before a hang.
pub fn on_steps(window: &tauri::WebviewWindow, f: fn(&str)) {
    let _ = window.with_webview(move |w| {
        // `false`: a related view shares its manager, and the handler is there already.
        if let Some(m) = w.inner().user_content_manager()
            && m.register_script_message_handler("steps")
        {
            m.connect_script_message_received(Some("steps"), move |_, r| {
                if let Some(v) = r.js_value().filter(ValueExt::is_string) {
                    f(&v.to_string());
                }
            });
        }
    });
}

/// L80 Relates the new window to the main window's view, so it joins that web process. Only
/// on the GTK thread (where the view lives, see `for_shared_process`); elsewhere the window
/// gets a process of its own, as before.
pub fn in_shared_process(
    builder: tauri::WebviewWindowBuilder<'_, tauri::Wry, tauri::AppHandle>,
) -> tauri::WebviewWindowBuilder<'_, tauri::Wry, tauri::AppHandle> {
    if !gtk::is_initialized_main_thread() {
        return builder;
    }
    match SHARED.with(|s| s.borrow().clone()) {
        Some(view) => builder.with_related_view(view),
        None => builder,
    }
}

/// L80 Runs `f` on the GTK thread and waits for its result, so a window it creates can join
/// the shared web process. Runs `f` right here when already there, or when the GTK thread
/// can't be reached (the app is shutting down).
pub fn for_shared_process<R: Send + 'static>(
    app: &tauri::AppHandle,
    f: impl FnOnce(&tauri::AppHandle) -> R + Send + 'static,
) -> R {
    if gtk::is_initialized_main_thread() {
        return f(app);
    }
    let job = std::sync::Arc::new(std::sync::Mutex::new(Some(f)));
    let (tx, rx) = std::sync::mpsc::channel();
    let (on_gtk, handle) = (job.clone(), app.clone());
    let sent = app.run_on_main_thread(move || {
        let f = on_gtk.lock().ok().and_then(|mut j| j.take());
        if let Some(f) = f {
            let _ = tx.send(f(&handle));
        }
    });
    if sent.is_ok()
        && let Ok(r) = rx.recv()
    {
        return r;
    }
    let f = job.lock().ok().and_then(|mut j| j.take()).expect("the GTK thread neither ran nor dropped the job");
    f(app)
}

#[cfg(test)]
mod script_note_tests {
    use super::script_state;

    #[test]
    fn l163_tells_a_busy_gtk_loop_from_a_silent_web_process() {
        assert_eq!(
            script_state(20_000, 9_000, 8_000, 7_990),
            "GTK loop: the last script, asked 11000 ms ago, never reached WebKit; last reply 12010 ms ago"
        );
        assert_eq!(
            script_state(20_000, 9_000, 9_002, 8_500),
            "GTK loop: the last script reached WebKit 2 ms after the ask; last reply 11500 ms ago"
        );
        assert_eq!(script_state(5, 1, 1, 0), "GTK loop: the last script reached WebKit 0 ms after the ask; last reply never");
    }
}
