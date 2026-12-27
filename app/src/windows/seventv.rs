//! V1051-02 7TV's own Twitch sign-in in a small private window. The app types nothing: the user
//! signs in on Twitch's page; when 7TV's page has its session we copy it out and close.
//! The window is InPrivate in its own browser process (V108-CX `private`) and has no app IPC.
//! V108-7T With "Open in: Browser" and the account's Twitch pages connected it borrows that
//! profile instead, so Twitch is signed in already, and every 7TV trace is cleared from it
//! before it closes. 7TV can't hand its session back from a real browser (its callbacks only
//! go to 7tv.app), so this is the closest to "your browser".
//! V108-7S In that profile it runs hidden first (see `silent`).
//! V113-14 It borrows the profile whenever that holds a Twitch login (`session`), whatever
//! "Open in" says; a login typed in the private window is handed back (`Captured::twitch`) so
//! the account's profile keeps it once 7TV confirms the account.
//! V108-7U The dialog in the app follows it (`STAGE_EVENT`) and can close it (`cancel`). Twitch's
//! pages in it get the login skin (only what signing in needs) and the window fits the login
//! card; 7TV's own landing page shows a plain "Connecting" line instead of its site.

pub(super) mod silent;

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use cyex_auth::SevenTvToken;
use cyex_core::color::Theme;
use serde::Serialize;
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewWindow};
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WindowEvent};
use tokio::sync::mpsc::{self, error::TryRecvError};
use ts_rs::TS;

use super::twitch;
use crate::theme::{self, ThemeLook};

const PREFIX: &str = "seventv-";
const HOSTS: [&str; 2] = ["api.7tv.app", "7tv.app"];
/// How long we look for the session after 7TV's callback.
const POLL_FOR: Duration = Duration::from_secs(15);
/// V119-26 How long the user (or a hung page) has until 7TV's callback, like Twitch's check.
const CALLBACK_WITHIN: Duration = Duration::from_secs(5 * 60);
const POLL_EVERY: Duration = Duration::from_millis(250);

#[derive(Debug, Serialize, TS, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase")]
#[ts(export)]
pub enum SignIn {
    Done,
    Cancelled,
    OtherAccount,
    Failed,
}

/// V108-7U Where 7TV's sign-in window is, for the dialog in the app.
#[derive(Debug, Clone, Copy, Serialize, TS, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SevenTvStage {
    /// V108-7S Trying hidden in the Twitch pages profile.
    Hidden,
    /// Shown, waiting for the user.
    Window,
    /// Past Twitch: reading and checking 7TV's session.
    Connecting,
}

/// V108-7U `{ account, stage }` while a sign-in window is open.
pub const STAGE_EVENT: &str = "seventv:sign-in";

#[derive(Serialize, Clone)]
struct StageNote<'a> {
    account: &'a str,
    stage: SevenTvStage,
}

fn tell(app: &AppHandle, account: &str, stage: SevenTvStage) {
    let _ = app.emit(STAGE_EVENT, StageNote { account, stage });
}

/// V108-7U Cancel in the dialog: the window closes as if its X was clicked (`capture` then
/// ends with `Cancelled`). Nothing when no window is open for the account.
pub fn cancel(app: &AppHandle, account: &str) {
    if let Some(w) = app.get_webview_window(&label_of(account)) {
        let _ = w.close();
    }
}

/// The usual size of the window; a login card makes it smaller (`login::follow`).
const SIZE: (f64, f64) = (480.0, 720.0);
/// How long the window may follow its card.
const FIT_FOR: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, PartialEq, Eq)]
enum Callback {
    Code,
    Error,
}

enum Event {
    Callback(Callback),
    Closed,
    /// V108-7S Where the window went, and pages that finished loading.
    Went(Url),
    Loaded(Url),
}

/// `host:port` of a local mock (`http://127.0.0.1:<port>`), the only plain-http place allowed.
#[cfg(feature = "mocks")]
fn mock_of(login_url: &str) -> Option<String> {
    let origin = crate::mock_url::loopback_origin(&Url::parse(login_url).ok()?)?;
    origin.strip_prefix("http://").map(str::to_owned)
}

/// R10 No mock outside a mocks build.
#[cfg(not(feature = "mocks"))]
fn mock_of(_: &str) -> Option<String> {
    None
}

