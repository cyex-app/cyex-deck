//! 3.8, 1.27, 1.28 Twitch's own pages (payment methods, checkout, subscriptions) in an app
//! window with the cyex skin, for what Twitch's API doesn't do. Each account gets its own
//! WebView2 profile folder, so its Twitch sign-in stays separate and is remembered. The
//! page gets no app IPC (remote origin, no capability lists it). Links that leave Twitch
//! open in the browser; payment pop-ups (PayPal, card checks) open as small windows.
//! V108-02 Sign-ins no longer run here (`windows::sign_in`, the browser); "Connect Twitch
//! pages" signs the account in to twitch.tv here instead.
//! V113-14 The profile is the account's one Twitch session in the app (`session`): logins typed
//! in other app windows are adopted into it, and `holds_login` checks it for 7TV.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use cyex_core::color::Theme;
use cyex_core::palette;
use tauri::webview::{NewWindowFeatures, NewWindowResponse};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder};

use crate::theme::{self, ThemeLook};

const PREFIX: &str = "twitch-";
/// Opens `url` (a twitch.tv page) in the account's Twitch window, reusing it when open.
/// V116-SG14 Under the login mock (mocks build) the same path on the mock, never twitch.tv.
pub async fn open(app: &AppHandle, account: &str, url: &str) -> Result<(), String> {
    open_url(app, account, page_target(url, site(app).mock.as_deref())?)
}

/// A twitch.tv page (https), moved to the login mock's host when there is one.
fn page_target(url: &str, mock: Option<&str>) -> Result<Url, String> {
    let page = twitch_url(url)?;
    let Some(host) = mock else { return Ok(page) };
    let query = page.query().map(|q| format!("?{q}")).unwrap_or_default();
    format!("http://{host}{}{query}", page.path()).parse().map_err(|_| "That isn’t a Twitch page.".into())
}

/// V116-SG7 Twitch's checkout page (built by `subs::shop`): twitch.tv, or the login mock's
/// `/products/…` in a mocks build.
pub fn open_checkout(app: &AppHandle, account: &str, url: &str) -> Result<(), String> {
    let parsed = checkout_url(url, site(app).mock.as_deref())?;
    open_url(app, account, parsed)
}

/// A products page on twitch.tv (https) or on the login mock, nothing else.
fn checkout_url(url: &str, mock: Option<&str>) -> Result<Url, String> {
    let parsed: Url = url.parse().map_err(|_| "That isn’t a Twitch page.")?;
    let ok = (parsed.scheme() == "https" && is_twitch(&parsed)) || on_mock(&parsed, mock);
    if !ok || !parsed.path().starts_with("/products/") {
        return Err("That isn’t a Twitch page.".into());
    }
    Ok(parsed)
}

/// V116-38 Where a checkout in the Twitch window is: still on it (the products page, Twitch's
/// login, a payment provider), finished (a success or thank-you address), or gone to another
/// Twitch page. Only the address is read; nothing on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckoutStage {
    Checkout,
    Done,
    Left,
}

const DONE_PARTS: [&str; 8] = ["success", "thank-you", "thankyou", "thanks", "confirmation", "complete", "completed", "receipt"];
const DONE_VALUES: [&str; 4] = ["success", "succeeded", "complete", "completed"];

pub fn checkout_stage(url: &Url, mock: Option<&str>) -> CheckoutStage {
    if !(is_twitch(url) || on_mock(url, mock)) {
        // A payment provider, about:blank, Twitch's sign-in pages elsewhere: still paying.
        return CheckoutStage::Checkout;
    }
    let path = url.path().to_ascii_lowercase();
    let done_part = path.split('/').any(|p| DONE_PARTS.contains(&p));
    let done_query = url.query_pairs().any(|(k, v)| {
        matches!(k.as_ref(), "status" | "result" | "purchase" | "checkout") && DONE_VALUES.contains(&v.to_ascii_lowercase().as_str())
    });
    if done_part || done_query {
        return CheckoutStage::Done;
    }
    let host = url.host_str().unwrap_or("");
    let signing_in = host.starts_with("passport.")
        || host.starts_with("id.")
        || ["/login", "/signup", "/passport", "/oauth2", "/two_factor"].iter().any(|p| path.starts_with(p));
    if path.starts_with("/products/") || signing_in {
        CheckoutStage::Checkout
    } else {
        CheckoutStage::Left
    }
}

/// V116-38 Where the account's Twitch window is in a checkout; `None`: the window is closed.
pub fn checkout_now(app: &AppHandle, account: &str) -> Option<CheckoutStage> {
    let w = app.get_webview_window(&format!("{PREFIX}{account}"))?;
    Some(w.url().map_or(CheckoutStage::Checkout, |u| checkout_stage(&u, site(app).mock.as_deref())))
}

/// V116-SG8 Sent with the account when its Twitch window closes: the sub pop-up reads again.
pub const CLOSED_EVENT: &str = "twitch-window:closed";

fn open_url(app: &AppHandle, account: &str, url: Url) -> Result<(), String> {
    let accounts = crate::auth::accounts(app);
    let acc = accounts
        .get(account)
        .ok_or("That account isn’t signed in here.")?;
    let name = if acc.display_name.is_empty() {
        acc.login.clone()
    } else {
        acc.display_name.clone()
    };
    show(app, account, &format!("Twitch · {name}"), url)
}

fn twitch_url(url: &str) -> Result<Url, String> {
    let url: Url = url.parse().map_err(|_| "That isn’t a Twitch page.")?;
    if url.scheme() != "https" || !is_twitch(&url) {
        return Err("That isn’t a Twitch page.".into());
    }
    Ok(url)
}

/// Shows `url` in the Twitch window for `profile`, reusing it when open.
fn show(app: &AppHandle, profile: &str, title: &str, url: Url) -> Result<(), String> {
    let label = format!("{PREFIX}{profile}");
    if let Some(w) = app.get_webview_window(&label) {
        w.navigate(url).map_err(|e| e.to_string())?;
        let _ = w.unminimize();
        let _ = w.set_focus();
        return Ok(());
    }
    let look = theme::look(app);
    let dir = profile_dir(app, profile).ok_or("Couldn’t find the app data folder.")?;
    let nav_app = app.clone();
    let pop_app = app.clone();
    let mock = site(app).mock;
    #[cfg(not(windows))]
    let top_mock = mock.clone();
    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(title)
        .inner_size(1100.0, 820.0)
        .min_inner_size(480.0, 420.0)
        .theme(Some(match look.theme {
            Theme::Dark => tauri::Theme::Dark,
            Theme::Light => tauri::Theme::Light,
        }))
        .background_color(theme::background(app))
        .data_directory(dir)
        .initialization_script(skin_for(&look, mock.as_deref()))
        .on_navigation(move |u| {
            let ok = is_twitch(u) || is_payment(u) || u.scheme() == "about" || on_mock(u, mock.as_deref());
            if super::frame_nav(u) {
                return true;
            }
            if !ok && u.scheme() == "https" {
                let _ = crate::sys::browsers::open_url(&nav_app, u.as_str());
            }
            ok
        })
        .on_new_window(move |u, features| popup(&pop_app, u, features));
    // L52 The top frame stays on Twitch and its payment pages (`frame_nav` lets iframes through).
    #[cfg(not(windows))]
    let builder = {
        let top = super::TopGuard::new(
            move |u: &Url| is_twitch(u) || is_payment(u) || u.scheme() == "about" || on_mock(u, top_mock.as_deref()),
            true,
        );
        builder.on_page_load(move |w, p| top.seen(&w, &p))
    };
    let window = builder.build().map_err(|e| e.to_string())?;
    let (close_app, who) = (app.clone(), profile.to_owned());
    window.on_window_event(move |e| {
        if matches!(e, tauri::WindowEvent::Destroyed) {
            use tauri::Emitter;
            let _ = close_app.emit(CLOSED_EVENT, who.clone());
        }
    });
    Ok(())
}

