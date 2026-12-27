//! V117-25 cyex cosmetics' Twitch check: Twitch's ID token for an account that has no cyex
//! session (a code sign-in, Twitch pages, an older account, an expired session). It asks Twitch
//! for `openid` only (`browser::id_token_url`) and catches the redirect here, before it loads:
//! no listener, no token, nothing kept but the login.
//! Like 7TV's window (`seventv`): hidden in the account's Twitch pages profile when that holds a
//! login (`silent`: shown once only for a login page, a consent page that stays, or 10 s without
//! an answer), else a private window the user sees, whose login the profile keeps once Twitch
//! confirms the account. Only ever opened by the user in cyex cosmetics.
//! V119-26 It loads what the sign-in window loads, by the same functions (`sign_in`): its own list of
//! four hosts refused auth.twitch.tv, where Twitch goes after the login, and on Linux the pages' frames.
//! A shown window whose page doesn't come up is loaded again once, then the check ends (`watch`);
//! cyex cosmetics can send the check to the browser meanwhile (`cyex::check`).

mod watch;

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use cyex_auth::browser::{self, Fragment};
use cyex_auth::oidc::{self, Mismatch};
use cyex_core::color::Theme;
use cyex_twitch::clients;
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewWindow};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WindowEvent};
use tokio::sync::mpsc::{self, error::TryRecvError};

use super::seventv::silent::{Seen, Silent, is_authorize};
use super::sign_in::window_allows;
use super::session::{Keep, Runs, Step, clears_on_other_user, keep, runs};
use super::twitch;
use watch::{AfterLogin, Next, Watch};
use crate::cyex::check::{Run, Stage};
use crate::theme;

const PREFIX: &str = "cyexcheck-";
const SIZE: (f64, f64) = (480.0, 720.0);
/// A shown window waits this long for the user.
const GIVE_UP: Duration = Duration::from_secs(5 * 60);

/// Why there's no ID token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// The window was closed, or Twitch's page was declined.
    Cancelled,
    /// Twitch answered for another Twitch user.
    OtherUser,
    /// V119-26 Not an answer to this request: no ID token, another `state` or nonce, an error.
    BadAnswer,
    /// V119-26 Nobody confirmed in `GIVE_UP`.
    TimedOut,
    /// V119-26 Twitch's page didn't come up (twice in the window), or no browser would open.
    NoPage,
    /// V119-26 Twitch sent the window to a page that doesn't open in it.
    #[cfg_attr(windows, allow(dead_code, reason = "Windows stops there and stays on Twitch's page"))]
    Elsewhere,
    /// V119-26 The user wants the browser instead.
    ToBrowser,
}

enum Event {
    Went(Url),
    Loaded(Url),
    /// V119-26 A page the window doesn't show (`sign_in::may_leave` noted its host).
    Refused,
    /// V119-26 Linux: the window itself goes to a page it doesn't show.
    #[cfg(not(windows))]
    Left,
    /// The redirect's fragment, caught before it loads.
    Answer(String),
    Closed,
}

fn label_of(account: &str) -> String {
    let safe: String = account.chars().filter(char::is_ascii_alphanumeric).collect();
    format!("{PREFIX}{safe}")
}

/// `Some(fragment)` for the sign-in's redirect (`browser::REDIRECT`), `""` when it has none
/// (that is no answer: `judge` says so).
/// V119-26 Twitch puts a refusal in the query instead (`?error=access_denied&…`).
fn answer_of(u: &Url) -> Option<String> {
    let ours = u.scheme() == "http"
        && matches!(u.host_str(), Some("localhost" | "127.0.0.1"))
        && u.port() == Some(browser::PORT)
        && u.path() == "/auth";
    let error = || u.query().filter(|q| q.contains("error=")).unwrap_or_default();
    ours.then(|| u.fragment().filter(|f| !f.is_empty()).unwrap_or_else(error).to_owned())
}

/// Twitch's authorize page for the check, or the login mock's (`host:port`).
pub(crate) fn authorize_url(state: &str, nonce: &str, mock: Option<&str>) -> String {
    let url = browser::id_token_url(clients::SIGN_IN, state, nonce);
    match mock {
        Some(host) => url.replacen("https://id.twitch.tv", &format!("http://{host}"), 1),
        None => url,
    }
}