fn on_mock(url: &Url, mock: Option<&str>) -> bool {
    let Some(mock) = mock else { return false };
    url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
        && url.port().is_some_and(|p| format!("127.0.0.1:{p}") == mock)
}

/// Whether the window may show `url`: 7TV's pages and every Twitch page. V119-26 Twitch sends a
/// login on through auth.twitch.tv, which a list of its hosts here refused.
fn allowed(url: &Url, mock: Option<&str>) -> bool {
    url.scheme() == "about"
        || on_mock(url, mock)
        || twitch::is_twitch(url)
        || (url.scheme() == "https" && url.host_str().is_some_and(|h| HOSTS.contains(&h)))
}

/// 7TV's landing page after Twitch: with a code the session follows; with an error it's over.
fn callback(url: &Url, mock: Option<&str>) -> Option<Callback> {
    let host_ok = (url.scheme() == "https" && url.host_str() == Some("7tv.app")) || on_mock(url, mock);
    if !host_ok || url.path() != "/login/callback" {
        return None;
    }
    let has = |k: &str| url.query_pairs().any(|(n, _)| n == k);
    if has("error") {
        Some(Callback::Error)
    } else if has("code") {
        Some(Callback::Code)
    } else {
        None
    }
}

/// V108-7U 7TV's landing page after Twitch (`/login/callback`, where its session is read): one
/// plain line in the app's colors instead of 7TV's site, which would only flash by.
fn landing(look: &ThemeLook) -> String {
    let p = look
        .palette
        .clone()
        .unwrap_or_else(|| cyex_core::palette::palette(look.theme, &Default::default()));
    let token = |k: &str| p.tokens.get(k).cloned().unwrap_or_default();
    let css = format!(
        "body {{ visibility: hidden !important; }} html::after {{ content: 'Connecting to 7TV\u{2026}'; \
         position: fixed; inset: 0; z-index: 2147483647; display: grid; place-items: center; visibility: visible; \
         background: {bg}; color: {muted}; font: 400 13px/1.45 'IBM Plex Sans', 'Segoe UI', system-ui, sans-serif; }}",
        bg = token("bg"),
        muted = token("muted"),
    );
    let css = serde_json::to_string(&css).unwrap_or_default();
    format!(
        "(() => {{ if (window.top !== window || !/^(7tv\\.app|127\\.0\\.0\\.1)$/.test(location.hostname) \
         || !location.pathname.startsWith('/login/callback')) return; \
         const add = () => {{ if (document.getElementById('cyex-landing')) return; \
         const root = document.head || document.documentElement; if (!root) return; \
         const s = document.createElement('style'); s.id = 'cyex-landing'; s.textContent = {css}; root.appendChild(s); }}; \
         new MutationObserver(add).observe(document, {{ childList: true, subtree: true }}); add(); }})();"
    )
}

fn on_7tv(w: &WebviewWindow, mock: Option<&str>) -> bool {
    w.url()
        .is_ok_and(|u| u.host_str() == Some("7tv.app") || on_mock(&u, mock))
}

/// Where 7TV's own data lives in the page: what the clear covers.
#[cfg(any(windows, test))]
fn origins(mock: Option<&str>) -> Vec<String> {
    match mock {
        Some(m) => vec![format!("http://{m}")],
        None => vec!["https://7tv.app".into(), "https://api.7tv.app".into()],
    }
}

/// What the clear covers per origin. V113-14 With the 7TV mock its cookies are left to the
/// cookie pass below: the Twitch login mock's cookie is on the same host (127.0.0.1, any
/// port) and must stay.
#[cfg(any(windows, test))]
fn storage_types(mock: Option<&str>) -> &'static str {
    match mock {
        Some(_) => "file_systems,indexeddb,local_storage,shader_cache,websql,service_workers,cache_storage",
        None => "all",
    }
}

/// A 7TV cookie: on 7tv.app or below it (or the mock's host). L52 Also a website-data record's
/// name off Windows (WebKit names one per site: `7tv.app`).
fn is_7tv_domain(domain: &str, mock: Option<&str>) -> bool {
    let d = domain.trim_start_matches('.');
    d == "7tv.app" || d.ends_with(".7tv.app") || mock.is_some_and(|m| m.split(':').next() == Some(d))
}