/// Signs the account out of Twitch's pages: clears its profile.
/// V113-11 A sign-in window open in the profile counts as its window here.
pub fn sign_out(app: &AppHandle, account: &str) -> Result<(), String> {
    set_connected(app, account, false);
    let open = app
        .get_webview_window(&format!("{PREFIX}{account}"))
        .or_else(|| super::sign_in::in_profile(app, account))
        .or_else(|| super::seventv::in_profile(app, account))
        .or_else(|| super::twitch_check::in_profile(app, account));
    if let Some(w) = &open {
        w.clear_all_browsing_data().map_err(|e| e.to_string())?;
    }
    // V113-14 The login is cleared for sure (awaited, `clear_all_browsing_data` isn't) before
    // anything checks the profile again; with no window, its folder goes after.
    start_wipe(app, account, open);
    Ok(())
}

/// V113-14 Accounts whose profile is being wiped: `holds_login` waits for them.
static WIPING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn wiping(account: &str) -> bool {
    WIPING.lock().unwrap_or_else(|p| p.into_inner()).iter().any(|a| a == account)
}

/// Marks the wipe at once (a check right after waits), then runs it in the background.
fn start_wipe(app: &AppHandle, account: &str, open: Option<tauri::WebviewWindow>) {
    WIPING.lock().unwrap_or_else(|p| p.into_inner()).push(account.to_owned());
    let (app, account) = (app.clone(), account.to_owned());
    tauri::async_runtime::spawn(async move {
        wipe(&app, &account, open).await;
        let mut w = WIPING.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(i) = w.iter().position(|a| *a == account) {
            w.remove(i);
        }
    });
}

/// The profile's Twitch login goes (cleared in it, awaited): in `open`, a window of the profile
/// that stays, else in a hidden one, and then its folder too (best effort).
async fn wipe(app: &AppHandle, account: &str, open: Option<tauri::WebviewWindow>) {
    // The cleared state must reach the disk: the profile's process stays a while (`keeper`).
    let window = match open {
        Some(w) => {
            let _ = keeper(app, account);
            Some(w)
        }
        None if profile_dir(app, account).is_some_and(|d| d.exists()) => keeper(app, account),
        None => None,
    };
    if let Some(w) = window
        && !clear_login(&w).await
    {
        eprintln!("twitch window: couldn't clear the login");
    }
    set_connected(app, account, false);
}

