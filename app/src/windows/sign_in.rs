//! V108-02 A sign-in in the app: a private, signed-out window (nothing kept after it closes),
//! so another account can sign in than the one the browser knows. Twitch's pages and the
//! sign-in's own redirect (127.0.0.1 only) load here; other links go to the browser.
//! V108-CX It runs in its own browser process and closes blank-first (`private`).
//! V113-11 A sign-in for an account that's already here runs in that account's Twitch pages
//! profile instead (`twitch::profile_dir`, the same flags as its Twitch window), so Twitch's
//! login is typed once per account: the next sign-in, the Twitch pages and 7TV find it there.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use cyex_core::color::Theme;
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::theme;

const PREFIX: &str = "signin-twitch";

/// V113-11 Where a sign-in window keeps Twitch's login.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Profile {
    /// InPrivate, signed out: a new account (or one whose profile can't be found).
    Private,
    /// The account's Twitch pages profile.
    Account(String),
}

/// `account`: the account the sign-in is for, if any; `known`: whether it's here (with a
/// profile folder). Only an account already here gets its profile: adding one starts signed out.
/// V113-14 The rule is `session::runs` (an app window: the profile for an account that's here).
fn profile_for(account: Option<&str>, known: impl Fn(&str) -> bool) -> Profile {
    use super::session::{Runs, Step, runs};
    match account {
        Some(id) if runs(Step::SignIn, crate::auth::open::Place::App, known(id), false) == Runs::Profile => {
            Profile::Account(id.to_owned())
        }
        _ => Profile::Private,
    }
}

/// The open sign-in window: its label and profile.
struct Current {
    label: String,
    profile: Profile,
}

/// V108-CX Each window gets a new label: one that is still closing (`private::close`) never
/// holds up, or gets reused by, the next sign-in.
static SEQ: AtomicU32 = AtomicU32::new(0);
static CURRENT: Mutex<Option<Current>> = Mutex::new(None);

fn current() -> MutexGuard<'static, Option<Current>> {
    CURRENT.lock().unwrap_or_else(|p| p.into_inner())
}

/// Shows `url` in the sign-in window, opening it when it isn't. Closing it cancels the sign-in.
/// `account`: the account it's for, if known (V113-11).
pub fn open(app: &AppHandle, url: &str, account: Option<&str>) -> Result<(), String> {
    let url: Url = url.parse().map_err(|_| "That isn’t Twitch’s sign-in page.")?;
    let accounts = crate::auth::accounts(app);
    let profile = profile_for(account, |id| {
        accounts.get(id).is_some() && super::twitch::profile_dir(app, id).is_some()
    });
    let open_one = {
        let c = current();
        c.as_ref().map(|c| (c.label.clone(), c.profile == profile))
    };
    if let Some((label, same)) = open_one
        && let Some(w) = app.get_webview_window(&label)
    {
        if same {
            w.navigate(url).map_err(|e| e.to_string())?;
            let _ = w.unminimize();
            let _ = w.set_focus();
            return Ok(());
        }
        // Another account's (or a private) window: it goes, this one opens in the right profile.
        forget(&label);
        tauri::async_runtime::spawn(super::private::close(w));
    }
    let label = format!("{PREFIX}-{}", SEQ.fetch_add(1, Ordering::Relaxed));
    let look = theme::look(app);
    let nav_app = app.clone();
    let nav_label = label.clone();
    let pop_app = app.clone();
    // V116-26 The login mock (mocks builds only) loads here too: the in-app sign-in's stand-in.
    let mock = super::twitch::site(app).mock;
    #[cfg(not(windows))]
    let top_mock = mock.clone();
    let dir = match &profile {
        Profile::Account(id) => super::twitch::profile_dir(app, id),
        Profile::Private => None,
    };
    let builder = builder(app, &label, WebviewUrl::External(url), dir)
        .title("Sign in to Twitch")
        .inner_size(520.0, 760.0)
        .min_inner_size(360.0, 300.0)
        .initialization_script(super::twitch::skin(&look))
        .center()
        .theme(Some(match look.theme {
            Theme::Dark => tauri::Theme::Dark,
            Theme::Light => tauri::Theme::Light,
        }))
        .background_color(theme::background(app))
        .on_navigation(move |u| {
            let ok = window_allows(u, mock.as_deref());
            if !ok {
                return may_leave(&nav_app, u, mock.as_deref());
            }
            // V113-13 Twitch's login drops the code from the activate page: show it with the code.
            if let Some(again) = nav_app.state::<crate::auth::Auth>().activate_again(u.as_str()) {
                // Off the navigation callback: the page is only swapped once this one is refused.
                let (app, label) = (nav_app.clone(), nav_label.clone());
                tauri::async_runtime::spawn(async move {
                    if let (Some(w), Ok(url)) = (app.get_webview_window(&label), again.parse::<Url>()) {
                        let _ = w.navigate(url);
                    }
                });
                return false;
            }
            true
        })
        .on_new_window(move |u, features| super::twitch::popup(&pop_app, u, features));
    // L52 The top frame stays on Twitch and the redirect (`frame_nav` lets iframes through).
    // V116-26 The same rule as `on_navigation`: under the login mock its http pages stay too.
    #[cfg(not(windows))]
    let builder = {
        let top = top_guard(top_mock);
        builder.on_page_load(move |w, p| top.seen(&w, &p))
    };
    let window = builder.build().map_err(|e| e.to_string())?;
    *current() = Some(Current {
        label: label.clone(),
        profile,
    });
    super::login::follow(app, label.clone(), (520.0, 760.0), std::time::Duration::from_secs(3600));
    let app = app.clone();
    window.on_window_event(move |e| {
        if let WindowEvent::CloseRequested { api, .. } = e {
            // The window goes our way (blank page first), not WebView2's.
            api.prevent_close();
            app.state::<crate::auth::Auth>().cancel_sign_in();
            forget(&label);
            if let Some(w) = app.get_webview_window(&label) {
                tauri::async_runtime::spawn(super::private::close(w));
            }
        }
    });
    Ok(())
}