/// The 7TV cookies left in `Storage.getCookies`' answer as (name, domain, path), or `None`
/// when the answer can't be read.
#[cfg(any(windows, test))]
fn leftover(json: &str, mock: Option<&str>) -> Option<Vec<(String, String, String)>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let field = |c: &serde_json::Value, k: &str| c.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_owned();
    Some(
        v.get("cookies")?
            .as_array()?
            .iter()
            .filter(|c| is_7tv_domain(&field(c, "domain"), mock))
            // V113-14 The Twitch login mock's own cookie, on the same host as the 7TV mock.
            .filter(|c| mock.is_none() || field(c, "name") != "auth-token")
            .map(|c| (field(c, "name"), field(c, "domain"), field(c, "path")))
            .collect(),
    )
}

/// V113-14 Accounts whose 7TV window runs in their Twitch pages profile right now: signing out
/// of the Twitch pages clears it too.
static IN_PROFILE: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn mark_in_profile(account: &str, on: bool) {
    let mut set = IN_PROFILE.lock().unwrap_or_else(|p| p.into_inner());
    let set = set.get_or_insert_with(HashSet::new);
    if on {
        set.insert(account.to_owned());
    } else {
        set.remove(account);
    }
}

/// V113-14 7TV's open window in `account`'s Twitch pages profile, if any.
pub fn in_profile(app: &AppHandle, account: &str) -> Option<WebviewWindow> {
    let here = IN_PROFILE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .is_some_and(|s| s.contains(account));
    here.then(|| app.get_webview_window(&label_of(account))).flatten()
}

/// What a sign-in that went through hands back.
pub struct Captured {
    pub token: SevenTvToken,
    /// V113-14 The private window's cookies (`twitch::login_cookies`), for `twitch::adopt`
    /// once 7TV confirms the account. `None` in the profile (its login is there already).
    pub twitch: Option<String>,
}

fn label_of(account: &str) -> String {
    let safe: String = account.chars().filter(char::is_ascii_alphanumeric).collect();
    format!("{PREFIX}{safe}")
}