/// An account was removed: its profile folder goes too (once its window is closed).
pub fn forget(app: &AppHandle, account: &str) {
    if let Some(w) = app.get_webview_window(&format!("{PREFIX}{account}")) {
        let _ = w.close();
        // V113-14 Its cookies go here and now; the wipe below uses a hidden window.
        let _ = w.clear_all_browsing_data();
    }
    // V113-11 A sign-in window still in the profile holds it open: its login goes now.
    if let Some(w) = super::sign_in::in_profile(app, account) {
        let _ = w.clear_all_browsing_data();
    }
    // V113-14 7TV's window borrowing it too: cleared, then closed (its sign-in ends cancelled).
    if let Some(w) = super::seventv::in_profile(app, account) {
        let _ = w.clear_all_browsing_data();
        super::seventv::cancel(app, account);
    }
    set_connected(app, account, false);
    start_wipe(app, account, None);
    // The folder goes once nothing holds it: right after the wipe, the keeper is let go.
    let (app, account) = (app.clone(), account.to_owned());
    tauri::async_runtime::spawn(async move {
        while wiping(&account) {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        release_keeper(&app, &account);
        let Some(dir) = profile_dir(&app, &account) else { return };
        for _ in 0..20 {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            if !dir.exists() || std::fs::remove_dir_all(&dir).is_ok() {
                return;
            }
        }
        eprintln!("twitch window: the removed account's profile folder is still held");
    });
}

/// V108-04 How long "Connect Twitch pages" waits for the login.
const CONNECT_FOR: std::time::Duration = std::time::Duration::from_secs(10 * 60);
pub const PAGES_CHANGED: &str = "twitch-pages:changed";

/// V108-04 "Connect Twitch pages": twitch.tv's login in the account's window. `true` once
/// twitch.tv's session cookie is there (the window then closes); `false` when the window
/// was closed first or it took too long.
pub async fn connect(app: &AppHandle, account: &str) -> Result<bool, String> {
    connect_then(app, account, None).await
}

/// V116-SG11 `connect`, and with `next` (a checkout page, checked as `open_checkout` does) the
/// window stays and goes there once signed in, instead of closing.
pub async fn connect_then(app: &AppHandle, account: &str, next: Option<&str>) -> Result<bool, String> {
    let next = next.map(|u| checkout_url(u, site(app).mock.as_deref())).transpose()?;
    connect_to(app, account, next).await
}

/// V116-SG14 `connect`, then the same window goes on to `page` (a twitch.tv page, as `open`
/// checks it): the Subscriptions page's Manage, Resubscribe and Payment methods.
pub async fn connect_page(app: &AppHandle, account: &str, page: &str) -> Result<bool, String> {
    let next = page_target(page, site(app).mock.as_deref())?;
    connect_to(app, account, Some(next)).await
}

async fn connect_to(app: &AppHandle, account: &str, next: Option<Url>) -> Result<bool, String> {
    let site = site(app);
    let login: Url = site.login.parse().map_err(|_| "That isn’t a Twitch page.")?;
    open_url(app, account, login)?;
    let label = format!("{PREFIX}{account}");
    super::login::follow(app, label.clone(), (1100.0, 820.0), CONNECT_FOR);
    let until = std::time::Instant::now() + CONNECT_FOR;
    while std::time::Instant::now() < until {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let Some(w) = app.get_webview_window(&label) else {
            return Ok(false);
        };
        if login_state(&w, &site).await == Some(true) {
            // V113-14 Only this account's login stays: another one is cleared, with the same
            // line as a sign-in for the wrong user.
            let other = match owner(app, &w, &site).await {
                Some((id, login)) if id != account => Some(login),
                Some(_) => None,
                None => {
                    eprintln!("twitch window: couldn't check whose login it is; kept");
                    None
                }
            };
            // V113-14 The profile's process outlives this window, so the change is written.
            let _ = keeper(app, account);
            if other.is_some() {
                clear_login(&w).await;
                let _ = w.clear_all_browsing_data();
            } else {
                set_connected(app, account, true);
                if let Some(next) = next {
                    w.navigate(next).map_err(|e| e.to_string())?;
                    let _ = w.set_focus();
                    return Ok(true);
                }
            }
            let _ = w.close();
            // V113-14 Gone before this returns: the next check (7TV) won't hit a closing window.
            gone(app, &label).await;
            return match other {
                Some(login) => Err(cyex_auth::AuthError::OtherUser(login).to_string()),
                None => Ok(true),
            };
        }
    }
    Ok(false)
}

/// Waits up to 3 s for the window `label` to be gone.
async fn gone(app: &AppHandle, label: &str) {
    for _ in 0..30 {
        if app.get_webview_window(label).is_none() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// V113-14 Whose Twitch login `window`'s profile holds: (user id, login), from Twitch's
/// validate (the login mock: from its cookie). `None`: couldn't tell.
async fn owner(app: &AppHandle, window: &tauri::WebviewWindow, site: &Site) -> Option<(String, String)> {
    // L120 Through `cookies` (CDP on Windows, WebKit's cookie manager on Linux).
    let json = super::cookies::for_url(window, &site.page).await?;
    let token = session_token(&json, &site.domain)?;
    if site.mock.is_some() {
        return mock_owner(&token);
    }
    let http = &app.state::<crate::auth::Auth>().http;
    let v = cyex_twitch::id::validate(http, &token).await.ok()?;
    (!v.user_id.is_empty()).then_some((v.user_id, v.login))
}

/// The login mock's `auth-token` is `u<user id>.<n>`; its login is `mock<user id>`.
fn mock_owner(token: &str) -> Option<(String, String)> {
    let id = token.strip_prefix('u')?.split('.').next()?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| (id.to_owned(), format!("mock{id}")))
}

/// V108-04 The accounts whose Twitch pages are signed in (as last seen by `connect`).
pub fn connected(app: &AppHandle) -> Vec<String> {
    crate::auth::accounts(app)
        .list
        .into_iter()
        .filter(|a| marker(app, &a.user_id).is_some_and(|m| m.exists()))
        .map(|a| a.user_id)
        .collect()
}

fn set_connected(app: &AppHandle, account: &str, on: bool) {
    let Some(m) = marker(app, account) else {
        return;
    };
    let changed = if on {
        !m.exists() && m.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&m, b"").is_ok()
    } else {
        std::fs::remove_file(&m).is_ok()
    };
    if changed {
        use tauri::Emitter;
        let _ = app.emit(PAGES_CHANGED, connected(app));
    }
}

/// Next to the profile folder, not in it: WebView2 owns that one.
fn marker(app: &AppHandle, account: &str) -> Option<PathBuf> {
    profile_dir(app, account).map(|d| d.with_extension("connected"))
}

/// V108-K1 A sign-in in the app's window (`windows::sign_in`) leaves its Twitch login with
/// the account: twitch.tv's cookies from that window (`login_cookies`) go into the account's
/// profile, so its Twitch pages and 7TV's sign-in find Twitch signed in. V113-14 7TV's private
/// window too (`cosmetics::sign_in`). `true` once the profile holds the session (it then
/// counts as connected).
pub async fn adopt(app: &AppHandle, account: &str, all_cookies: &str) -> bool {
    let site = site(app);
    let Some(params) = twitch_cookies(all_cookies, &site.domain) else {
        return false;
    };
    let Some(window) = profile_window(app, account) else {
        return false;
    };
    let set = super::cookies::set(&window, params).await;
    let kept = set && login_state(&window, &site).await == Some(true);
    if kept {
        set_connected(app, account, true);
    }
    kept
}

/// V113-14 Every cookie of `window`'s profile (`Network.getAllCookies`), for `adopt`. The one
/// place a login is read out of a window. L120 Off Windows WebKit answers per page: Twitch's
/// pages and the login's own (the login mock's, in a mocks build).
pub(crate) async fn login_cookies(window: &tauri::WebviewWindow) -> Option<String> {
    super::cookies::all(window, &site(window.app_handle()).page).await
}

/// V113-14 Clears every cookie of `window`'s profile (`Network.clearBrowserCookies`, awaited,
/// unlike `clear_all_browsing_data`). `true` when it went through.
pub(crate) async fn clear_login(window: &tauri::WebviewWindow) -> bool {
    for _ in 0..3 {
        if super::cookies::clear(window).await {
            return true;
        }
        // A window just made may not answer yet.
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
    false
}

/// V113-14 Whether the account's profile holds Twitch's login (`auth-token`), checked in it,
/// not by the marker; the marker follows what's found. No folder yet: no login, no window.
/// A wipe running for it is waited for (up to 10 s); an open window that doesn't answer (one
/// that is closing) is asked again in the profile's `keeper`.
pub async fn holds_login(app: &AppHandle, account: &str) -> bool {
    for _ in 0..100 {
        if !wiping(account) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    if !profile_dir(app, account).is_some_and(|d| d.exists()) {
        return false;
    }
    let site = site(app);
    let mut state = None;
    if let Some(w) = app.get_webview_window(&format!("{PREFIX}{account}")) {
        state = login_state(&w, &site).await;
    }
    if state.is_none()
        && let Some(w) = keeper(app, account)
    {
        state = login_state(&w, &site).await;
        if state.is_none() {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            state = login_state(&w, &site).await;
        }
    }
    if let Some(held) = state {
        set_connected(app, account, held);
    }
    state == Some(true)
}

/// A window in the account's profile: its Twitch window, else its `keeper`.
fn profile_window(app: &AppHandle, account: &str) -> Option<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window(&format!("{PREFIX}{account}")) {
        let _ = keeper(app, account);
        return Some(w);
    }
    keeper(app, account)
}

/// V113-14 How long the profile's hidden window stays after its last use. WebView2 keeps cookie
/// changes in memory and writes them out within about 30 s; a profile whose last window closes
/// sooner can lose a login just set, or keep one just cleared (seen in `session-check.mjs`).
const KEEP_FOR: std::time::Duration = std::time::Duration::from_secs(60);

/// Last use of each profile's keeper, by account.
static KEEPERS: std::sync::Mutex<Vec<(String, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

fn keeper_label(account: &str) -> String {
    let safe: String = account.chars().filter(char::is_ascii_alphanumeric).collect();
    format!("{PREFIX}keep-{safe}")
}

/// V113-14 A hidden blank window in the account's profile that stays `KEEP_FOR` after its last
/// use, so the profile's browser process (shared by every window in it) outlives a window that
/// just closed and its cookie changes reach the disk. Every check, copy and clear runs in it.
pub(crate) fn keeper(app: &AppHandle, account: &str) -> Option<tauri::WebviewWindow> {
    let label = keeper_label(account);
    {
        let mut k = KEEPERS.lock().unwrap_or_else(|p| p.into_inner());
        k.retain(|(a, _)| a != account);
        k.push((account.to_owned(), std::time::Instant::now()));
    }
    if let Some(w) = app.get_webview_window(&label) {
        return Some(w);
    }
    let dir = profile_dir(app, account)?;
    let built = WebviewWindowBuilder::new(app, &label, WebviewUrl::External("about:blank".parse().expect("valid")))
        .data_directory(dir)
        .visible(false)
        .build();
    match built {
        Ok(w) => {
            let (app, account) = (app.clone(), account.to_owned());
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    let last = KEEPERS
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .iter()
                        .find(|(a, _)| *a == account)
                        .map(|(_, t)| *t);
                    if last.is_none_or(|t| t.elapsed() >= KEEP_FOR) {
                        release_keeper(&app, &account);
                        return;
                    }
                }
            });
            Some(w)
        }
        Err(e) => {
            eprintln!("twitch window: the account's profile: {e}");
            None
        }
    }
}

