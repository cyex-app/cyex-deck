//! V109-B02 cyex cosmetics per account: a cyex session, what it owns and wears (`/me`), equip
//! changes and codes. The session token lives in the token store (`<twitch id>.cyex`), never in
//! settings or logs. Chat badges themselves are `crate::emotes::cyex`.
//! V117-25 The session is made from Twitch's ID token (signed proof of the Twitch user ID), never
//! from a Twitch token: Sign in with Twitch brings one along (`from_sign_in`); any other account
//! gets one from Twitch's check window the first time cyex cosmetics need it (`make`).
//! V119-26 The check can run in the browser instead (`check`).

mod api;
pub(crate) mod check;
mod model;
mod words;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use cyex_auth::secrets::{KeyringStore, MemoryStore, SecretStore};
use cyex_auth::{CyexSession, CyexSessions};
use cyex_emotes::badges::cyex::{self as badges, Held, Images};
use cyex_twitch::Http;
use serde_json::Value;
use tauri::{AppHandle, Manager};

pub use model::{CyexEquipped, CyexHistory, CyexMe, CyexView};

use api::ApiError;
use crate::windows::twitch_check::Check;

/// Mocks builds only: a local cyex API (`http://127.0.0.1:<port>`, test data folder only).
#[cfg(feature = "mocks")]
const URL_VAR: &str = "CYEX_API_URL";