/// Opens the sign-in window and returns 7TV's session once the user is through, or why not.
/// `shared`: in the account's Twitch web profile (one Twitch login for both), else private.
pub async fn capture(app: &AppHandle, account: &str, login_url: String, shared: bool) -> Result<Captured, SignIn> {
    let label = label_of(account);
    if super::private::is_closing(&label) {
        super::private::wait_gone(app, &label).await;
    }
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return Err(SignIn::Cancelled);
    }
    let url = Url::parse(&login_url).map_err(|_| SignIn::Failed)?;
    let mock = mock_of(&login_url);
    let (tx, mut rx) = mpsc::unbounded_channel::<Event>();
    let nav_tx = tx.clone();
    let load_tx = tx.clone();
    let nav_mock = mock.clone();
    // V113-14 The Twitch login mock, when there is one (mocks builds).
    let twitch_mock = twitch::site(app).mock;
    let nav_twitch = twitch_mock.clone();
    let pop_app = app.clone();
    // L52 The top frame stays on 7TV's and Twitch's sign-in pages (`frame_nav` lets iframes
    // through); like Windows, nothing else opens in the browser from here. L120 The Twitch
    // login mock's too, as `on_navigation`.
    #[cfg(not(windows))]
    let top = {
        let (m, t) = (mock.clone(), twitch_mock.clone());
        super::TopGuard::new(move |u: &Url| allowed(u, m.as_deref()) || twitch::on_mock(u, t.as_deref()), false)
    };
    let look = theme::look(app);
    let profile = if shared { twitch::profile_dir(app, account) } else { None };
    eprintln!("seventv: sign-in window: {}", if profile.is_some() { "Twitch pages profile" } else { "private" });
    let builder = match &profile {
        // Same flags as the Twitch window (none), so both can share its folder at once.
        Some(dir) => tauri::WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url)).data_directory(dir.clone()),
        // V108-CX Its own browser process: see `private`.
        None => super::private::builder(app, &label, WebviewUrl::External(url)),
    };
    let window = builder
        .title("Sign in to 7TV")
        .inner_size(SIZE.0, SIZE.1)
        .min_inner_size(360.0, 300.0)
        // V108-7U Twitch's skin (guarded to twitch.tv) and 7TV's landing line.
        .initialization_script(super::twitch::skin(&look))
        .initialization_script(landing(&look))
        .center()
        .theme(Some(match look.theme {
            Theme::Dark => tauri::Theme::Dark,
            Theme::Light => tauri::Theme::Light,
        }))
        .background_color(theme::background(app))
        .visible(profile.is_none())
        .on_navigation(move |u| {
            let ok = allowed(u, nav_mock.as_deref()) || twitch::on_mock(u, nav_twitch.as_deref());
            if ok {
                let _ = nav_tx.send(Event::Went(u.clone()));
            }
            if ok && let Some(c) = callback(u, nav_mock.as_deref()) {
                let _ = nav_tx.send(Event::Callback(c));
            }
            ok || super::frame_nav(u)
        })
        .on_page_load(move |_w, p| {
            #[cfg(not(windows))]
            top.seen(&_w, &p);
            if p.event() == PageLoadEvent::Finished {
                let _ = load_tx.send(Event::Loaded(p.url().clone()));
            }
        })
        .on_new_window(move |u, _| {
            if u.scheme() == "https" {
                let _ = crate::sys::browsers::open_url(&pop_app, u.as_str());
            }
            NewWindowResponse::Deny
        })
        .build()
        .map_err(|e| {
            eprintln!("seventv: sign-in window: {e}");
            SignIn::Failed
        })?;
    // A page that calls `window.close()` loses its webview, but the window stays and sends
    // no `Destroyed`: WebView2's close request says so instead.
    let closing = tx.clone();
    crate::sys::on_page_close(&window, move || {
        let _ = closing.send(Event::Closed);
    });
    window.on_window_event(move |e| match e {
        // V108-CX Closing is a cancel; the window goes below, blank page first.
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = tx.send(Event::Closed);
        }
        WindowEvent::Destroyed => {
            let _ = tx.send(Event::Closed);
        }
        _ => {}
    });

    if profile.is_some() {
        mark_in_profile(account, true);
    }
    let hidden = profile.is_some().then(|| silent::Silent::new(twitch_mock.clone()));
    tell(app, account, if hidden.is_some() { SevenTvStage::Hidden } else { SevenTvStage::Window });
    super::login::follow(app, label.clone(), SIZE, FIT_FOR);
    let stage = |s: SevenTvStage| tell(app, account, s);
    let result = wait(&window, &mut rx, mock.as_deref(), hidden, &stage).await;
    if result.is_ok() {
        tell(app, account, SevenTvStage::Connecting);
    }
    // V113-14 The private window's Twitch login, read before the window goes.
    let login = if result.is_ok() && profile.is_none() {
        twitch::login_cookies(&window).await
    } else {
        None
    };
    let _ = window.hide();
    // V113-14 The profile's process outlives this window, so the clean-up is written.
    if profile.is_some() {
        let _ = twitch::keeper(app, account);
    }
    if profile.is_some() && !clean(&window, mock.as_deref()).await {
        // Not sure 7TV is gone: the whole profile goes, Twitch's login with it.
        eprintln!("seventv: couldn't clear 7TV from the Twitch profile; clearing all of it");
        let _ = window.clear_all_browsing_data();
    }
    // V108-CX Blank page first, then destroyed (frees the label even when the page is gone).
    super::private::close(window).await;
    if profile.is_some() {
        mark_in_profile(account, false);
    }
    result.map(|token| Captured { token, twitch: login })
}

/// V119-26 No callback in `CALLBACK_WITHIN`: the sign-in ends instead of staying open for good.
fn gave_up(called_back: bool, t: Duration) -> bool {
    !called_back && t >= CALLBACK_WITHIN
}