/// The keeper goes now.
fn release_keeper(app: &AppHandle, account: &str) {
    KEEPERS.lock().unwrap_or_else(|p| p.into_inner()).retain(|(a, _)| a != account);
    if let Some(w) = app.get_webview_window(&keeper_label(account)) {
        let _ = w.destroy();
    }
}

/// V113-11 A sign-in ran in the account's own profile (`window` is in it): it counts as
/// Twitch pages connected once twitch.tv's login is there. `true` when it is.
pub async fn confirm(app: &AppHandle, account: &str, window: &tauri::WebviewWindow) -> bool {
    // V113-14 The sign-in window closes next: the profile's process stays so the login is written.
    let _ = keeper(app, account);
    let kept = login_state(window, &site(app)).await == Some(true);
    if kept {
        set_connected(app, account, true);
    }
    kept
}

/// V119-26 Whether `window` holds a Twitch login, whoever's.
pub(crate) async fn signed_in(window: &tauri::WebviewWindow) -> bool {
    login_state(window, &site(window.app_handle())).await == Some(true)
}

/// V119-26 Whether the login in `window` is `account`'s; `None`: couldn't tell.
pub(crate) async fn is_login_of(window: &tauri::WebviewWindow, account: &str) -> Option<bool> {
    let app = window.app_handle();
    owner(app, window, &site(app)).await.map(|(id, _)| id == account)
}

/// Whether `window`'s profile holds twitch.tv's login (`auth-token`); `None`: couldn't tell.
async fn login_state(window: &tauri::WebviewWindow, site: &Site) -> Option<bool> {
    // L61 L120 Through `cookies` (CDP on Windows, WebKit's cookie manager on Linux).
    super::cookies::for_url(window, &site.page).await.and_then(|j| has_session(&j, &site.domain))
}

/// V113-14 Where Twitch's login lives: twitch.tv, or the local login mock in a mocks build
/// (`CYEX_TWITCH_LOGIN_MOCK`, test data folder only; refused = nowhere, never Twitch).
pub(crate) struct Site {
    /// The page whose cookies hold the login.
    page: String,
    /// The cookie domain of the login.
    domain: String,
    /// "Connect Twitch pages" opens here.
    login: String,
    /// The mock's `127.0.0.1:<port>`, if it's one.
    pub(crate) mock: Option<String>,
}

pub(crate) fn site(app: &AppHandle) -> Site {
    site_of(login_mock(app))
}

fn site_of(mock: Option<String>) -> Site {
    match mock {
        Some(base) => Site {
            page: format!("{base}/"),
            domain: "127.0.0.1".into(),
            login: format!("{base}/login"),
            mock: base.strip_prefix("http://").map(str::to_owned),
        },
        None => Site {
            page: "https://www.twitch.tv/".into(),
            domain: "twitch.tv".into(),
            login: "https://www.twitch.tv/login".into(),
            mock: None,
        },
    }
}

#[cfg(feature = "mocks")]
fn login_mock(app: &AppHandle) -> Option<String> {
    crate::mock_url::gated(app, &["CYEX_TWITCH_LOGIN_MOCK"], "Twitch login").unwrap_or_else(|_| Some("http://127.0.0.1:0".into()))
}

/// R10 No mock outside a mocks build.
#[cfg(not(feature = "mocks"))]
fn login_mock(_: &AppHandle) -> Option<String> {
    None
}

/// On the login mock (`host:port`), if there is one.
pub(crate) fn on_mock(url: &Url, mock: Option<&str>) -> bool {
    mock.is_some_and(|m| url.scheme() == "http" && url.host_str() == Some("127.0.0.1") && url.port().is_some_and(|p| format!("127.0.0.1:{p}") == m))
}

/// A cookie of the login's site: `domain` or below it.
fn on_domain(cookie_domain: &str, domain: &str) -> bool {
    let d = cookie_domain.trim_start_matches('.');
    d == domain || d.ends_with(&format!(".{domain}"))
}

/// `Network.setCookies`' params with the twitch.tv cookies of `Network.getAllCookies`'
/// answer, or `None` without Twitch's login among them. Session cookies stay session ones.
fn twitch_cookies(json: &str, site: &str) -> Option<String> {
    if has_session(json, site) != Some(true) {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let cookies: Vec<serde_json::Value> = v
        .get("cookies")?
        .as_array()?
        .iter()
        .filter(|c| on_domain(c.get("domain").and_then(|x| x.as_str()).unwrap_or_default(), site))
        .map(|c| {
            let mut out = serde_json::Map::new();
            for key in ["name", "value", "domain", "path", "secure", "httpOnly", "sameSite"] {
                if let Some(x) = c.get(key) {
                    out.insert(key.to_owned(), x.clone());
                }
            }
            if c.get("session").and_then(serde_json::Value::as_bool) != Some(true)
                && let Some(x) = c.get("expires")
            {
                out.insert("expires".to_owned(), x.clone());
            }
            serde_json::Value::Object(out)
        })
        .collect();
    Some(serde_json::json!({ "cookies": cookies }).to_string())
}

/// Whether `Network.getCookies`' answer holds twitch.tv's login (`auth-token`).
fn has_session(json: &str, site: &str) -> Option<bool> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v.get("cookies")?.as_array()?;
    Some(session_token(json, site).is_some())
}

/// The login's `auth-token` value in `Network.getCookies`' answer, if it's there.
fn session_token(json: &str, site: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v.get("cookies")?.as_array()?.iter().find_map(|c| {
        let s = |k: &str| c.get(k).and_then(|x| x.as_str()).unwrap_or_default();
        (s("name") == "auth-token" && !s("value").is_empty() && on_domain(s("domain"), site)).then(|| s("value").to_owned())
    })
}

/// The account's Twitch web profile folder; 7TV's window borrows it for "both" (V1051-02).
pub(crate) fn profile_dir(app: &AppHandle, account: &str) -> Option<PathBuf> {
    let safe: String = account.chars().filter(char::is_ascii_alphanumeric).collect();
    (!safe.is_empty()).then(|| {
        crate::paths::local(app).ok().map(|d| d.join("twitch").join(safe))
    })?
}

/// Payment and sign-in pop-ups: a small window sharing the page's profile, so the
/// opener keeps talking to it. Anything else opens in the browser.
pub(crate) fn popup(app: &AppHandle, url: Url, features: NewWindowFeatures) -> NewWindowResponse<tauri::Wry> {
    if !(is_twitch(&url) || is_payment(&url) || url.scheme() == "about") {
        if url.scheme() == "https" {
            let _ = crate::sys::browsers::open_url(app, url.as_str());
        }
        return NewWindowResponse::Deny;
    }
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let label = format!("{PREFIX}pop-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let built = WebviewWindowBuilder::new(
        app,
        label,
        WebviewUrl::External("about:blank".parse().expect("valid")),
    )
    .window_features(features)
    .title(url.host_str().unwrap_or("Twitch"))
    .on_document_title_changed(|w, title| {
        let _ = w.set_title(&title);
    })
    // Bank checks (3-D Secure) can go anywhere on https.
    .on_navigation(|u| u.scheme() == "https" || u.scheme() == "about")
    .build();
    match built {
        Ok(window) => NewWindowResponse::Create { window },
        Err(e) => {
            eprintln!("twitch window: pop-up failed: {e}");
            NewWindowResponse::Deny
        }
    }
}