/// V113-11 The account's profile (same flags as its Twitch window, none, so both can share
/// the folder at once), else a private window.
fn builder<'a>(
    app: &'a AppHandle,
    label: &'a str,
    url: WebviewUrl,
    profile: Option<PathBuf>,
) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    match profile {
        Some(dir) => WebviewWindowBuilder::new(app, label, url).data_directory(dir),
        None => super::private::builder(app, label, url),
    }
}

/// V108-K1 The sign-in here went through for `account`: its Twitch login goes to the
/// account's Twitch pages profile (`twitch::adopt`) before the window closes, so 7TV's
/// sign-in and the Twitch pages don't ask again. V113-11 A window already in that profile
/// only gets checked (its login is there); a new account's private one is adopted.
pub async fn keep_login(app: &AppHandle, account: &str) {
    let open_one = {
        let c = current();
        c.as_ref().map(|c| (c.label.clone(), c.profile.clone()))
    };
    let Some((label, profile)) = open_one else { return };
    let Some(w) = app.get_webview_window(&label) else {
        return;
    };
    if profile == Profile::Account(account.to_owned()) {
        if !super::twitch::confirm(app, account, &w).await {
            eprintln!("sign-in: Twitch pages: no login in the account's profile");
        }
        return;
    }
    let Some(all) = super::twitch::login_cookies(&w).await else {
        eprintln!("sign-in: couldn't read the window's Twitch login");
        return;
    };
    if !super::twitch::adopt(app, account, &all).await {
        eprintln!("sign-in: Twitch pages: login not kept");
    }
}

/// The sign-in ended: the window goes (without cancelling anything).
pub fn close(app: &AppHandle) {
    let Some(label) = current().take().map(|c| c.label) else {
        return;
    };
    if let Some(w) = app.get_webview_window(&label) {
        tauri::async_runtime::spawn(super::private::close(w));
    }
}

/// V113-11 The open sign-in window in `account`'s profile, if any: signing out of the Twitch
/// pages clears it too.
pub fn in_profile(app: &AppHandle, account: &str) -> Option<tauri::WebviewWindow> {
    let label = {
        let c = current();
        c.as_ref()
            .filter(|c| c.profile == Profile::Account(account.to_owned()))
            .map(|c| c.label.clone())
    }?;
    app.get_webview_window(&label)
}

fn forget(label: &str) {
    let mut c = current();
    if c.as_ref().is_some_and(|c| c.label == label) {
        *c = None;
    }
}