/// Waits for 7TV's callback, then looks for the session for up to `POLL_FOR`. Closing the
/// window, or the page closing itself, is a cancel. `hidden`: V108-7S shown when it must be.
async fn wait(
    window: &WebviewWindow,
    rx: &mut mpsc::UnboundedReceiver<Event>,
    mock: Option<&str>,
    mut hidden: Option<silent::Silent>,
    stage: &(dyn Fn(SevenTvStage) + Sync),
) -> Result<SevenTvToken, SignIn> {
    let mut until: Option<tokio::time::Instant> = None;
    let start = Instant::now();
    let show = |s: &mut silent::Silent, seen: Option<silent::Seen<'_>>| {
        let t = start.elapsed();
        let now = match seen {
            Some(e) => s.seen(e, t),
            None => s.tick(t),
        };
        if now {
            eprintln!("seventv: the hidden sign-in needs the user; showing it");
            let _ = window.show();
            let _ = window.set_focus();
            stage(SevenTvStage::Window);
        }
    };
    loop {
        loop {
            let got = rx.try_recv();
            if let (Some(s), Ok(e)) = (hidden.as_mut(), &got) {
                match e {
                    Event::Went(u) => show(s, Some(silent::Seen::Went(u))),
                    Event::Loaded(u) => show(s, Some(silent::Seen::Loaded(u))),
                    Event::Callback(Callback::Code) => show(s, Some(silent::Seen::CalledBack)),
                    _ => {}
                }
            }
            match got {
                Ok(Event::Callback(Callback::Code)) => {
                    if until.is_none() {
                        stage(SevenTvStage::Connecting);
                    }
                    until.get_or_insert_with(|| tokio::time::Instant::now() + POLL_FOR);
                }
                Ok(Event::Callback(Callback::Error) | Event::Closed) | Err(TryRecvError::Disconnected) => {
                    return Err(SignIn::Cancelled);
                }
                Ok(Event::Went(_) | Event::Loaded(_)) => {}
                Err(TryRecvError::Empty) => break,
            }
        }
        if let Some(s) = hidden.as_mut() {
            show(s, None);
        }
        if gave_up(until.is_some(), start.elapsed()) {
            return Err(SignIn::Failed);
        }
        if let Some(until) = until {
            if tokio::time::Instant::now() >= until {
                return Err(SignIn::Failed);
            }
            if on_7tv(window, mock)
                && let Some(raw) = crate::sys::run_script(window, "localStorage.getItem('7tv-token')").await
                && let Ok(Some(jwt)) = serde_json::from_str::<Option<String>>(&raw)
            {
                let _ = crate::sys::run_script(window, "localStorage.removeItem('7tv-token')").await;
                return SevenTvToken::parse(&jwt).ok_or(SignIn::Failed);
            }
        }
        tokio::time::sleep(POLL_EVERY).await;
    }
}

/// Clears 7TV's origins (all storage types, cookies too) in a shared profile and checks that
/// no 7TV cookie or localStorage key is left. `false`: it couldn't be done or checked.
#[cfg(windows)]
async fn clean(window: &WebviewWindow, mock: Option<&str>) -> bool {
    for o in origins(mock) {
        let params = serde_json::json!({ "origin": o, "storageTypes": storage_types(mock) }).to_string();
        if crate::sys::devtools::call(window, "Storage.clearDataForOrigin", params).await.is_none() {
            return false;
        }
    }
    for _ in 0..2 {
        let Some(left) = super::cookies::stored(window).await.and_then(|j| leftover(&j, mock)) else {
            return false;
        };
        // The page may still be on 7TV and write again; its own view of localStorage must be empty.
        let storage_empty = !on_7tv(window, mock)
            || crate::sys::run_script(window, "localStorage.length").await.as_deref() == Some("0");
        if left.is_empty() && storage_empty {
            return true;
        }
        for (name, domain, path) in left {
            super::cookies::delete(window, name, domain, path).await;
        }
        if on_7tv(window, mock) {
            let _ = crate::sys::run_script(window, "localStorage.clear()").await;
        }
    }
    false
}