/// V110-F87 Over `https` only: a plain `http://` page of the same name can be anyone's on an
/// open network, and it would get the app's skin and the profile's cookies.
fn host_is(url: &Url, domain: &str) -> bool {
    url.scheme() == "https"
        && url
            .host_str()
            .is_some_and(|h| h == domain || h.ends_with(&format!(".{domain}")))
}

pub(super) fn is_twitch(url: &Url) -> bool {
    host_is(url, "twitch.tv")
}

/// Hosts Twitch's checkout and sign-in send the page to: PayPal, Braintree, Xsolla,
/// Recurly, Amazon (paying and signing in), Google and Apple sign-in.
fn is_payment(url: &Url) -> bool {
    [
        "paypal.com",
        "braintreegateway.com",
        "xsolla.com",
        "recurly.com",
        "amazon.com",
        "amazon.de",
        "amazon.co.uk",
        "accounts.google.com",
        "appleid.apple.com",
    ]
    .iter()
    .any(|d| host_is(url, d))
}

/// V116-31 V116-35 Twitch's own logo keeps Twitch's colours on every theme. The skin recolours
/// the brand variables and `color`, which Twitch's glitch logo reads for its body and eyes; inside
/// the logo's link they go back to Twitch purple, so its own markup paints itself (body and eyes
/// purple, the face white). Only the parts Twitch's animated logo names get a fill, never every
/// path: forcing all of them filled the face too. The home link and the nav logo only, nothing
/// else with "logo" in a class name.
const TWITCH_LOGO: &str = concat!(
    "html body :is(a[aria-label=\"Twitch Home\"], a[data-a-target=\"home-link\"], ",
    "[data-a-target=\"top-nav-twitch-logo\"]) ",
    "{ color: #9146FF !important; --color-fill-brand: #9146FF !important; ",
    "--color-twitch-purple: #9146FF !important; --color-twitch-purple-9: #9146FF !important; ",
    "--color-accent: #9146FF !important; --color-text-link: #9146FF !important; } ",
    "html body :is(a[aria-label=\"Twitch Home\"], a[data-a-target=\"home-link\"], ",
    "[data-a-target=\"top-nav-twitch-logo\"]) svg :is([class*=\"ScBody\"], [class*=\"ScEyes\"]) ",
    "{ fill: #9146FF !important; } ",
    "html body :is(a[aria-label=\"Twitch Home\"], a[data-a-target=\"home-link\"], ",
    "[data-a-target=\"top-nav-twitch-logo\"]) svg [class*=\"ScFace\"] ",
    "{ fill: #FFFFFF !important; } "
);

/// V107-Mz: the Bits page (`/bits`) shows only the packages: the info text, FAQ, banner and
/// promo callouts go. Twitch's own stable `bits-landing-page*` class names, no hashed ones;
/// they only exist on that page, so no path check is needed.
const BITS_ONLY: &str = concat!(
    // Promo column (power-ups image, text, list, links), banner, FAQ, callouts: gone, whatever
    // the wrapper is called, by class, by the `how-to-cheer` anchor and by the banner image.
    ".bits-landing-page__content--left-pane, .bits-landing-page__gems-banner, .bits-landing-page-faq, ",
    ".bits-landing-page-cheermote-description, .bits-landing-page-text-section, ",
    "[class*=\"subtember-callout\"], #how-to-cheer, div:has(> #how-to-cheer), ",
    "img[src*=\"power-ups-animated-banner\"], .bits-landing-page :is(figure, picture):has(img[src*=\"power-ups\"]) ",
    "{ display: none !important; } ",
    // What stays: one centred column, normal flow (no inline-block or float next to the promo).
    ".bits-landing-page__content, .bits-landing-page__content > div, .bits-landing-page__content--right-pane, ",
    ".bits-landing-page-right-pane { display: block !important; float: none !important; position: static !important; ",
    "width: 100% !important; max-width: 720px !important; margin-left: auto !important; margin-right: auto !important; ",
    "padding-left: 0 !important; padding-right: 0 !important; box-sizing: border-box !important; } ",
    ".bits-landing-page-right-pane__buy-bits-title-container { display: flex !important; align-items: center !important; ",
    "justify-content: space-between !important; text-align: left !important; }"
);

/// V107-H12: fallback when Twitch's class names differ (hashed): on `/bits` only, finds the
/// package price buttons, the "Buy Bits" heading and the balance by their text, hides every
/// sibling subtree (up to 6 levels above their common container) that holds none of them,
/// and lays the kept column out at 720 px centred. Reads and styles only; never clicks.
const BITS_FALLBACK_JS: &str = r#"
const bitsOnly = () => {
  if (!location.pathname.startsWith('/bits') || !document.body) return;
  const price = /(^|\s)(US\$|\$|€|£)\s?\d|\d\s?(€|£|USD|EUR)(\s|$)/;
  const keep = [];
  for (const b of document.body.querySelectorAll('button, a')) {
    const t = (b.textContent || '').trim();
    if (t.length < 24 && price.test(t)) keep.push(b);
  }
  if (!keep.length) return;
  for (const h of document.body.querySelectorAll('h1, h2, h3, p, span, div')) {
    if (h.children.length) continue;
    const t = (h.textContent || '').trim();
    if (/^Buy Bits$/i.test(t) || /^You have\b.*\bBits?\b/i.test(t)) keep.push(h);
  }
  let box = keep[0];
  while (box && !keep.every((k) => box.contains(k))) box = box.parentElement;
  if (!box) return;
  const chain = [];
  let up = box;
  for (let i = 0; i < 6 && up && up !== document.body; i++) { chain.push(up); up = up.parentElement; }
  const inChain = new Set(chain);
  for (const el of chain) {
    el.style.setProperty('width', '100%', 'important');
    el.style.setProperty('float', 'none', 'important');
    el.style.setProperty('position', 'static', 'important');
    el.style.setProperty('box-sizing', 'border-box', 'important');
    const par = el.parentElement;
    if (!par || par === document.body) continue;
    if (el !== box) { el.style.setProperty('max-width', '100%', 'important'); }
    for (const sib of par.children) {
      if (inChain.has(sib) || /^(SCRIPT|STYLE|LINK|META)$/.test(sib.tagName)) continue;
      if (keep.some((k) => sib.contains(k))) continue;
      sib.style.setProperty('display', 'none', 'important');
    }
  }
  box.style.setProperty('max-width', '720px', 'important');
  box.style.setProperty('margin', '0 auto', 'important');
  box.style.setProperty('display', 'block', 'important');
};
let bitsTimer = 0;
new MutationObserver(() => { clearTimeout(bitsTimer); bitsTimer = setTimeout(bitsOnly, 200); })
  .observe(document, { childList: true, subtree: true });
"#;