/// What the redirect says: `account`'s ID token for this request (`state`, `nonce`), or why not.
fn judge(fragment: &str, state: &str, nonce: &str, account: &str) -> Result<String, Check> {
    judge_parsed(browser::parse_fragment(fragment), state, nonce, account)
}

/// `judge` for a fragment already read (V119-26: the browser's listener reads it).
pub(crate) fn judge_parsed(fragment: Option<Fragment>, state: &str, nonce: &str, account: &str) -> Result<String, Check> {
    let id_token = match fragment {
        Some(Fragment::IdToken { id_token, state: s } | Fragment::Token { id_token: Some(id_token), state: s, .. }) if s == state => id_token,
        Some(Fragment::Error { state: s, error }) if s == state => {
            return Err(if error == "access_denied" { Check::Cancelled } else { Check::BadAnswer });
        }
        _ => return Err(Check::BadAnswer),
    };
    match oidc::check(&id_token, nonce, account) {
        Ok(()) => Ok(id_token),
        Err(Mismatch::OtherUser) => Err(Check::OtherUser),
        Err(Mismatch::Malformed | Mismatch::Nonce) => Err(Check::BadAnswer),
    }
}

/// Accounts whose check runs in their Twitch pages profile right now: signing out of the Twitch
/// pages clears it too.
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

/// The check's open window in `account`'s Twitch pages profile, if any.
pub fn in_profile(app: &AppHandle, account: &str) -> Option<WebviewWindow> {
    let here = IN_PROFILE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .is_some_and(|s| s.contains(account));
    here.then(|| app.get_webview_window(&label_of(account))).flatten()
}

/// V119-26 Closes the check's window like its X (the account was removed).
pub fn close(app: &AppHandle, account: &str) {
    if let Some(w) = app.get_webview_window(&label_of(account)) {
        let _ = w.close();
    }
}

