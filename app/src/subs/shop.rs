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
    crate::crash::log_line(LOG, &format!("read failed: {e}"));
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
    let read = match mock(app)? {
        // The mocked client sends its own stand-in sign-in; the token here only marks the read
        // as signed in so every part is asked (it never leaves the mocked client).
        Some(http) => {
            let auth = cyex_twitch::gql::Auth { client_id: cyex_twitch::clients::GQL, token: account.map(|_| "mock") };
            api::shop(&http, auth, &login, &recipient).await
        }
        None => {
            let http = app.state::<Auth>().http.clone();
            let pair = account.and_then(|a| gql_token(app, a));
            // V116-29 Signed out for want of a token: said in the log, so a shop without its
            // prices has a line saying why.
            if let (Some(a), None) = (account, &pair) {
                let why = crate::auth::why_not(app, a, cyex_auth::TokenKind::Gql);
                crate::crash::log_line(LOG, &signed_out_text(&login, why));
            }
            api::shop(&http, gql_auth_or_public(pair.as_ref()), &login, &recipient).await
        }
    };
    for f in &read.failures {
        crate::crash::log_line(LOG, &log_text(&login, f));
    }
    read.shop.map_err(failed)
}

/// V116-SG10 What went wrong in a shop read, in `logs\subs.log`.
const LOG: &str = "subs.log";

/// `shop satxris: ShopOffers failed: service error at user.subscriptionProducts.0.offers`. Twitch's
/// message and the part only: never a token or an address.
fn log_text(login: &str, f: &api::Failure) -> String {
    let how = if f.kept { "kept with an error" } else { "failed" };
    let at = if f.path.is_empty() { String::new() } else { format!(" at {}", f.path) };
    format!("shop {login}: {} {how}: {}{at}", f.op, f.message)
}

/// `shop vixi: read signed out (Extra Twitch features ran out): ShopStanding, ShopOffers, ShopBundles not asked`.
fn signed_out_text(login: &str, why: &str) -> String {
    format!("shop {login}: read signed out (Extra Twitch features {why}): ShopStanding, ShopOffers, ShopBundles not asked")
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

/// V116-SG11 What a click on the primary button did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "CheckoutOpen")]
pub enum Opened {
    /// Twitch's page is open in the account's Twitch window.
    Opened,
    /// The window isn't signed in to Twitch: nothing opened; the pop-up offers the sign-in.
    SignIn,
}

/// V116-SG11 With the window signed in, the page opens; without, nothing does (Twitch would only
/// show its own login over an empty page).
pub fn decide(web_session: bool) -> Opened {
    if web_session { Opened::Opened } else { Opened::SignIn }
}

/// The checkout address, once the account may use it (V102-20: Twitch's own sign-in on it).
fn checkout_target(app: &AppHandle, account: &str, product: &str, c: &api::Checkout) -> Result<String, String> {
    let url = api::checkout_url(&base(app), product, c).ok_or("That page isn’t available.")?;
    if !twitch_sign_in(app, account) {
        return Err("Needs Sign in with Twitch on this account.".into());
    }
    Ok(url)
}

/// Opens Twitch's checkout for `product` in the account's Twitch window (V116-SG7), if that
/// window is signed in to twitch.tv (V116-SG11, the V113-14 session check).
/// V116-38 `channel` (id, login): what is read again once the checkout ends.
pub async fn checkout(app: &AppHandle, account: &str, product: &str, c: &api::Checkout, channel: (&str, &str)) -> Result<Opened, String> {
    let url = checkout_target(app, account, product, c)?;
    let open = decide(crate::windows::twitch::holds_login(app, account).await);
    if open == Opened::Opened {
        crate::windows::twitch::open_checkout(app, account, &url)?;
        super::after::watch(app, account, channel.0, channel.1);
    }
    Ok(open)
}

/// V116-SG11 Twitch's own login in the account's Twitch window (a normal web sign-in: the app
/// puts no cookie or token in), then the same window goes on to the checkout. `false`: the
/// window was closed first or it took too long.
pub async fn checkout_sign_in(app: &AppHandle, account: &str, product: &str, c: &api::Checkout, channel: (&str, &str)) -> Result<bool, String> {
    let url = checkout_target(app, account, product, c)?;
    let ok = crate::windows::twitch::connect_then(app, account, Some(&url)).await?;
    if ok {
        super::after::watch(app, account, channel.0, channel.1);
    }
    Ok(ok)
}

/// V116-SG11 Whether the account's Twitch window is signed in to twitch.tv (for "More options
/// on Twitch", which then signs in with `twitch_connect`).
pub async fn web_session(app: &AppHandle, account: &str) -> bool {
    crate::windows::twitch::holds_login(app, account).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sg11_no_page_without_the_web_session() {
        assert_eq!(decide(false), Opened::SignIn);
        assert_eq!(decide(true), Opened::Opened);
    }

    #[test]
    fn sg10_log_lines_carry_the_part_and_message_only() {
        let f = api::Failure {
            op: "ShopOffers",
            message: "service error".into(),
            path: "user.subscriptionProducts.0.offers".into(),
            kept: false,
        };
        assert_eq!(log_text("satxris", &f), "shop satxris: ShopOffers failed: service error at user.subscriptionProducts.0.offers");
        let k = api::Failure { op: "ShopBundles", message: "service error".into(), path: String::new(), kept: true };
        assert_eq!(log_text("x", &k), "shop x: ShopBundles kept with an error: service error");
    }

    #[test]
    fn v116_29_a_signed_out_read_says_why() {
        assert_eq!(
            signed_out_text("vixi", "ran out"),
            "shop vixi: read signed out (Extra Twitch features ran out): ShopStanding, ShopOffers, ShopBundles not asked"
        );
    }
}