/// The skin: Twitch's theme variables set to the app's tokens (`ui/src/design/tokens.css`),
/// the accent in place of Twitch purple, small corners, the app font, no side or top nav.
/// Runs in every frame, so it checks it's Twitch's top page before touching anything.
pub fn skin(look: &ThemeLook) -> String {
    skin_for(look, None)
}

/// V116-SG12 The skin, also on the login mock's `127.0.0.1:<port>` (mocks builds; `None` elsewhere,
/// so it runs on twitch.tv only).
pub fn skin_for(look: &ThemeLook, mock: Option<&str>) -> String {
    let theme = look.theme;
    let a = &look.accent;
    // A custom theme's colors (U8), else the built-in ones.
    let p = look
        .palette
        .clone()
        .unwrap_or_else(|| palette::palette(theme, &Default::default()));
    let token = |k: &str| p.tokens.get(k).map_or("", String::as_str);
    let (bg, surface, elevated, elevated2, border, text, muted) = (
        token("bg"),
        token("surface"),
        token("elevated"),
        token("elevated-2"),
        token("border"),
        token("text"),
        token("muted"),
    );
    let (mix_to, twilight) = match theme {
        Theme::Dark => ("black", 1),
        Theme::Light => ("white", 0),
    };
    let (fill, hover, link, ink) = (&a.accent, &a.accent_hover, &a.accent_text, &a.accent_ink);
    // Twitch's accent scale (`--color-accent-primary-1..5`): dark pages use 4 for fills and 5
    // for text, light ones 2 for both.
    let primary = match theme {
        Theme::Dark => [
            format!("color-mix(in srgb, {link} 70%, white)"),
            link.clone(),
            hover.clone(),
            fill.clone(),
            link.clone(),
        ],
        Theme::Light => [
            format!("color-mix(in srgb, {link} 80%, black)"),
            link.clone(),
            hover.clone(),
            fill.clone(),
            fill.clone(),
        ],
    };
    let font = "'IBM Plex Sans', 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif";
    let mut vars: Vec<(String, String)> = [
        ("background-body", bg),
        ("background-base", surface),
        ("background-alt", elevated),
        ("background-alt-2", elevated2),
        ("background-float", elevated),
        ("border-base", border),
        ("text-base", text),
        ("text-alt", text),
        ("text-alt-2", muted),
    ]
    .iter()
    .map(|(k, v)| (format!("color-{k}"), (*v).to_owned()))
    .collect();
    for k in [
        "text-link",
        "text-link-hover",
        "text-link-active",
        "text-link-focus",
        "text-link-visited",
        "text-button-text",
    ] {
        vars.push((format!("color-{k}"), link.clone()));
    }
    for k in [
        "twitch-purple",
        "accent",
        "fill-brand",
        "border-brand",
        "background-accent",
        "background-button-primary-default",
        "background-button-primary-active",
        "background-button-brand",
        "border-input-focus",
        "border-input-checkbox-focus",
        "border-input-checkbox-checked",
        "background-input-checked",
        "background-input-checkbox-checked",
        "background-progress-status",
        "background-range-fill",
        "border-range-handle",
        "background-interactable-selected",
    ] {
        vars.push((format!("color-{k}"), fill.clone()));
    }
    for k in [
        "background-button-primary-hover",
        "background-button-brand-hover",
        "background-input-checkbox-checked-hover",
    ] {
        vars.push((format!("color-{k}"), hover.clone()));
    }
    vars.push(("color-text-button-primary".into(), ink.clone()));
    for (i, v) in primary.iter().enumerate() {
        vars.push((format!("color-accent-primary-{}", i + 1), v.clone()));
    }
    // 1-8 deep, 9 the fill, 10 hover, 11 text, 12-15 light.
    for (n, pct) in [
        (1, 15),
        (2, 22),
        (3, 30),
        (4, 40),
        (5, 52),
        (6, 64),
        (7, 76),
        (8, 88),
    ] {
        vars.push((
            format!("color-twitch-purple-{n}"),
            format!("color-mix(in srgb, {fill} {pct}%, {mix_to})"),
        ));
    }
    vars.push(("color-twitch-purple-9".into(), fill.clone()));
    vars.push(("color-twitch-purple-10".into(), hover.clone()));
    vars.push(("color-twitch-purple-11".into(), link.clone()));
    for (n, pct) in [(12, 75), (13, 55), (14, 35), (15, 18)] {
        vars.push((
            format!("color-twitch-purple-{n}"),
            format!("color-mix(in srgb, {link} {pct}%, white)"),
        ));
    }
    for k in ["border-radius", "button-border-radius", "input-border-radius"] {
        for size in ["small", "default", "medium", "large"] {
            vars.push((format!("{k}-{size}"), "3px".into()));
        }
    }
    vars.push(("font-base".into(), font.into()));
    vars.push(("font-display".into(), font.into()));
    let vars: String = vars
        .iter()
        .map(|(k, v)| format!("--{k}: {v} !important;"))
        .collect::<Vec<_>>()
        .join(" ");
    // Twitch sets its tokens on `:root` and again on regions and buttons that override
    // them; ours win on all of those.
    let css = format!(
        "html:root, html body, html body .tw-root--theme-dark, html body .tw-root--theme-light,          [class*=\"ScTokenOverrideCSSVars\"], [class*=\"ScAccentRegionCssVars\"],          [class*=\"ScCoreButton\"] {{ {vars} }}          html body {{ background: {bg} !important; }}          .top-nav, [data-a-target=\"top-nav-container\"], #side-nav, [data-test-selector=\"side-nav\"],          .side-nav, #twilight-sticky-footer-root, .persistent-player {{ display: none !important; }}"
    );
    let css = format!("{css} {BITS_ONLY} {} {} {TWITCH_LOGO}", super::login::CSS, modal_css(theme, bg, elevated, border));
    let css = serde_json::to_string(&css).unwrap_or_default();
    // V116-SG12 The login mock's host too, in mocks builds only.
    let host = serde_json::to_string(mock.unwrap_or("")).unwrap_or_default();
    // Runs before the page has a root element: waits for one, and puts the style back if
    // the page drops it.
    format!(
        "(() => {{ const mock = {host}; \
         if (window.top !== window || !(/(^|\\.)twitch\\.tv$/.test(location.hostname) || (mock && location.host === mock))) return; \
         try {{ localStorage.setItem('twilight.theme', '{twilight}'); }} catch {{}} \
         const add = () => {{ const html = document.documentElement; \
         if (html) {{ if (location.pathname.startsWith('/products/')) html.dataset.cyexPage = 'products'; else delete html.dataset.cyexPage; }} \
         if (document.getElementById('cyex-skin')) return; \
         const root = document.head || document.documentElement; if (!root) return; \
         const s = document.createElement('style'); s.id = 'cyex-skin'; s.textContent = {css}; \
         root.appendChild(s); }}; \
         new MutationObserver(add).observe(document, {{ childList: true, subtree: true }}); \
         add(); {bits} {auth} }})();",
        bits = BITS_FALLBACK_JS,
        auth = super::login::JS
    )
}