pub struct Cyex {
    sessions: CyexSessions,
    /// The last `/me` per account, for the chat preview and equip changes.
    me: Mutex<HashMap<String, CyexMe>>,
    /// One session made at a time.
    making: tokio::sync::Mutex<()>,
    /// V119-26 Twitch's ID tokens the server couldn't take just now (busy, down, no answer): sent
    /// again while they last, so nobody confirms on Twitch twice. In memory only.
    unspent: Mutex<HashMap<String, String>>,
    /// V119-26 How often each account was removed: what a check or a request brings back for an
    /// account removed meanwhile (also when it is here again) isn't kept.
    removed: Mutex<HashMap<String, u32>>,
    /// V117-25 When each account's last Twitch check ended unfinished.
    unconfirmed: Mutex<HashMap<String, std::time::Instant>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// After `auth::init`.
pub fn init(app: &AppHandle) {
    // Test runs keep sessions in memory, like 7TV's.
    let store: Arc<dyn SecretStore> = if crate::paths::webview(app).is_some() {
        Arc::new(MemoryStore::default())
    } else {
        Arc::new(KeyringStore)
    };
    app.manage(Cyex {
        sessions: CyexSessions::new(store),
        me: Mutex::default(),
        making: tokio::sync::Mutex::new(()),
        unspent: Mutex::default(),
        removed: Mutex::default(),
        unconfirmed: Mutex::default(),
    });
}

/// `https://api.cyex.app`, or the mock in a mocks build. A mock set but refused goes nowhere.
pub fn base(app: &AppHandle) -> String {
    #[cfg(feature = "mocks")]
    match crate::mock_url::gated(app, &[URL_VAR], "cyex API") {
        Ok(Some(b)) => return b,
        Ok(None) => {}
        Err(_) => return "http://127.0.0.1:0".into(),
    }
    let _ = app;
    badges::BASE.to_owned()
}

/// V119-27 Where the public badge lists are: cyex.tv's API and, when that fails, api.cyex.app. The
/// cyex API mock plays both; a cyex.tv mock alone takes cyex.tv's part, so a run with a mock never
/// asks the real one.
pub fn badge_bases(app: &AppHandle) -> badges::Bases {
    let first = base(app);
    let mocked = first != badges::BASE;
    let deck = if mocked { first.clone() } else { crate::cyextv::mocked_host(app).unwrap_or_else(|| badges::deck::BASE.to_owned()) };
    badges::Bases { deck, first }
}

fn http(app: &AppHandle) -> Http {
    app.state::<crate::auth::Auth>().http.clone()
}

/// Where the account's ID token comes from for `base`. A mocked cyex API never gets a real one
/// and a real one never gets a mock's.
#[derive(Debug, PartialEq, Eq)]
enum Proof {
    /// Twitch's check window (or the Twitch login mock's, with the mocked API).
    Window,
    /// Mocks builds, mocked API without the Twitch login mock: a made-up one, no window.
    Local,
    /// The Twitch login mock with the real API: nothing.
    Nowhere,
}

fn proof_for(api_mocked: bool, login_mocked: bool) -> Proof {
    match (api_mocked, login_mocked) {
        (false, false) | (true, true) => Proof::Window,
        (true, false) => Proof::Local,
        (false, true) => Proof::Nowhere,
    }
}

/// Mocks builds only: an unsigned ID token for `account`, for the cyex API mock.
#[cfg(feature = "mocks")]
fn local_id_token(account: &str, nonce: &str) -> Option<String> {
    Some(cyex_auth::oidc::unsigned(account, nonce, cyex_twitch::clients::SIGN_IN))
}

#[cfg(not(feature = "mocks"))]
fn local_id_token(_: &str, _: &str) -> Option<String> {
    None
}

/// The account's ID token, from Twitch's check (only ever from the user's action in cyex
/// cosmetics).
async fn id_token(app: &AppHandle, account: &str, api_mocked: bool, browser: bool) -> Result<String, Fail> {
    let nonce = cyex_auth::oidc::new_nonce();
    let login_mocked = crate::windows::twitch::site(app).mock.is_some();
    match proof_for(api_mocked, login_mocked) {
        Proof::Local => local_id_token(account, &nonce).ok_or(Fail::Unconfirmed),
        Proof::Nowhere => Err(Fail::Unconfirmed),
        Proof::Window => check::id_token(app, account, &nonce, browser).await.map_err(|c| match c {
            Check::OtherUser => Fail::OtherUser,
            Check::NoPage => Fail::NoPage,
            Check::Elsewhere => Fail::Elsewhere,
            Check::TimedOut => Fail::NoAnswer,
            Check::BadAnswer => Fail::BadAnswer,
            Check::Cancelled | Check::ToBrowser => Fail::Unconfirmed,
        }),
    }
}

enum Op<'a> {
    Me,
    Equip(Option<&'a str>, bool),
    Redeem(&'a str),
    History,
    Restore(u64),
    Preview(&'a str),
}

enum Out {
    Me(Box<CyexMe>),
    Equipped(CyexEquipped),
    Reward(Value),
    History(CyexHistory),
    Done,
    Bytes(Vec<u8>),
}

enum Fail {
    /// V117-25 Twitch's check wasn't finished (closed, declined, couldn't run).
    Unconfirmed,
    /// V119-26 Twitch's page didn't come up.
    NoPage,
    /// V119-26 Twitch sent the window to a page that doesn't open in it.
    Elsewhere,
    /// V119-26 Nobody confirmed in time.
    NoAnswer,
    /// V119-26 Twitch's answer couldn't be used.
    BadAnswer,
    /// V119-26 The server had this ID token already.
    Used,
    /// V119-26 No session now: too many asked (429), seconds to wait.
    Busy(Option<u64>),
    /// V117-25 Twitch answered for another user.
    OtherUser,
    /// V117-25 The server didn't take the ID token.
    Refused,
    Api(ApiError),
}

async fn run(http: &Http, base: &str, token: &str, op: &Op<'_>) -> Result<Out, ApiError> {
    match op {
        Op::Me => api::me(http, base, token).await.map(|m| Out::Me(Box::new(m))),
        Op::Equip(main, custom) => api::equip(http, base, token, *main, *custom).await.map(Out::Equipped),
        Op::Redeem(code) => api::redeem(http, base, token, code).await.map(Out::Reward),
        Op::History => api::history(http, base, token).await.map(|h| Out::History(h.tidy())),
        Op::Restore(id) => api::restore(http, base, token, *id).await.map(|()| Out::Done),
        Op::Preview(url) => api::preview(http, url, token).await.map(Out::Bytes),
    }
}

/// V119-26 The account's life so far: another number once it was removed.
fn life(st: &Cyex, account: &str) -> u32 {
    lock(&st.removed).get(account).copied().unwrap_or(0)
}

/// Turns Twitch's ID token into a kept session. `born`: the account's `life` when this was asked
/// for; nothing is sent or kept once it was removed, and a session made meanwhile is ended.
async fn open_session(app: &AppHandle, account: &str, born: u32, http: &Http, base: &str, id_token: &str) -> Result<String, Fail> {
    let st = app.state::<Cyex>();
    if !known(app, account) || life(&st, account) != born {
        return Err(Fail::Unconfirmed);
    }
    let got = api::session(http, base, id_token).await;
    let made = got.as_ref().ok().map(|s| s.session_token.clone());
    if let Some(kept) = keep_answer(&st, account, born, id_token, got) {
        return kept;
    }
    if let Some(token) = made {
        api::end(http, base, &token).await;
    }
    Err(Fail::Unconfirmed)
}

/// Keeps what the server said about `id_token`; `None` when the account was removed meanwhile.
fn keep_answer(st: &Cyex, account: &str, born: u32, id_token: &str, got: Result<api::Session, ApiError>) -> Option<Result<String, Fail>> {
    // Held while the answer is kept: `forget_account` waits, or came first.
    let removed = lock(&st.removed);
    if removed.get(account).copied().unwrap_or(0) != born {
        return None;
    }
    Some(match got {
        Ok(s) => {
            lock(&st.unspent).remove(account);
            let Some(session) = CyexSession::new(&s.session_token, &s.expires_at) else {
                return Some(Err(Fail::Api(ApiError::Offline)));
            };
            if let Err(e) = st.sessions.put(account, &session) {
                eprintln!("cyex: couldn't keep a session: {e}");
            }
            Ok(session.token)
        }
        Err(e) => {
            let again = e == ApiError::Offline || e.busy().is_some();
            eprintln!("cyex: no session: {}", if again { "the server is busy or can't be reached" } else { e.code() });
            if again {
                lock(&st.unspent).insert(account.to_owned(), id_token.to_owned());
            } else {
                lock(&st.unspent).remove(account);
            }
            Err(match (e.busy(), e.code()) {
                (Some(retry), _) => Fail::Busy(retry),
                (None, "used_token") => Fail::Used,
                (None, "bad_token" | "wrong_client") => Fail::Refused,
                _ => Fail::Api(e),
            })
        }
    })
}

/// V119-26 The account's ID token the server couldn't take before, while it lasts.
fn unspent(st: &Cyex, account: &str) -> Option<String> {
    let mut all = lock(&st.unspent);
    let token = all.get(account).cloned()?;
    if cyex_auth::oidc::still_valid(&token, crate::auth::unix_now()) {
        return Some(token);
    }
    all.remove(account);
    None
}

/// A new session from Twitch's check. One at a time: one waiting behind another finds its
/// session, or ends with it when that one was cancelled (no second window). `browser`: V119-26
/// the check runs in the user's browser.
async fn make(app: &AppHandle, account: &str, http: &Http, base: &str, browser: bool) -> Result<String, Fail> {
    let st = app.state::<Cyex>();
    let asked = std::time::Instant::now();
    let _one = st.making.lock().await;
    if let Some(s) = st.sessions.get(account) {
        return Ok(s.token);
    }
    if lock(&st.unconfirmed).get(account).is_some_and(|at| *at >= asked) {
        return Err(Fail::Unconfirmed);
    }
    let born = life(&st, account);
    let kept = unspent(&st, account);
    let first = match kept {
        Some(t) => Some(open_session(app, account, born, http, base, &t).await),
        None => None,
    };
    let got = match first {
        // Spent after all (its answer got lost): Twitch is asked anew.
        None | Some(Err(Fail::Used)) => match id_token(app, account, base != badges::BASE, browser).await {
            Ok(t) => open_session(app, account, born, http, base, &t).await,
            Err(f) => Err(f),
        },
        Some(r) => r,
    };
    if matches!(got, Err(Fail::Unconfirmed | Fail::NoPage | Fail::Elsewhere | Fail::NoAnswer)) {
        lock(&st.unconfirmed).insert(account.to_owned(), std::time::Instant::now());
    }
    got
}

/// V117-25 Sign in with Twitch brought Twitch's ID token (checked: this request, this account):
/// with cyex badges on, the account's cyex session is made in the background. Quiet on failure;
/// cyex cosmetics' own check covers it later.
pub fn from_sign_in(app: &AppHandle, account: &str, id_token: String) {
    if app.try_state::<Cyex>().is_none() || !crate::emotes::cyex::wanted(app) {
        return;
    }
    let (app, account) = (app.clone(), account.to_owned());
    let born = life(&app.state::<Cyex>(), &account);
    tauri::async_runtime::spawn(async move {
        let st = app.state::<Cyex>();
        let _one = st.making.lock().await;
        if st.sessions.get(&account).is_some() {
            return;
        }
        let (http, base) = (http(&app), base(&app));
        if open_session(&app, &account, born, &http, &base, &id_token).await.is_err() {
            eprintln!("cyex: no session from the sign-in; cyex cosmetics ask Twitch later");
        }
    });
}

/// Runs `op` with the account's session; a session the server forgot is made again once, then
/// it gives up quietly.
async fn with_session(app: &AppHandle, account: &str, op: Op<'_>) -> Result<Out, Fail> {
    with_session_by(app, account, op, false).await
}

/// `with_session`; a check it needs runs in the browser with `browser` (V119-26).
async fn with_session_by(app: &AppHandle, account: &str, op: Op<'_>, browser: bool) -> Result<Out, Fail> {
    let (http, base) = (http(app), base(app));
    let kept = app.state::<Cyex>().sessions.get(account).map(|s| s.token);
    let fresh = kept.is_none();
    let token = match kept {
        Some(t) => t,
        None => make(app, account, &http, &base, browser).await?,
    };
    match run(&http, &base, &token, &op).await {
        Err(e) if e.signed_out() && !fresh => {
            let _ = app.state::<Cyex>().sessions.forget(account);
            let token = make(app, account, &http, &base, browser).await?;
            run(&http, &base, &token, &op).await.map_err(Fail::Api)
        }
        r => r.map_err(Fail::Api),
    }
}

fn known(app: &AppHandle, account: &str) -> bool {
    crate::auth::accounts(app).get(account).is_some()
}

/// What the account's chat lines show now, from `equipped.shown`. V109-B10 Any one-time badge
/// the account owns, with its number.
pub(crate) fn own_list(me: &CyexMe) -> Vec<Held> {
    let mut out = Vec::new();
    for id in me.equipped.shown.iter().take(2) {
        let held = match id.as_str() {
            badges::CUSTOM => me.plus.live.as_ref().map(|p| Held {
                id: badges::CUSTOM.into(),
                number: None,
                images: Some(Images {
                    x1: p.x1.clone(),
                    x2: p.x2.clone(),
                    x4: p.x4.clone(),
                    large: p.large.clone(),
                }),
            }),
            kind if badges::kind_ok(kind) && me.owns(kind) => Some(Held {
                id: kind.to_owned(),
                number: me.number_of(kind),
                images: None,
            }),
            _ => None,
        };
        out.extend(held);
    }
    out
}

fn keep_me(app: &AppHandle, account: &str, me: &CyexMe) {
    // V119-26 Removed while the answer was on its way.
    if !known(app, account) {
        return;
    }
    lock(&app.state::<Cyex>().me).insert(account.to_owned(), me.clone());
    // The account's own chat shows the change at once, not after the next snapshot.
    crate::emotes::cyex::set_own(app, account, Some(own_list(me)));
}

/// `browser`: V119-26 a check it needs runs in the browser, not in Twitch's window.
pub async fn view(app: &AppHandle, account: &str, browser: bool) -> CyexView {
    if !known(app, account) {
        return CyexView::Unconfirmed;
    }
    match with_session_by(app, account, Op::Me, browser).await {
        Ok(Out::Me(me)) => {
            keep_me(app, account, &me);
            let held: Vec<String> = me.badges.iter().map(|b| b.id.clone()).collect();
            let kinds = crate::emotes::cyex::catalog(app, &held)
                .await
                .into_iter()
                .map(|k| model::CyexKind {
                    id: k.id,
                    title: k.title,
                    images: model::CyexPics {
                        x1: k.images.x1,
                        x2: k.images.x2,
                        x4: k.images.x4,
                        large: k.images.large,
                    },
                    stills: k.still.map(|s| model::CyexPics { x1: s.x1, x2: s.x2, x4: s.x4, large: None }),
                })
                .collect();
            CyexView::Ready { me, kinds }
        }
        Ok(_) | Err(Fail::Api(ApiError::Offline)) => CyexView::Offline,
        Err(f) => failed_view(&f),
    }
}

/// What the pop-up shows when the session failed: Twitch's check unfinished, another Twitch
/// user, an answer the server refused (V117-25), or offline.
fn failed_view(f: &Fail) -> CyexView {
    match f {
        Fail::Unconfirmed => CyexView::Unconfirmed,
        Fail::NoPage => CyexView::NoPage,
        Fail::Elsewhere => CyexView::Elsewhere,
        Fail::NoAnswer => CyexView::NoAnswer,
        Fail::BadAnswer => CyexView::BadAnswer,
        Fail::Busy(retry) => CyexView::Busy { minutes: words::minutes(*retry) },
        Fail::OtherUser => CyexView::OtherUser,
        Fail::Refused | Fail::Used => CyexView::Refused,
        Fail::Api(e) if e.busy().is_some() => CyexView::Busy { minutes: words::minutes(e.busy().flatten()) },
        Fail::Api(e) if e.signed_out() || matches!(e.code(), "bad_token" | "used_token" | "wrong_client") => CyexView::Refused,
        Fail::Api(_) => CyexView::Offline,
    }
}

fn fail_text(f: Fail) -> String {
    match f {
        Fail::Unconfirmed => words::UNCONFIRMED.to_owned(),
        Fail::NoPage => words::NO_PAGE.to_owned(),
        Fail::Elsewhere => words::ELSEWHERE.to_owned(),
        Fail::NoAnswer => words::NO_ANSWER.to_owned(),
        Fail::BadAnswer => words::BAD_ANSWER.to_owned(),
        Fail::Busy(retry) => words::busy(retry),
        Fail::OtherUser => words::OTHER_USER.to_owned(),
        Fail::Refused | Fail::Used => words::REFUSED.to_owned(),
        Fail::Api(e) => words::error(&e),
    }
}

pub async fn equip(app: &AppHandle, account: &str, main: Option<String>, custom: bool) -> Result<CyexEquipped, String> {
    if !known(app, account) {
        return Err("Unknown account.".into());
    }
    // V109-B10 Any one-time badge; the server checks it's owned.
    if main.as_deref().is_some_and(|m| m == badges::CUSTOM || !badges::kind_ok(m)) {
        return Err("Pick one of your badges or None.".into());
    }
    match with_session(app, account, Op::Equip(main.as_deref(), custom)).await {
        Ok(Out::Equipped(eq)) => {
            let me = {
                let st = app.state::<Cyex>();
                let mut map = lock(&st.me);
                map.get_mut(account).map(|m| {
                    m.equipped = eq.clone();
                    m.clone()
                })
            };
            if let Some(me) = me {
                keep_me(app, account, &me);
            }
            Ok(eq)
        }
        Ok(_) => Err(words::OFFLINE.into()),
        Err(f) => Err(fail_text(f)),
    }
}

pub async fn redeem(app: &AppHandle, account: &str, code: &str) -> Result<String, String> {
    let code = code.trim();
    if code.is_empty() || code.len() > 64 || code.chars().any(char::is_control) {
        return Err("That code doesn’t work.".into());
    }
    if !known(app, account) {
        return Err("Unknown account.".into());
    }
    match with_session(app, account, Op::Redeem(code)).await {
        Ok(Out::Reward(r)) => Ok(words::reward(&r)),
        Ok(_) => Err(words::OFFLINE.into()),
        Err(f) => Err(fail_text(f)),
    }
}

/// V109-B06 The account's cyex Plus uploads, for the panel. Rejects with the message to show.
pub async fn history(app: &AppHandle, account: &str) -> Result<CyexHistory, String> {
    if !known(app, account) {
        return Err("Unknown account.".into());
    }
    match with_session(app, account, Op::History).await {
        Ok(Out::History(h)) => Ok(h),
        Ok(_) => Err(words::OFFLINE.into()),
        Err(f) => Err(fail_text(f)),
    }
}

/// V109-B06 "Use again": an earlier approved upload goes live. Rejects with the message to show.
pub async fn restore(app: &AppHandle, account: &str, id: u64) -> Result<(), String> {
    if !known(app, account) {
        return Err("Unknown account.".into());
    }
    match with_session(app, account, Op::Restore(id)).await {
        Ok(Out::Done) => Ok(()),
        Ok(_) => Err(words::OFFLINE.into()),
        Err(f) => Err(fail_text(f)),
    }
}

/// V109-B07 The picture of one of the account's own uploads that isn't public yet (pending,
/// rejected): only an owner preview URL on the cyex API. Rejects with the message to show.
pub async fn preview(app: &AppHandle, account: &str, url: &str) -> Result<Vec<u8>, String> {
    if !known(app, account) {
        return Err("Unknown account.".into());
    }
    if !api::preview_ok(&base(app), url) {
        return Err("That picture isn’t yours to load.".into());
    }
    match with_session(app, account, Op::Preview(url)).await {
        Ok(Out::Bytes(b)) => Ok(b),
        Ok(_) => Err(words::OFFLINE.into()),
        Err(f) => Err(fail_text(f)),
    }
}

/// The account was removed: its session ends on the server (best effort) and here.
pub fn forget_account(app: &AppHandle, account: &str) {
    let Some(st) = app.try_state::<Cyex>() else {
        return;
    };
    check::end(app, account);
    let token = {
        let mut removed = lock(&st.removed);
        *removed.entry(account.to_owned()).or_default() += 1;
        let token = st.sessions.get(account).map(|s| s.token);
        let _ = st.sessions.forget(account);
        lock(&st.me).remove(account);
        lock(&st.unspent).remove(account);
        token
    };
    crate::emotes::cyex::set_own(app, account, None);
    if let Some(token) = token {
        let (http, base) = (http(app), base(app));
        tauri::async_runtime::spawn(async move { api::end(&http, &base, &token).await });
    }
}

#[cfg(test)]
mod tests {
    use super::model::{CyexOwned, CyexPics};
    use super::*;

    fn me(shown: &[&str]) -> CyexMe {
        let mut m = CyexMe {
            badges: vec![
                CyexOwned {
                    id: "founder".into(),
                    number: Some(37),
                },
                CyexOwned {
                    id: "supporter".into(),
                    number: None,
                },
            ],
            ..CyexMe::default()
        };
        m.plus.live = Some(CyexPics {
            x1: "https://a/1.png".into(),
            x2: "https://a/2.png".into(),
            x4: "https://a/4.png".into(),
            ..CyexPics::default()
        });
        m.equipped.shown = shown.iter().map(|s| (*s).to_owned()).collect();
        m
    }

    #[test]
    fn v119_26_an_answer_for_a_removed_account_isnt_kept() {
        let st = Cyex {
            sessions: CyexSessions::new(Arc::new(MemoryStore::default())),
            me: Mutex::default(),
            making: tokio::sync::Mutex::new(()),
            unspent: Mutex::default(),
            removed: Mutex::default(),
            unconfirmed: Mutex::default(),
        };
        let made = || Ok(api::Session { session_token: "tok".into(), expires_at: String::new() });
        let born = life(&st, "1");
        lock(&st.removed).insert("1".into(), 1);
        assert!(keep_answer(&st, "1", born, "a.b.c", made()).is_none(), "also when it is here again");
        assert!(keep_answer(&st, "1", born, "a.b.c", Err(ApiError::Offline)).is_none());
        assert!(st.sessions.get("1").is_none() && lock(&st.unspent).is_empty());
        assert!(matches!(keep_answer(&st, "1", life(&st, "1"), "a.b.c", made()), Some(Ok(t)) if t == "tok"));
        assert!(matches!(keep_answer(&st, "2", 0, "a.b.c", Err(ApiError::Offline)), Some(Err(Fail::Api(_)))));
        assert_eq!(lock(&st.unspent).get("2").map(String::as_str), Some("a.b.c"), "sent again later");
    }

    #[test]
    fn check_states_tell_unfinished_other_user_and_refused_apart() {
        assert_eq!(failed_view(&Fail::Unconfirmed), CyexView::Unconfirmed);
        assert_eq!(failed_view(&Fail::OtherUser), CyexView::OtherUser);
        assert_eq!(failed_view(&Fail::NoPage), CyexView::NoPage, "V119-26");
        assert_eq!(failed_view(&Fail::Elsewhere), CyexView::Elsewhere, "V119-26");
        assert_eq!(fail_text(Fail::NoPage), "Twitch’s page didn’t open.");
        assert_eq!(failed_view(&Fail::Refused), CyexView::Refused);
        assert_eq!(failed_view(&Fail::Api(ApiError::Offline)), CyexView::Offline);
        let used = ApiError::Said { status: 401, code: "used_token".into(), message: String::new(), retry: None };
        assert_eq!(failed_view(&Fail::Api(used)), CyexView::Refused);
        // V119-26 "Too many" is no "can't reach", for the session and for `/me`.
        let many = ApiError::Said { status: 429, code: "too_many".into(), message: String::new(), retry: Some(600) };
        assert_eq!(failed_view(&Fail::Api(many)), CyexView::Busy { minutes: Some(10) });
        assert_eq!(failed_view(&Fail::Busy(None)), CyexView::Busy { minutes: None });
        assert_eq!(fail_text(Fail::Busy(Some(600))), "Too many sign-ins right now. Try again in 10 minutes.");
        assert_eq!(fail_text(Fail::OtherUser), "That’s a different Twitch account.");
    }

    #[test]
    fn v117_25_a_mock_never_meets_real_twitch_or_the_real_api() {
        assert_eq!(proof_for(false, false), Proof::Window, "real Twitch for the real API");
        assert_eq!(proof_for(true, true), Proof::Window, "the login mock for the API mock");
        assert_eq!(proof_for(true, false), Proof::Local, "API mock alone: no window at all");
        assert_eq!(proof_for(false, true), Proof::Nowhere, "a mock's answer never goes to api.cyex.app");
    }

    #[cfg(feature = "mocks")]
    #[test]
    fn v117_25_the_local_stand_in_reads_like_twitchs() {
        let t = local_id_token("1294600497", "n0nce-n0nce-n0nce").unwrap();
        assert_eq!(cyex_auth::oidc::check(&t, "n0nce-n0nce-n0nce", "1294600497"), Ok(()));
    }

    #[test]
    fn own_chat_shows_what_is_equipped() {
        let l = own_list(&me(&["founder", "custom"]));
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].id.as_str(), l[0].number), ("founder", Some(37)));
        assert_eq!(l[1].images.as_ref().unwrap().x2, "https://a/2.png");
        assert!(own_list(&me(&[])).is_empty(), "both off: nothing shows");
        assert_eq!(own_list(&me(&["supporter", "custom", "founder"])).len(), 2, "two at most");
        let mut streak = me(&["streak-1y", "custom"]);
        streak.badges.push(CyexOwned {
            id: "streak-1y".into(),
            number: Some(4),
        });
        let l = own_list(&streak);
        assert_eq!((l[0].id.as_str(), l[0].number), ("streak-1y", Some(4)), "V109-B10 any owned kind, numbered");
        assert!(own_list(&me(&["gold"])).is_empty(), "not owned: nothing");
        let mut bare = me(&["founder", "custom"]);
        bare.badges.clear();
        bare.plus.live = None;
        assert!(own_list(&bare).is_empty(), "nothing owned: nothing shows");
    }
}