/// What the sign-in window loads: `allowed`, and in a mocks build with the Twitch login mock
/// (`mock`: its `127.0.0.1:<port>`) the mock's pages, V116-26's stand-in sign-in. One rule for
/// `on_navigation` and Linux's top-frame guard (L52), here and in cyex cosmetics' check
/// (`twitch_check`, V119-26).
pub(super) fn window_allows(u: &Url, mock: Option<&str>) -> bool {
    allowed(u) || super::twitch::on_mock(u, mock)
}

/// V119-26 A page `window_allows` doesn't take, for both windows: on Linux an https one passes here,
/// it may be a frame of the page (`frame_nav`; the top frame is `top_guard`'s). Else it doesn't load,
/// and an https page opens in the browser: never refused without a word. Only the host is noted.
pub(super) fn may_leave(app: &AppHandle, u: &Url, mock: Option<&str>) -> bool {
    if super::frame_nav(u) {
        return true;
    }
    eprintln!("sign-in: a page on {} doesn't open in Twitch's window", u.host_str().unwrap_or("no host"));
    // A test run with the login mock never opens a browser.
    if u.scheme() == "https" && mock.is_none() {
        let _ = crate::sys::browsers::open_url(app, u.as_str());
    }
    false
}

/// L52 The guard that goes with `may_leave`.
#[cfg(not(windows))]
pub(super) fn top_guard(mock: Option<String>) -> super::TopGuard<impl Fn(&Url) -> bool> {
    super::TopGuard::new(move |u: &Url| window_allows(u, mock.as_deref()), true)
}

fn allowed(u: &Url) -> bool {
    super::twitch::is_twitch(u) || is_redirect(u) || u.scheme() == "about"
}

/// The sign-in's redirect: `http://localhost:17563/…` or `http://127.0.0.1:17563/…`.
fn is_redirect(u: &Url) -> bool {
    u.scheme() == "http"
        && matches!(u.host_str(), Some("localhost" | "127.0.0.1"))
        && u.port() == Some(cyex_auth::browser::PORT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        s.parse().unwrap()
    }

    #[test]
    fn known_accounts_use_their_profile() {
        let here = |id: &str| id == "111";
        assert_eq!(profile_for(Some("111"), here), Profile::Account("111".into()));
        // Adding an account: signed out, whatever is here.
        assert_eq!(profile_for(None, here), Profile::Private);
        // An id that isn't here (removed meanwhile, or no profile folder): signed out.
        assert_eq!(profile_for(Some("222"), here), Profile::Private);
        assert_eq!(profile_for(Some(""), |_| false), Profile::Private);
    }

    #[test]
    fn twitch_and_the_redirect_only() {
        assert!(allowed(&u("https://id.twitch.tv/oauth2/authorize?x")));
        assert!(allowed(&u("https://auth.twitch.tv/authorize?x")), "V119-26 where id.twitch.tv sends a login on");
        assert!(allowed(&u("https://www.twitch.tv/activate?device-code=A")));
        assert!(allowed(&u("http://localhost:17563/auth#access_token=a")));
        assert!(allowed(&u("http://127.0.0.1:17563/token")));
        assert!(!allowed(&u("http://localhost:17564/auth")));
        assert!(!allowed(&u("http://evil.example:17563/auth")));
        assert!(!allowed(&u("http://www.twitch.tv/activate")));
        assert!(!allowed(&u("https://twitch.tv.evil.example/")));
    }

    #[test]
    fn v116_26_the_login_mock_loads_only_when_named() {
        let mock = Some("127.0.0.1:5331");
        assert!(window_allows(&u("http://127.0.0.1:5331/oauth2/authorize?response_type=token"), mock));
        assert!(window_allows(&u("http://127.0.0.1:5331/login?next=x"), mock));
        assert!(window_allows(&u("https://id.twitch.tv/oauth2/authorize?x"), mock));
        assert!(window_allows(&u("http://localhost:17563/auth#access_token=a"), None));
        // No mock named (every real build), or another port: refused.
        assert!(!window_allows(&u("http://127.0.0.1:5331/login"), None));
        assert!(!window_allows(&u("http://127.0.0.1:5332/login"), mock));
        assert!(!window_allows(&u("https://127.0.0.1:5331/login"), mock));
    }
}