/// V119-26 The check's open window comes to the front.
pub fn bring_forward(app: &AppHandle, account: &str) {
    if let Some(w) = app.get_webview_window(&label_of(account)) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// `account`'s ID token for `nonce`, from Twitch. One window per account; a second call while
/// it's open brings it forward and ends as cancelled. V119-26 `run`: told when the window shows,
/// asked whether the user wants the browser instead.
pub(crate) async fn id_token(app: &AppHandle, account: &str, nonce: &str, run: &Run) -> Result<String, Check> {
    let label = label_of(account);
    if super::private::is_closing(&label) {
        super::private::wait_gone(app, &label).await;
    }
    if app.get_webview_window(&label).is_some() {
        bring_forward(app, account);
        return Err(Check::Cancelled);
    }
    let known = crate::auth::accounts(app).get(account).is_some() && twitch::profile_dir(app, account).is_some();
    let held = known && twitch::holds_login(app, account).await;
    let place = runs(Step::Cyex, crate::auth::open::Place::App, known, held);
    let profile = if place == Runs::Profile { twitch::profile_dir(app, account) } else { None };
    let mock = twitch::site(app).mock;
    let state = browser::new_state();
    let url = Url::parse(&authorize_url(&state, nonce, mock.as_deref())).map_err(|_| Check::NoPage)?;
    eprintln!("cyex: Twitch check: {}", if profile.is_some() { "Twitch pages profile" } else { "private" });

    let (tx, mut rx) = mpsc::unbounded_channel::<Event>();
    let (nav_tx, load_tx, pop_tx) = (tx.clone(), tx.clone(), tx.clone());
    let nav_mock = mock.clone();
    #[cfg(not(windows))]
    let load_mock = mock.clone();
    let (nav_app, pop_app, pop_mocked) = (app.clone(), app.clone(), mock.is_some());
    let look = theme::look(app);
    let page = url.clone();
    let builder = match &profile {
        // Same flags as the Twitch window (none), so both can share its folder at once.
        Some(dir) => tauri::WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url)).data_directory(dir.clone()),
        None => super::private::builder(app, &label, WebviewUrl::External(url)),
    };
    let window = builder
        .title("Confirm on Twitch")
        .inner_size(SIZE.0, SIZE.1)
        .min_inner_size(360.0, 300.0)
        .initialization_script(twitch::skin(&look))
        .center()
        .theme(Some(match look.theme {
            Theme::Dark => tauri::Theme::Dark,
            Theme::Light => tauri::Theme::Light,
        }))
        .background_color(theme::background(app))
        .visible(profile.is_none())
        .on_navigation(move |u| {
            // V119-26 Never loaded: nothing of ours listens on that port here, whoever does would get
            // the answer. One without a fragment is no answer (both engines hand it over).
            if let Some(fragment) = answer_of(u) {
                let _ = nav_tx.send(Event::Answer(fragment));
                return false;
            }
            if u.scheme() == "http" && !twitch::on_mock(u, nav_mock.as_deref()) {
                return false;
            }
            if !window_allows(u, nav_mock.as_deref()) {
                let pass = super::sign_in::may_leave(&nav_app, u, nav_mock.as_deref());
                // On Linux it may be a frame; the top page is checked as it starts to load.
                if !pass && cfg!(windows) {
                    let _ = nav_tx.send(Event::Refused);
                }
                return pass;
            }
            let _ = nav_tx.send(Event::Went(u.clone()));
            true
        })
        .on_page_load(move |_, p| {
            // V119-26 L52 Linux: the window itself is leaving Twitch. The check ends here; going back,
            // as the other windows do, ends on a blank page when none had come up yet.
            #[cfg(not(windows))]
            if !window_allows(p.url(), load_mock.as_deref()) {
                let _ = load_tx.send(Event::Left);
                return;
            }
            if p.event() == PageLoadEvent::Finished {
                let _ = load_tx.send(Event::Loaded(p.url().clone()));
            }
        })
        .on_new_window(move |u, _| {
            // V119-26 An answer sent to a new window counts too. Nothing else opens in the app from
            // here (the checkout's pop-ups may go to any bank): links go to the browser.
            if let Some(answer) = answer_of(&u).filter(|a| !a.is_empty()) {
                let _ = pop_tx.send(Event::Answer(answer));
            } else if u.scheme() == "https" && !pop_mocked {
                let _ = crate::sys::browsers::open_url(&pop_app, u.as_str());
            }
            NewWindowResponse::Deny
        })
        .build()
        .map_err(|e| {
            eprintln!("cyex: Twitch check window: {e}");
            Check::NoPage
        })?;
    let closing = tx.clone();
    crate::sys::on_page_close(&window, move || {
        let _ = closing.send(Event::Closed);
    });
    window.on_window_event(move |e| match e {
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
    let hidden = profile.is_some().then(|| Silent::new(mock.clone()));
    super::login::follow(app, label.clone(), SIZE, GIVE_UP);
    if hidden.is_none() {
        run.tell(Stage::Window);
    }
    let ask = Asked { page, state: &state, nonce, account, mock: mock.as_deref() };
    let result = wait(&window, &mut rx, hidden, &ask, run).await;
    let _ = window.hide();
    // A login typed in the private window stays with the account once Twitch confirmed it. V119-26
    // Also when the check ended without an answer, if the login is the account's: the next try
    // doesn't ask for it again.
    let theirs = match &result {
        Ok(_) => true,
        Err(Check::OtherUser) => false,
        Err(_) => profile.is_none() && twitch::signed_in(&window).await && twitch::is_login_of(&window, account).await == Some(true),
    };
    if theirs
        && keep(place, Step::Cyex) == Keep::Adopt
        && let Some(all) = twitch::login_cookies(&window).await
        && !twitch::adopt(app, account, &all).await
    {
        eprintln!("cyex: Twitch check: login not kept");
    }
    // V119-26 Private windows share one session while any of them lives: another user's login must
    // not answer the next try by itself.
    if result == Err(Check::OtherUser) && profile.is_none() {
        twitch::clear_login(&window).await;
    }
    if profile.is_some() {
        let _ = twitch::keeper(app, account);
    }
    super::private::close(window).await;
    if profile.is_some() {
        mark_in_profile(account, false);
    }
    // Another user's login in the profile goes, so the next try starts signed out.
    if result == Err(Check::OtherUser) && clears_on_other_user(place) {
        let _ = twitch::sign_out(app, account);
    }
    result
}

/// The check's one request.
struct Asked<'a> {
    page: Url,
    state: &'a str,
    nonce: &'a str,
    account: &'a str,
    /// The login mock's `host:port` (mocks builds).
    mock: Option<&'a str>,
}