/// V116-SG12 Twitch's login over another page (the "Log in to Twitch" modal on a products page)
/// and the products page itself: the backdrop is the app's ground instead of a black veil, the
/// login card an elevated panel with a 1px border and 3px corners, centred. The card and the
/// backdrop are found by `login::JS` (`cyex-auth-card`, `cyex-auth-scrim`); Twitch's modal class
/// names are a fallback. No coloured edges.
fn modal_css(theme: Theme, bg: &str, elevated: &str, border: &str) -> String {
    let shadow = match theme {
        Theme::Dark => "rgba(0, 0, 0, 0.45)",
        Theme::Light => "rgba(0, 0, 0, 0.16)",
    };
    format!(
        "html[data-cyex-auth] :is(.cyex-auth-scrim, .ReactModal__Overlay, [class*=\"ModalBackdrop\"]) {{ \
         background: {bg} !important; backdrop-filter: none !important; }} \
         html[data-cyex-auth] .cyex-auth-scrim {{ display: flex !important; align-items: center !important; \
         justify-content: center !important; }} \
         html[data-cyex-auth] .cyex-auth-card {{ background: {elevated} !important; border: 1px solid {border} !important; \
         border-radius: 3px !important; box-shadow: 0 16px 48px {shadow} !important; }} \
         html[data-cyex-auth] .cyex-auth-scrim .cyex-auth-card {{ margin: auto !important; }} \
         html[data-cyex-page=\"products\"] body, html[data-cyex-page=\"products\"] :is(#root, main) {{ \
         background: {bg} !important; }}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v116_38_checkout_stage_from_the_address() {
        use CheckoutStage::*;
        let at = |u: &str| checkout_stage(&u.parse().unwrap(), Some("127.0.0.1:5310"));
        assert_eq!(at("https://www.twitch.tv/products/vixi/ticket?months=1"), Checkout);
        assert_eq!(at("https://www.twitch.tv/login?redirect=x"), Checkout);
        assert_eq!(at("https://passport.twitch.tv/two_factor"), Checkout);
        assert_eq!(at("https://www.paypal.com/checkoutnow?token=x"), Checkout);
        assert_eq!(at("about:blank"), Checkout);
        assert_eq!(at("https://www.twitch.tv/products/vixi/ticket/success"), Done);
        assert_eq!(at("https://www.twitch.tv/products/vixi?status=success"), Done);
        assert_eq!(at("https://www.twitch.tv/subs/vixi/thank-you"), Done);
        assert_eq!(at("https://www.twitch.tv/subs/vixi/Confirmation"), Done);
        assert_eq!(at("http://127.0.0.1:5310/products/vixi/success"), Done);
        assert_eq!(at("https://www.twitch.tv/vixi"), Left);
        assert_eq!(at("https://www.twitch.tv/"), Left);
        // Not Twitch: never "done", whatever the address says; plain http is no Twitch page.
        assert_eq!(at("https://example.com/success"), Checkout);
        assert_eq!(at("http://www.twitch.tv/products/vixi/success"), Checkout);
        assert_eq!(at("http://127.0.0.1:9999/products/vixi/success"), Checkout);
    }

    #[test]
    fn session_cookie_is_found() {
        let yes = r#"{"cookies":[{"name":"unique_id","domain":".twitch.tv","value":"x"},{"name":"auth-token","domain":".twitch.tv","value":"abc"}]}"#;
        assert_eq!(has_session(yes, "twitch.tv"), Some(true));
        assert_eq!(has_session(r#"{"cookies":[{"name":"auth-token","domain":".twitch.tv","value":""}]}"#, "twitch.tv"), Some(false));
        assert_eq!(has_session(r#"{"cookies":[{"name":"auth-token","domain":"evil.example","value":"a"}]}"#, "twitch.tv"), Some(false));
        assert_eq!(has_session(r#"{"cookies":[{"name":"auth-token","domain":"nottwitch.tv","value":"a"}]}"#, "twitch.tv"), Some(false));
        assert_eq!(has_session("nope", "twitch.tv"), None);
        // V113-14 The login mock's cookie counts only for the mock's site.
        let mock = r#"{"cookies":[{"name":"auth-token","domain":"127.0.0.1","value":"m"}]}"#;
        assert_eq!(has_session(mock, "127.0.0.1"), Some(true));
        assert_eq!(has_session(mock, "twitch.tv"), Some(false));
    }

    #[test]
    fn v113_14_whose_login_it_is() {
        let json = r#"{"cookies":[{"name":"auth-token","domain":".twitch.tv","value":"abc"}]}"#;
        assert_eq!(session_token(json, "twitch.tv").as_deref(), Some("abc"));
        assert_eq!(session_token(json, "127.0.0.1"), None);
        assert_eq!(mock_owner("u1294600497.3"), Some(("1294600497".into(), "mock1294600497".into())));
        assert_eq!(mock_owner("mock-1"), None);
        assert_eq!(mock_owner("u.1"), None);
        assert_eq!(mock_owner("uabc.1"), None);
    }

    #[test]
    fn v113_14_the_site_is_twitch_unless_a_mock_is_named() {
        let real = site_of(None);
        assert_eq!((real.page.as_str(), real.domain.as_str(), real.login.as_str()), ("https://www.twitch.tv/", "twitch.tv", "https://www.twitch.tv/login"));
        assert_eq!(real.mock, None);
        let m = site_of(Some("http://127.0.0.1:5310".into()));
        assert_eq!((m.page.as_str(), m.domain.as_str(), m.login.as_str()), ("http://127.0.0.1:5310/", "127.0.0.1", "http://127.0.0.1:5310/login"));
        assert_eq!(m.mock.as_deref(), Some("127.0.0.1:5310"));
        let u = |s: &str| s.parse::<Url>().unwrap();
        assert!(on_mock(&u("http://127.0.0.1:5310/login"), m.mock.as_deref()));
        assert!(!on_mock(&u("http://127.0.0.1:5311/login"), m.mock.as_deref()));
        assert!(!on_mock(&u("https://127.0.0.1:5310/login"), m.mock.as_deref()));
        assert!(!on_mock(&u("http://127.0.0.1:5310/login"), None));
    }

    #[test]
    fn only_twitch_cookies_are_kept_and_only_with_the_login() {
        let all = r#"{"cookies":[
            {"name":"auth-token","value":"a","domain":".twitch.tv","path":"/","expires":2e9,"size":11,"httpOnly":false,"secure":true,"session":false,"sameSite":"None"},
            {"name":"sid","value":"s","domain":"id.twitch.tv","path":"/","expires":-1,"httpOnly":true,"secure":true,"session":true},
            {"name":"x","value":"y","domain":".evil.example","path":"/","expires":-1,"session":true}
        ]}"#;
        let v: serde_json::Value = serde_json::from_str(&twitch_cookies(all, "twitch.tv").expect("kept")).expect("json");
        let c = v["cookies"].as_array().expect("list");
        assert_eq!(c.len(), 2);
        assert_eq!(c[0]["expires"], 2e9);
        assert!(c[0].get("size").is_none() && c[0].get("session").is_none());
        assert!(c[1].get("expires").is_none() && c[1]["httpOnly"] == true);
        assert_eq!(twitch_cookies(r#"{"cookies":[{"name":"sid","value":"s","domain":"id.twitch.tv"}]}"#, "twitch.tv"), None);
    }

    /// L52 The Linux capture as it runs: a dotted cookie read from WebKit's jar, through the
    /// protocol shape and the Twitch filter, goes back in dotted, so it reaches every twitch.tv
    /// host (a bare `twitch.tv` would be that host's alone).
    #[test]
    fn l52_a_jar_login_goes_back_in_dotted() {
        use super::super::cookies::{from_cdp, tests::jar, to_cdp};
        let covers = |domain: &str, host: &str| match domain.strip_prefix('.') {
            Some(bare) => host == bare || host.ends_with(&format!(".{bare}")),
            None => host == domain,
        };
        let read = vec![jar("auth-token", "t", ".twitch.tv"), jar("sid", "s", "id.twitch.tv"), jar("x", "y", ".evil.example")];
        let jar_json = to_cdp(&read);
        assert_eq!(has_session(&jar_json, "twitch.tv"), Some(true));
        let written = from_cdp(&twitch_cookies(&jar_json, "twitch.tv").expect("kept"));
        assert_eq!(written.len(), 2);
        assert_eq!(written[0], read[0]);
        for host in ["twitch.tv", "www.twitch.tv", "clips.twitch.tv", "player.twitch.tv"] {
            assert!(covers(&written[0].domain, host), "{host}");
        }
        assert!(!covers(&written[0].domain, "twitch.tv.evil.example"));
        // What the old path wrote: the dot gone, the cookie only for twitch.tv itself.
        assert!(!covers("twitch.tv", "www.twitch.tv"));
        assert_eq!(written[1].domain, "id.twitch.tv");
    }

    #[test]
    fn hosts() {
        let u = |s: &str| s.parse::<Url>().unwrap();
        assert!(is_twitch(&u("https://www.twitch.tv/wallet")) && is_twitch(&u("https://twitch.tv/")));
        assert!(!is_twitch(&u("https://twitch.tv.evil.com/")) && !is_twitch(&u("https://nottwitch.tv/")));
        // V110-F87
        assert!(!is_twitch(&u("http://www.twitch.tv/wallet")) && !is_twitch(&u("ftp://twitch.tv/")));
        assert!(!is_payment(&u("http://www.paypal.com/checkoutnow")));
        assert!(is_payment(&u("https://www.paypal.com/checkoutnow")));
    }

    #[test]
    fn skin_is_one_guarded_script() {
        let look = ThemeLook {
            corners: cyex_settings::schema::Corners::Sharp,
            glass: false,
            theme: Theme::Dark,
            palette: None,
            accent: cyex_core::color::accent_tokens("#145aff", Theme::Dark),
            wallpaper: None,
        };
        let js = skin(&look);
        assert!(js.contains("--color-background-body: #1e1f23"));
        assert!(js.starts_with("(() => {") && js.contains("window.top !== window"));
        assert!(js.contains("--color-twitch-purple-9: #") && js.contains("twilight.theme', '1'"));
        // V107-Mz: the Bits page keeps the packages only; the script stays valid JSON-in-JS.
        assert!(js.contains("bits-landing-page__content--left-pane") && js.contains("bits-landing-page-faq"));
        assert!(js.contains("#how-to-cheer") && js.contains("power-ups-animated-banner"));
        assert!(js.contains("startsWith('/bits')") && js.contains("Buy Bits") && !js.contains("click("));
        assert!(BITS_ONLY.matches('{').count() == BITS_ONLY.matches('}').count());
        // V108-05: login pages hide the third-party and other-device options; sign-up stays.
        assert!(js.contains("html[data-cyex-auth]"));
        assert!(js.contains("aria-label*=") && js.contains("authOnly") && js.contains("sign ?up|create"));
        // V116-SG12 Twitch only, unless a mock host is named.
        assert!(js.contains("const mock = \"\";"));
        // V116-31 V116-35 The logo keeps Twitch's colours, on both themes: the brand variables
        // back inside its link, the body and eyes purple, the face white; no rule fills every
        // path, and nothing else with "logo" in a class is touched.
        assert!(js.contains("a[aria-label=\\\"Twitch Home\\\"]") && js.contains("--color-fill-brand: #9146FF !important"));
        assert!(TWITCH_LOGO.contains("[class*=\"ScFace\"] { fill: #FFFFFF !important; }"));
        assert!(!TWITCH_LOGO.contains(":is(path, g, polygon)") && !TWITCH_LOGO.contains("[class*=\"logo\" i]"));
        assert!(TWITCH_LOGO.matches('{').count() == TWITCH_LOGO.matches('}').count());
        assert!(skin_for(&look, Some("127.0.0.1:5310")).contains("const mock = \"127.0.0.1:5310\";"));
    }

    #[test]
    fn sg12_login_over_a_page_gets_the_app_ground() {
        for theme in [Theme::Dark, Theme::Light] {
            let css = modal_css(theme, "#111", "#222", "#333");
            assert!(css.matches('{').count() == css.matches('}').count());
            assert!(css.contains(".cyex-auth-scrim") && css.contains(".ReactModal__Overlay") && css.contains("background: #111"));
            assert!(css.contains("background: #222") && css.contains("border: 1px solid #333") && css.contains("border-radius: 3px"));
            assert!(css.contains("data-cyex-page=\\\"products\\\"") || css.contains("data-cyex-page=\"products\""));
            // No coloured edges: no one-sided borders.
            assert!(!css.contains("border-left") && !css.contains("border-right"));
        }
        let look = ThemeLook {
            corners: cyex_settings::schema::Corners::Sharp,
            glass: false,
            theme: Theme::Light,
            palette: None,
            accent: cyex_core::color::accent_tokens("#145aff", Theme::Light),
            wallpaper: None,
        };
        let js = skin(&look);
        assert!(js.contains("cyex-auth-scrim") && js.contains("cyexPage = 'products'"));
    }

    #[test]
    fn sg11_checkout_pages_only() {
        let m = Some("127.0.0.1:5310");
        assert!(checkout_url("https://www.twitch.tv/products/xqcow?gift_count=5", None).is_ok());
        assert!(checkout_url("http://127.0.0.1:5310/products/x", m).is_ok());
        assert!(checkout_url("https://www.twitch.tv/login", None).is_err());
        assert!(checkout_url("http://www.twitch.tv/products/x", None).is_err());
        assert!(checkout_url("http://127.0.0.1:5311/products/x", m).is_err());
        assert!(checkout_url("https://evil.example/products/x", None).is_err());
    }

    #[test]
    fn sg14_pages_go_to_the_login_mock_never_twitch() {
        let m = Some("127.0.0.1:5310");
        let real = page_target("https://www.twitch.tv/subs/xqc?x=1", None).unwrap();
        assert_eq!(real.as_str(), "https://www.twitch.tv/subs/xqc?x=1");
        let mocked = page_target("https://www.twitch.tv/subs/xqc?x=1", m).unwrap();
        assert_eq!(mocked.as_str(), "http://127.0.0.1:5310/subs/xqc?x=1");
        assert_eq!(page_target("https://www.twitch.tv/wallet", m).unwrap().as_str(), "http://127.0.0.1:5310/wallet");
        assert!(page_target("https://evil.example/subs/x", m).is_err());
        assert!(page_target("http://www.twitch.tv/subs/x", None).is_err());
    }
}
