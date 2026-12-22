//! Adding and removing accounts (1.3, 1.5, 1.23, V102-19, V108-01): Twitch's sign-in in the
//! browser or a sign-in window, a code, or a GQL token pasted for an account signed in with Twitch.

use cyex_auth::inspect::{Inspected, inspect};
use cyex_auth::{AuthError, Secret, TokenKind, browser, device, paste, roster};
use cyex_twitch::clients;
use cyex_settings::schema::TokenSource;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use super::open::{self, Page, Place};
use super::{Auth, accounts, notify, unix_now, update_accounts};

/// What the UI shows while the user approves a code on Twitch (1.5).
#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DeviceStart {
    pub user_code: String,
    /// twitch.tv/activate with the code filled in.
    pub uri: String,
    pub expires_in: u32,
}

/// What a finished sign-in tells the UI.
#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SignedIn {
    pub user_id: String,
    pub display_name: String,
}

/// Device Code sign-in ("Sign in with a code"). Calls `on_code` once the code is ready and
/// opens Twitch's page for it, code filled in, where `place` says (V108-02), then waits for
/// approval. With `user_id`, the sign-in is added to that account and must be the same user
/// (V102-19); a code approved by someone else is undone.
pub async fn sign_in_device(
    app: &AppHandle,
    kind: TokenKind,
    user_id: Option<&str>,
    place: Place,
    on_code: impl FnOnce(DeviceStart),
) -> Result<SignedIn, AuthError> {
    let place = open::effective(place);
    let auth = app.state::<Auth>();
    // V116-26 A mocks run with the Twitch login mock never opens twitch.tv/activate in the app.
    if place == Place::App && crate::windows::twitch::site(app).mock.is_some() {
        return Err(AuthError::Listener("Test run: the code sign-in doesn’t open here.".into()));
    }
    let client_id = device::client_for(kind);
    let cancel = auth.begin_sign_in();
    let mine = cancel.clone();
    let code = device::start(&auth.http, client_id, kind).await?;
    on_code(DeviceStart {
        user_code: code.user_code.clone(),
        uri: code.verification_uri.clone(),
        expires_in: u32::try_from(code.expires_in).unwrap_or(u32::MAX),
    });
    let page = Page::new(place, &code.verification_uri, user_id);
    auth.set_page(page.clone());
    if let Err(e) = open::open(app, &page) {
        eprintln!("sign-in: couldn't open Twitch's page: {e}");
    }
    let result = async {
        let secret = device::wait(&auth.http, client_id, kind, &code, cancel).await?;
        finish(app, kind, user_id, secret, TokenSource::Device).await
    }
    .await;
    after_app_window(app, place, user_id, &result).await;
    ended(app, &mine);
    result
}

/// V108-01 "Sign in with Twitch": Twitch's sign-in page (implicit grant, `clients::SIGN_IN`)
/// where `place` says; the token comes back through the one-shot listener on 127.0.0.1.
/// Calls `on_start` once the page is open. Same-user rule as `sign_in_device`.
/// V117-25 Twitch's ID token comes along; with cyex badges on, it makes the account's cyex
/// session in the background (`cyex::from_sign_in`), so cyex cosmetics need no extra step.
pub async fn sign_in_browser(
    app: &AppHandle,
    user_id: Option<&str>,
    place: Place,
    on_start: impl FnOnce(),
) -> Result<SignedIn, AuthError> {
    let place = open::effective(place);
    let auth = app.state::<Auth>();
    let cancel = auth.begin_sign_in();
    let mine = cancel.clone();
    let result = async {
        // Bound first: a taken port fails before any page opens.
        let listener = browser::Listener::bind()?;
        let state = browser::new_state();
        let nonce = cyex_auth::oidc::new_nonce();
        let mock = crate::windows::twitch::site(app).mock;
        let (url, mocked) = sign_in_page(&state, &nonce, place, user_id.is_some(), mock.as_deref());
        let page = Page::new(place, &url, user_id);
        auth.set_page(page.clone());
        if mocked {
            crate::windows::sign_in::open(app, &url, user_id).map_err(AuthError::Listener)?;
        } else {
            open::open(app, &page).map_err(AuthError::Listener)?;
        }
        on_start();
        let browser::Granted { access, id_token } = tauri::async_runtime::spawn_blocking(move || {
            listener.wait(&state, browser::TIMEOUT, || *cancel.borrow())
        })
        .await
        .map_err(|e| AuthError::Listener(e.to_string()))??;
        let signed = if mocked {
            // V116-26 The login mock's stand-in: the window, its login and the cookie are real,
            // the token isn't, so nothing is checked with Twitch or kept.
            drop(access);
            mock_signed_in(app, user_id)?
        } else {
            let secret = Secret {
                access,
                refresh: None,
                client_id: clients::SIGN_IN.to_owned(),
            };
            finish(app, TokenKind::Helix, user_id, secret, TokenSource::Browser).await?
        };
        if let Some(id_token) = id_token.filter(|t| cyex_auth::oidc::check(t, &nonce, &signed.user_id).is_ok()) {
            crate::cyex::from_sign_in(app, &signed.user_id, id_token);
        }
        Ok(signed)
    }
    .await;
    after_app_window(app, place, user_id, &result).await;
    ended(app, &mine);
    result
}