/// V119-26 Whether the window shows a page (`watch::is_there`).
async fn is_there(window: &WebviewWindow, finished: bool) -> bool {
    watch::is_there(crate::sys::run_script(window, watch::EMPTY_JS).await.as_deref(), finished)
}

/// Waits for Twitch's redirect. Closing the window is a cancel. `hidden`: shown when it must be.
async fn wait(
    window: &WebviewWindow,
    rx: &mut mpsc::UnboundedReceiver<Event>,
    mut hidden: Option<Silent>,
    ask: &Asked<'_>,
    run: &Run,
) -> Result<String, Check> {
    let start = Instant::now();
    let judged = |fragment: &str| judge(fragment, ask.state, ask.nonce, ask.account);
    let show = |s: &mut Silent, seen: Option<Seen<'_>>| {
        let t = start.elapsed();
        let now = match seen {
            Some(e) => s.seen(e, t),
            None => s.tick(t),
        };
        if now {
            eprintln!("cyex: the Twitch check needs the user; showing it");
            let _ = window.show();
            let _ = window.set_focus();
            run.tell(Stage::Window);
        }
        now
    };
    let mut shown = hidden.is_none();
    let mut loaded = false;
    let mut watch = Watch::default();
    let mut after = AfterLogin::default();
    let mut refused = false;
    let mut looked = start;
    loop {
        loop {
            match rx.try_recv() {
                Ok(Event::Answer(fragment)) => return judged(&fragment),
                Ok(Event::Went(u)) => {
                    if let Some(s) = hidden.as_mut() {
                        shown |= show(s, Some(Seen::Went(&u)));
                    }
                }
                // V119-26 The pop-up offers the browser.
                Ok(Event::Refused) => refused = true,
                #[cfg(not(windows))]
                Ok(Event::Left) => return Err(Check::Elsewhere),
                Ok(Event::Loaded(u)) => {
                    if u.scheme() != "about" {
                        loaded = true;
                        // Something to see already: never loaded again under the user's hands.
                        if shown && watch.waits() && is_there(window, true).await {
                            watch.step(true, start.elapsed());
                        }
                    }
                    if let Some(s) = hidden.as_mut() {
                        shown |= show(s, Some(Seen::Loaded(&u)));
                    }
                }
                Ok(Event::Closed) | Err(TryRecvError::Disconnected) => return Err(Check::Cancelled),
                Err(TryRecvError::Empty) => break,
            }
        }
        if run.wants_browser() {
            return Err(Check::ToBrowser);
        }
        if let Some(s) = hidden.as_mut() {
            shown |= show(s, None);
        }
        if shown && watch.due(start.elapsed()) {
            let there = is_there(window, loaded).await;
            match watch.step(there, start.elapsed()) {
                Next::Stay => {}
                Next::Again => {
                    eprintln!("cyex: Twitch's page didn't come up in the check window (finished: {loaded}); loading it again");
                    loaded = false;
                    let _ = window.navigate(ask.page.clone());
                }
                Next::End => {
                    eprintln!("cyex: Twitch's page didn't come up in the check window (finished: {loaded}); giving up");
                    return Err(Check::NoPage);
                }
            }
        }
        if shown && (refused || looked.elapsed() >= Duration::from_secs(1)) {
            looked = Instant::now();
            let held = twitch::signed_in(window).await;
            let asks = !refused && window.url().is_ok_and(|u| is_authorize(&u, ask.mock));
            match after.step(held, asks, refused, start.elapsed()) {
                Next::Again => {
                    eprintln!("cyex: signed in, but Twitch's page doesn't go on; asking Twitch again");
                    let _ = window.navigate(ask.page.clone());
                }
                Next::End => {
                    if twitch::is_login_of(window, ask.account).await == Some(false) {
                        return Err(Check::OtherUser);
                    }
                    eprintln!("cyex: signed in, but Twitch's page doesn't go on; the pop-up says so");
                    run.tell(if refused { Stage::Blocked } else { Stage::Stuck });
                }
                Next::Stay if refused && !held => run.tell(Stage::Blocked),
                Next::Stay => {}
            }
            refused = false;
        }
        if start.elapsed() >= GIVE_UP {
            return Err(Check::TimedOut);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    /// `{"sub":"111","nonce":"n0nce"}`, unsigned.
    const T: &str = "eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiIxMTEiLCJub25jZSI6Im4wbmNlIn0.c2ln";

    #[test]
    fn the_redirect_is_caught_with_its_answer() {
        assert_eq!(answer_of(&u("http://localhost:17563/auth#id_token=a.b.c&state=s")).as_deref(), Some("id_token=a.b.c&state=s"));
        assert_eq!(answer_of(&u("http://127.0.0.1:17563/auth")).as_deref(), Some(""));
        assert_eq!(
            answer_of(&u("http://localhost:17563/auth?error=access_denied&state=s")).as_deref(),
            Some("error=access_denied&state=s"),
            "V119-26 a refusal comes in the query"
        );
        assert_eq!(answer_of(&u("http://localhost:17563/token#x")), None);
        assert_eq!(answer_of(&u("http://localhost:17564/auth#x")), None);
        assert_eq!(answer_of(&u("https://localhost:17563/auth#x")), None);
        assert_eq!(answer_of(&u("http://evil.example:17563/auth#x")), None);
    }

    #[test]
    fn v119_26_every_twitch_page_loads_like_in_the_sign_in_window() {
        // auth.twitch.tv comes after the login; it was refused, and Twitch's button spun for good.
        for page in ["https://auth.twitch.tv/authorize?x", "https://m.twitch.tv/login", "https://passport.twitch.tv/x"] {
            assert!(window_allows(&u(page), None), "{page}");
        }
    }

    #[test]
    fn only_twitch_loads() {
        assert!(window_allows(&u("https://id.twitch.tv/oauth2/authorize?x"), None));
        assert!(window_allows(&u("https://www.twitch.tv/login"), None));
        assert!(window_allows(&u("about:blank"), None));
        assert!(!window_allows(&u("http://id.twitch.tv/oauth2/authorize"), None));
        assert!(!window_allows(&u("https://api.cyex.app/"), None));
        assert!(!window_allows(&u("https://id.twitch.tv.evil.example/"), None));
        assert!(!window_allows(&u("http://127.0.0.1:5310/login"), None));
        assert!(window_allows(&u("http://127.0.0.1:5310/login"), Some("127.0.0.1:5310")));
    }

    #[test]
    fn asks_for_openid_only() {
        let real = authorize_url("st", "no", None);
        assert!(real.starts_with("https://id.twitch.tv/oauth2/authorize?response_type=id_token&client_id="));
        assert!(real.contains("&scope=openid&state=st&nonce=no&force_verify=false"));
        let m = authorize_url("st", "no", Some("127.0.0.1:5310"));
        assert!(m.starts_with("http://127.0.0.1:5310/oauth2/authorize?response_type=id_token&"));
        assert!(!m.contains("twitch.tv/"));
    }

    #[test]
    fn the_answer_must_be_this_request_and_this_account() {
        let t = T.to_owned();
        assert_eq!(judge(&format!("id_token={t}&state=s"), "s", "n0nce", "111"), Ok(t.clone()));
        assert_eq!(judge(&format!("access_token=x&id_token={t}&state=s"), "s", "n0nce", "111"), Ok(t.clone()));
        assert_eq!(judge(&format!("id_token={t}&state=s"), "s", "n0nce", "222"), Err(Check::OtherUser));
        assert_eq!(judge(&format!("id_token={t}&state=s"), "s", "other", "111"), Err(Check::BadAnswer), "nonce");
        assert_eq!(judge(&format!("id_token={t}&state=old"), "s", "n0nce", "111"), Err(Check::BadAnswer), "state");
        assert_eq!(judge("error=access_denied&state=s", "s", "n0nce", "111"), Err(Check::Cancelled));
        assert_eq!(judge("access_token=x&state=s", "s", "n0nce", "111"), Err(Check::BadAnswer), "no ID token");
        assert_eq!(judge("", "s", "n0nce", "111"), Err(Check::BadAnswer), "the redirect without a fragment: an end, not a page");
        assert_eq!(judge("error=server_error&state=s", "s", "n0nce", "111"), Err(Check::BadAnswer), "V119-26 not the user's doing");
    }

    #[test]
    fn labels_are_per_account_and_safe() {
        assert_eq!(label_of("123"), "cyexcheck-123");
        assert_eq!(label_of("1/../2"), "cyexcheck-12");
    }
}
