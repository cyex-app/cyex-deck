//! The Linux side of `webview` (L1, L15): WebKitGTK calls through `with_webview`, which hands
//! over the `webkit2gtk::WebView` on the GTK thread. Docs of each call are in `windows.rs`.
//! L52 Cookies and website data through WebKit's own managers: wry's cookie API drops a
//! domain cookie's leading dot. Never compiled on Windows; the logic these calls need is in
//! plain code elsewhere (`windows/cookies.rs`).

use std::time::Duration;

use javascriptcore::ValueExt;
use webkit2gtk::gio::Cancellable;
use webkit2gtk::{
    CookieManagerExt, WebViewExt, WebsiteData, WebsiteDataManagerExt, WebsiteDataManagerExtManual, WebsiteDataTypes, glib,
};

use super::{JarCookie, SameSite};

/// L15 No memory level in WebKitGTK, so nothing to give back. The window is not hidden here:
/// GTK unmaps a minimized window's view, and WebKit reports `hidden` to the page by itself.
pub fn low_memory(_window: &tauri::WebviewWindow, _low: bool) {}

/// L15 WebKitGTK has no microphone-permission gate on `setSinkId`/`enumerateDevices` output
/// labels the way Chromium has, so there is nothing to allow; `done` runs at once. Whether
/// `setSinkId` exists at all is for the page to test (the picker hides when it doesn't).
pub fn allow_speaker_choice(_window: &tauri::WebviewWindow, _allow: bool, done: impl FnOnce() + Send + 'static) {
    done();
}

/// L15 Runs a script in the page (main world) and returns its result as JSON text, or `None`.
/// `undefined` comes back as `null`, as WebView2 does. The result is never logged.
pub async fn run_script(window: &tauri::WebviewWindow, script: &'static str) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
    window
        .with_webview(move |w| {
            w.inner()
                .evaluate_javascript(script, None, None, None::<&Cancellable>, move |res| {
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

/// L52 How many website-data records (WebKit keeps one per site: cookies, dotted ones too,
/// local storage, IndexedDB, caches…) the sites `pick` takes hold; with `remove` they are
/// deleted first and the count is what went. `None`: WebKit didn't answer.
pub async fn site_data(
    window: &tauri::WebviewWindow,
    pick: impl Fn(&str) -> bool + Send + 'static,
    remove: bool,
) -> Option<usize> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<usize>>();
    window
        .with_webview(move |w| {
            let Some(manager) = w.inner().website_data_manager() else {
                let _ = tx.send(None);
                return;
            };
            let remover = manager.clone();
            manager.fetch(WebsiteDataTypes::ALL, None::<&Cancellable>, move |r| {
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
                remover.remove(WebsiteDataTypes::ALL, &refs, None::<&Cancellable>, move |r| {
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