/// L52 Off Windows: WebKit's website-data records of 7TV's sites go (cookies, dotted ones too,
/// local storage, IndexedDB, caches; what `Storage.clearDataForOrigin` does on Windows), then
/// none may be left and the page, if still on 7TV, must see an empty localStorage.
/// L120 (V113-14) With the 7TV mock its record keeps its cookies (the Twitch login mock's
/// `auth-token` is on the same host): those go one by one, all but that one.
#[cfg(not(windows))]
async fn clean(window: &WebviewWindow, mock: Option<&str>) -> bool {
    let mock_host = mock.map(str::to_owned);
    let pick = move || {
        let m = mock_host.clone();
        move |name: &str| is_7tv_domain(name, m.as_deref())
    };
    let with_cookies = mock.is_none();
    for _ in 0..2 {
        if crate::sys::webview::site_data(window, pick(), true, with_cookies).await.is_none() {
            return false;
        }
        if let Some(m) = mock {
            let Some(jar) = crate::sys::webview::cookies(window, vec![format!("http://{m}/")]).await else {
                return false;
            };
            let _ = crate::sys::webview::delete_cookies(window, mock_leftover(jar, mock)).await;
        }
        // The page may still be on 7TV and write again.
        if on_7tv(window, mock) {
            let _ = crate::sys::run_script(window, "localStorage.clear()").await;
        }
        let Some(mut left) = crate::sys::webview::site_data(window, pick(), false, with_cookies).await else {
            return false;
        };
        if let Some(m) = mock {
            let Some(jar) = crate::sys::webview::cookies(window, vec![format!("http://{m}/")]).await else {
                return false;
            };
            left += mock_leftover(jar, mock).len();
        }
        let storage_empty = !on_7tv(window, mock)
            || crate::sys::run_script(window, "localStorage.length").await.as_deref() == Some("0");
        if left == 0 && storage_empty {
            return true;
        }
    }
    false
}