/// V116-26 Twitch's sign-in page for Sign in with Twitch, and whether it's the login mock's
/// stand-in: only an app-window sign-in for an account that's here, in a mocks build with
/// `CYEX_TWITCH_LOGIN_MOCK` (`mock` is `None` in every other build), so a test never opens
/// id.twitch.tv. `mock`: the mock's `127.0.0.1:<port>`.
fn sign_in_page(state: &str, nonce: &str, place: Place, for_account: bool, mock: Option<&str>) -> (String, bool) {
    match mock {
        Some(host) if place == Place::App && for_account => (
            format!(
                "http://{host}/oauth2/authorize?response_type=token+id_token&client_id={}&redirect_uri={}&state={}&nonce={}",
                browser::encode_component(clients::SIGN_IN),
                browser::encode_component(browser::REDIRECT),
                browser::encode_component(state),
                browser::encode_component(nonce)
            ),
            true,
        ),
        _ => (browser::authorize_url(clients::SIGN_IN, state, nonce), false),
    }
}

/// V116-26 The stand-in's result: the account it ran for, nothing stored.
fn mock_signed_in(app: &AppHandle, user_id: Option<&str>) -> Result<SignedIn, AuthError> {
    let id = user_id.ok_or(AuthError::NoAccount)?;
    let a = accounts(app).get(id).cloned().ok_or(AuthError::NoAccount)?;
    Ok(SignedIn { user_id: a.user_id, display_name: a.display_name })
}

/// V108-K1 An app-window sign-in that went through keeps its Twitch login with the account.
/// V113-14 One approved by another Twitch user in the account's profile leaves that user's login
/// there: it goes (`session::clears_on_other_user`), so the next try starts signed out.
async fn after_app_window(app: &AppHandle, place: Place, user_id: Option<&str>, result: &Result<SignedIn, AuthError>) {
    if place != Place::App {
        return;
    }
    match (result, user_id) {
        (Ok(s), _) => crate::windows::sign_in::keep_login(app, &s.user_id).await,
        // The window ran in the profile (`Runs::Profile`).
        (Err(AuthError::OtherUser(_)), Some(id)) if crate::windows::sign_in::in_profile(app, id).is_some() => {
            let _ = crate::windows::twitch::sign_out(app, id);
        }
        _ => {}
    }
}

/// V108-02 The page to show again ("Open again"), where the running sign-in opened it.
pub fn reopen(app: &AppHandle) -> Result<(), String> {
    let page = app.state::<Auth>().page().ok_or("No sign-in is running.")?;
    open::open(app, &page)
}

/// The app's sign-in window closes unless a newer sign-in owns it.
fn ended(app: &AppHandle, mine: &tokio::sync::watch::Receiver<bool>) {
    let auth = app.state::<Auth>();
    if !auth.sign_in_replaced(mine) {
        auth.clear_page();
        crate::windows::sign_in::close(app);
    }
}

/// Checks the new token (whose, which app), keeps it, or undoes it for the wrong user.
async fn finish(
    app: &AppHandle,
    kind: TokenKind,
    user_id: Option<&str>,
    secret: Secret,
    source: TokenSource,
) -> Result<SignedIn, AuthError> {
    let auth = app.state::<Auth>();
    let who = inspect(&auth.http, &secret.access).await?;
    let wrong = if who.validation.client_id != secret.client_id {
        Some(AuthError::WrongClient)
    } else {
        user_id.and_then(|id| paste::same_user(&who.validation, id).err())
    };
    if let Some(e) = wrong {
        let http = auth.http.clone();
        tauri::async_runtime::spawn(async move {
            let _ = cyex_twitch::id::revoke(&http, &secret.client_id, &secret.access).await;
        });
        return Err(e);
    }
    save(app, &who, kind, secret, source)
}

