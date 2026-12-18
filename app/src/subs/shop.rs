//! V116-SG Subscribe and gift from the app: reads what a channel sells (`gql::sub_shop`) with
//! the account's GQL token (or signed out), and opens Twitch's own checkout page in the
//! account's Twitch window. The app never buys: payment stays on Twitch's page.
//! Mocks builds: `CYEX_GQL_SUBS_MOCK=http://127.0.0.1:<port>` (`tools/mock/subs.mjs`, test data
//! folder only) answers the reads; the checkout goes to the Twitch login mock's
//! `/products/…` (`CYEX_TWITCH_LOGIN_MOCK`), never twitch.tv.

use cyex_twitch::Http;
use cyex_twitch::gql::sub_shop as api;
use tauri::{AppHandle, Manager};

use crate::auth::{Auth, gql_auth_or_public, gql_token};

/// The subs mock's client, if one is set (mocks builds). The chat menu's sub read uses it too.
#[cfg(feature = "mocks")]
pub(crate) fn mock(app: &AppHandle) -> Result<Option<Http>, String> {
    let base = crate::mock_url::gated(app, &["CYEX_GQL_SUBS_MOCK"], "subs")?;
    Ok(base.map(|b| app.state::<Auth>().http.mocked(&b)))
}

/// R10 No mock outside a mocks build.
#[cfg(not(feature = "mocks"))]
pub(crate) fn mock(_: &AppHandle) -> Result<Option<Http>, String> {
    Ok(None)
}

/// Twitch's own sign-in (Sign in with Twitch) on the account, which the header buttons, the
/// commands and the checkout need. Mocks builds with the subs mock set count every account as
/// signed in there, so the pop-up is testable without a real sign-in (test data folder only).
pub fn twitch_sign_in(app: &AppHandle, account: &str) -> bool {
    crate::auth::helix_token(app, account).is_some() || mock_on(app)
}

/// The subs mock is set and allowed (mocks builds, test data folder, loopback).
pub fn mock_on(app: &AppHandle) -> bool {
    matches!(mock(app), Ok(Some(_)))
}

fn failed(e: cyex_twitch::Error) -> String {
    if e.is_network() {
        return "Couldn’t reach Twitch.".into();
    }
    eprintln!("subs shop: {e}");
    "Can’t load subs right now.".into()
}

/// Runs `f` with the client and the sign-in to use: the mock's (a stand-in token is added
/// by the mocked client), the account's GQL sign-in, or none.
async fn with_auth<T, F, Fut>(app: &AppHandle, account: Option<&str>, f: F) -> Result<T, String>
where
    F: FnOnce(Http, Option<(String, String)>) -> Fut,
    Fut: std::future::Future<Output = cyex_twitch::Result<T>>,
{
    if let Some(http) = mock(app)? {
        return f(http, None).await.map_err(failed);
    }
    let http = app.state::<Auth>().http.clone();
    f(http, account.and_then(|a| gql_token(app, a))).await.map_err(failed)
}

pub async fn shop(app: &AppHandle, account: Option<&str>, login: &str, recipient: &str) -> Result<Option<api::Shop>, String> {
    let login = cyex_core::login::normalize(login).ok_or("No channel by that name.")?;
    let recipient = recipient.trim().to_ascii_lowercase();
    if !recipient.is_empty() && !cyex_core::login::is_login(&recipient) {
        return Err("No one by that name.".into());
    }
    with_auth(app, account, |http, pair| async move { api::shop(&http, gql_auth_or_public(pair.as_ref()), &login, &recipient).await }).await
}

/// Whether the channel sells subs, signed out (the header's buttons).
pub async fn sells(app: &AppHandle, login: &str) -> Result<bool, String> {
    let login = cyex_core::login::normalize(login).ok_or("No channel by that name.")?;
    with_auth(app, None, |http, pair| async move { api::sells(&http, gql_auth_or_public(pair.as_ref()), &login).await }).await
}

pub async fn can_gift(app: &AppHandle, account: &str, recipient: &str, product_id: &str) -> Result<Option<bool>, String> {
    let recipient = cyex_core::login::normalize(recipient).ok_or("No one by that name.")?;
    let product = product_id.to_owned();
    with_auth(app, Some(account), |http, pair| async move { api::can_gift(&http, gql_auth_or_public(pair.as_ref()), &recipient, &product).await }).await
}

pub async fn search_users(app: &AppHandle, text: &str) -> Result<Vec<api::User>, String> {
    let text = text.trim().trim_start_matches('@').to_owned();
    if text.is_empty() || text.chars().count() > 25 {
        return Ok(Vec::new());
    }
    with_auth(app, None, |http, pair| async move { api::search_users(&http, gql_auth_or_public(pair.as_ref()), &text, 8).await }).await
}

/// The checkout page's address: twitch.tv, or the login mock's in a mocks build.
fn base(app: &AppHandle) -> String {
    match crate::windows::twitch::site(app).mock {
        Some(host) => format!("http://{host}"),
        None => "https://www.twitch.tv".to_owned(),
    }
}

/// Opens Twitch's checkout for `product` in the account's Twitch window (V116-SG7).
pub async fn checkout(app: &AppHandle, account: &str, product: &str, c: &api::Checkout) -> Result<(), String> {
    let url = api::checkout_url(&base(app), product, c).ok_or("That page isn’t available.")?;
    // As the other sub pages (V102-20): only with Twitch's own sign-in.
    if !twitch_sign_in(app, account) {
        return Err("Needs Sign in with Twitch on this account.".into());
    }
    crate::windows::twitch::open_checkout(app, account, &url)
}