/// L120 The 7TV mock's cookies a clean-up deletes: the mock host's, but not the Twitch login
/// mock's `auth-token` (as `leftover` on Windows).
#[cfg(any(not(windows), test))]
fn mock_leftover(jar: Vec<crate::sys::webview::JarCookie>, mock: Option<&str>) -> Vec<crate::sys::webview::JarCookie> {
    jar.into_iter()
        .filter(|c| is_7tv_domain(&c.domain, mock) && (mock.is_none() || c.name != "auth-token"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn v119_26_a_sign_in_without_a_callback_ends_after_five_minutes() {
        assert!(!gave_up(false, Duration::from_secs(299)));
        assert!(gave_up(false, Duration::from_secs(300)));
        assert!(!gave_up(true, Duration::from_secs(900)), "after it `POLL_FOR` counts");
    }

    #[test]
    fn callback_with_code_or_error() {
        assert_eq!(
            callback(&u("https://7tv.app/login/callback?platform=twitch&code=x"), None),
            Some(Callback::Code)
        );
        assert_eq!(
            callback(&u(
                "https://7tv.app/login/callback?platform=twitch&error=access_denied"
            ), None),
            Some(Callback::Error)
        );
        assert_eq!(
            callback(&u("https://7tv.app/login/callback?platform=twitch"), None),
            None
        );
        assert_eq!(callback(&u("https://7tv.app/?code=x"), None), None);
        // Another host with the same path is not 7TV's callback.
        assert_eq!(callback(&u("https://evil.example/login/callback?code=x"), None), None);
        assert_eq!(callback(&u("https://id.twitch.tv/login/callback?code=x"), None), None);
        let mock = Some("127.0.0.1:5199");
        assert_eq!(callback(&u("http://127.0.0.1:5199/login/callback?code=x"), mock), Some(Callback::Code));
        assert_eq!(callback(&u("http://127.0.0.1:5200/login/callback?code=x"), mock), None);
    }

    #[test]
    fn the_landing_line_is_one_guarded_script() {
        let look = ThemeLook {
            corners: cyex_settings::schema::Corners::Sharp,
            glass: false,
            theme: Theme::Dark,
            palette: None,
            accent: cyex_core::color::accent_tokens("#145aff", Theme::Dark),
            wallpaper: None,
        };
        let js = landing(&look);
        assert!(js.contains("/login/callback") && js.contains("Connecting to 7TV"));
        assert!(js.contains(r"7tv\.app") && !js.contains(".click("));
        assert!(serde_json::to_string(&SevenTvStage::Connecting).unwrap() == "\"connecting\"");
    }

    #[test]
    fn v113_14_the_mock_clear_leaves_the_twitch_login_mock() {
        assert_eq!(storage_types(None), "all");
        assert!(!storage_types(Some("127.0.0.1:5199")).contains("cookies"));
        let json = r#"{"cookies":[{"name":"auth-token","domain":"127.0.0.1","path":"/"},{"name":"s","domain":"127.0.0.1","path":"/"}]}"#;
        let left = leftover(json, Some("127.0.0.1:5199")).unwrap();
        assert_eq!(left.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["s"]);
    }

    #[test]
    fn allowlist() {
        assert!(allowed(&u("https://7tv.app/login/callback?code=x"), None));
        assert!(allowed(
            &u("https://id.twitch.tv/oauth2/authorize?client_id=a"),
            None
        ));
        assert!(allowed(&u("https://auth.twitch.tv/authorize?client_id=a"), None), "V119-26");
        assert!(!allowed(&u("https://auth.twitch.tv.evil.example/authorize"), None));
        assert!(allowed(&u("about:blank"), None));
        assert!(!allowed(&u("http://7tv.app/login/callback"), None));
        assert!(!allowed(&u("https://evil.example/"), None));
        assert!(!allowed(&u("https://7tv.app.evil.example/"), None));
        assert!(!allowed(&u("http://127.0.0.1:5199/"), None));
    }

    #[test]
    fn the_clear_covers_7tv_only() {
        assert_eq!(origins(None), ["https://7tv.app", "https://api.7tv.app"]);
        assert_eq!(origins(Some("127.0.0.1:5199")), ["http://127.0.0.1:5199"]);
        let json = r#"{"cookies":[
            {"name":"seventv-verifier","domain":"api.7tv.app","path":"/"},
            {"name":"x","domain":".7tv.app","path":"/"},
            {"name":"auth-token","domain":".twitch.tv","path":"/"},
            {"name":"y","domain":"evil7tv.app","path":"/"}
        ]}"#;
        let left = leftover(json, None).unwrap();
        assert_eq!(left.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["seventv-verifier", "x"]);
        // Twitch's login stays; nothing of 7TV's left reads as clean.
        assert_eq!(leftover(r#"{"cookies":[{"name":"auth-token","domain":".twitch.tv","path":"/"}]}"#, None), Some(vec![]));
        assert_eq!(leftover("not json", None), None);
        assert_eq!(leftover(r#"{"other":1}"#, None), None);
        let mock = r#"{"cookies":[{"name":"m","domain":"127.0.0.1","path":"/"}]}"#;
        assert_eq!(leftover(mock, Some("127.0.0.1:5199")).map(|l| l.len()), Some(1));
        assert_eq!(leftover(mock, None).map(|l| l.len()), Some(0));
    }

    #[test]
    fn l52_the_records_cleared_off_windows_are_7tvs_only() {
        for name in ["7tv.app", "api.7tv.app", ".7tv.app"] {
            assert!(is_7tv_domain(name, None), "{name}");
        }
        for name in ["twitch.tv", "evil7tv.app", "7tv.app.evil.example", ""] {
            assert!(!is_7tv_domain(name, None), "{name}");
        }
        assert!(is_7tv_domain("127.0.0.1", Some("127.0.0.1:5199")) && !is_7tv_domain("127.0.0.1", None));
    }

    #[test]
    fn l120_the_linux_mock_clean_leaves_the_twitch_login_mock() {
        use super::super::cookies::tests::jar;
        let m = Some("127.0.0.1:5199");
        let all = vec![jar("auth-token", "u1.1", "127.0.0.1"), jar("s", "x", "127.0.0.1"), jar("t", "y", ".twitch.tv")];
        let left = mock_leftover(all, m);
        assert_eq!(left.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["s"]);
    }

    #[cfg(feature = "mocks")]
    #[test]
    fn mock_is_only_its_own_port() {
        let mock = mock_of("http://127.0.0.1:5199/v4/auth/login?platform=twitch");
        assert_eq!(mock.as_deref(), Some("127.0.0.1:5199"));
        assert!(allowed(
            &u("http://127.0.0.1:5199/login/callback?code=x"),
            mock.as_deref()
        ));
        assert!(!allowed(&u("http://127.0.0.1:5200/"), mock.as_deref()));
        assert_eq!(mock_of("https://api.7tv.app/v4/auth/login"), None);
        assert_eq!(mock_of("http://127.0.0.1:5199@evil.example/login"), None);
    }
}