/// V102-19 A GQL token pasted for an account signed in with Twitch, like Chatterino's
/// advanced sign-in without the other fields: the name and user ID are the account's.
/// The token has to be made for the GQL client ID and be that account's.
pub async fn add_gql_token(app: &AppHandle, user_id: &str, pasted: &str) -> Result<SignedIn, AuthError> {
    if accounts(app).get(user_id).is_none() {
        return Err(AuthError::NoAccount);
    }
    let token = paste::token_from(pasted).ok_or(AuthError::NotAToken)?;
    let auth = app.state::<Auth>();
    let who = inspect(&auth.http, &token).await?;
    paste::check_gql(&who.validation, user_id)?;
    let secret = Secret {
        access: token,
        refresh: None,
        client_id: clients::GQL.to_owned(),
    };
    save(app, &who, TokenKind::Gql, secret, TokenSource::Pasted)
}

fn save(
    app: &AppHandle,
    who: &Inspected,
    kind: TokenKind,
    secret: Secret,
    source: TokenSource,
) -> Result<SignedIn, AuthError> {
    let user_id = &who.validation.user_id;
    app.state::<Auth>()
        .vault
        .put(user_id, kind, secret)
        .map_err(AuthError::Store)?;
    let now = unix_now();
    update_accounts(app, |a| {
        roster::record_sign_in(a, who, kind, source, now);
        true
    })
    .map_err(AuthError::Store)?;
    notify(app);
    Ok(SignedIn {
        user_id: user_id.clone(),
        display_name: who.display_name.clone(),
    })
}

pub fn remove_account(app: &AppHandle, user_id: &str) -> Result<(), String> {
    for kind in TokenKind::ALL {
        forget(app, user_id, kind)?;
    }
    update_accounts(app, |a| {
        roster::remove_account(a, user_id);
        true
    })?;
    // V1051-02 Its 7TV session goes too.
    crate::cosmetics::forget_account(app, user_id);
    // V109-B02 And its cyex session (ended on the server, best effort).
    crate::cyex::forget_account(app, user_id);
    // V112-14 And its cyex.tv session (revoked, best effort).
    crate::cyextv::forget_account(app, user_id);
    // V108-C01 And the chats it closed.
    crate::chat::forget_account(app, user_id);
    // 3.8 Its Twitch-page sign-in goes too.
    crate::windows::twitch::forget(app, user_id);
    notify(app);
    Ok(())
}

pub fn remove_token(app: &AppHandle, user_id: &str, kind: TokenKind) -> Result<(), String> {
    forget(app, user_id, kind)?;
    update_accounts(app, |a| {
        roster::remove_token(a, user_id, kind);
        true
    })?;
    notify(app);
    Ok(())
}

/// Deletes the token. Tokens this app signed in for are also revoked on Twitch; pasted
/// ones are left alone, since they may be used elsewhere.
fn forget(app: &AppHandle, user_id: &str, kind: TokenKind) -> Result<(), String> {
    let auth = app.state::<Auth>();
    let source = accounts(app)
        .get(user_id)
        .and_then(|a| kind.meta(a))
        .map(|m| m.source);
    let Some(secret) = auth.vault.forget(user_id, kind)? else {
        return Ok(());
    };
    if matches!(source, Some(TokenSource::Device | TokenSource::Browser)) {
        let http = auth.http.clone();
        tauri::async_runtime::spawn(async move {
            let _ = cyex_twitch::id::revoke(&http, &secret.client_id, &secret.access).await;
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v116_26_only_a_mocked_app_window_sign_in_leaves_twitch() {
        let (real, mocked) = sign_in_page("s1", "n1", Place::App, true, None);
        assert!(!mocked && open::allowed(&real) && real.starts_with("https://id.twitch.tv/oauth2/authorize?"));
        assert!(real.contains("response_type=token+id_token") && real.contains("&nonce=n1&"), "V117-25");
        let (m, mocked) = sign_in_page("s1", "n1", Place::App, true, Some("127.0.0.1:5321"));
        assert!(mocked);
        assert!(m.starts_with("http://127.0.0.1:5321/oauth2/authorize?response_type=token+id_token&client_id="));
        assert!(m.ends_with("&redirect_uri=http%3A%2F%2Flocalhost%3A17563%2Fauth&state=s1&nonce=n1"));
        assert!(!m.contains("twitch.tv"));
        // The browser, or a new account, never gets the stand-in.
        assert!(!sign_in_page("s1", "n1", Place::Browser, true, Some("127.0.0.1:5321")).1);
        assert!(!sign_in_page("s1", "n1", Place::App, false, Some("127.0.0.1:5321")).1);
    }
}
