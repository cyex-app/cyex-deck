//! IPC for subscriptions (1.28) and Twitch's own pages in the app (3.8, 1.27).

use cyex_twitch::gql::subs::{ChannelSub, Subs};
use tauri::AppHandle;

use crate::subs;
use crate::windows::twitch;

use super::CmdResult;

#[tauri::command]
pub async fn subs_mine(app: AppHandle, account: String) -> CmdResult<Subs> {
    subs::mine(&app, &account).await
}

#[tauri::command]
pub async fn subs_channel(app: AppHandle, account: String, login: String) -> CmdResult<Option<ChannelSub>> {
    subs::channel(&app, &account, &login).await
}

#[tauri::command]
pub async fn subs_share_resub(
    app: AppHandle,
    account: String,
    login: String,
    token_id: String,
    message: String,
    streak: bool,
) -> CmdResult<()> {
    subs::share_resub(&app, &account, &login, &token_id, &message, streak).await
}

/// V108-N23 The watch streak the account can share in a channel, if any.
#[tauri::command]
pub async fn subs_streak(app: AppHandle, account: String, login: String) -> CmdResult<subs::Streak> {
    subs::streak(&app, &account, &login).await
}

/// V114-06 The watch streak for the Bits menu: count, streams to the next share, earned.
#[tauri::command]
pub async fn subs_streak_status(app: AppHandle, account: String, login: String) -> CmdResult<subs::StreakStatus> {
    subs::streak_status(&app, &account, &login).await
}

/// V108-N23 Shares the streak in chat. Only the Share button calls this.
#[tauri::command]
pub async fn subs_share_streak(
    app: AppHandle,
    account: String,
    channel_id: String,
    milestone_id: String,
    value: u32,
) -> CmdResult<()> {
    subs::share_streak(&app, &account, &channel_id, &milestone_id, value).await
}

/// V108-N23 Follows the milestones topic while a chat shows the streak prompt.
#[tauri::command]
pub fn subs_watch_streak(app: AppHandle, window: tauri::WebviewWindow, account: String, on: bool) {
    subs::watch_streak(&app, window.label(), &account, on);
}

#[tauri::command]
pub async fn subs_prime(app: AppHandle, account: String, channel_id: String) -> CmdResult<()> {
    subs::prime(&app, &account, &channel_id).await
}

#[tauri::command]
pub async fn subs_stop_renewal(app: AppHandle, account: String, sub_id: String) -> CmdResult<()> {
    subs::stop_renewal(&app, &account, &sub_id).await
}

/// Opens one of Twitch's pages in the account's Twitch window: `wallet`, `subscriptions`, `bits`,
/// `subscribe` or `gift` (these two name a channel).
#[tauri::command]
pub async fn twitch_page(
    app: AppHandle,
    account: String,
    kind: String,
    login: Option<String>,
) -> CmdResult<()> {
    let url = page_url(&app, &account, &kind, login.as_deref())?;
    twitch::open(&app, &account, &url).await
}

/// The page's address, once the account may open it (V102-20: payment methods and subs wait for
/// Twitch's own sign-in).
fn page_url(app: &AppHandle, account: &str, kind: &str, login: Option<&str>) -> Result<String, String> {
    let url = subs::page(kind, login.unwrap_or_default()).ok_or("That page isn’t available.")?;
    // Mocks builds with the subs mock: every account counts (as for the checkout).
    if !subs::shop::twitch_sign_in(app, account) {
        return Err("Sign in with Twitch first.".into());
    }
    Ok(url)
}

/// V116-SG14 Twitch's login in the account's Twitch window, then the same window goes on to the
/// page (`twitch_page`'s kinds). Only from the "Sign in" of the explained step. `false`: the
/// window was closed first or it took too long.
#[tauri::command]
pub async fn twitch_page_sign_in(
    app: AppHandle,
    account: String,
    kind: String,
    login: Option<String>,
) -> CmdResult<bool> {
    let url = page_url(&app, &account, &kind, login.as_deref())?;
    twitch::connect_page(&app, &account, &url).await
}

/// Opens any twitch.tv address in the account's Twitch window, e.g. from the bell.
#[tauri::command]
pub async fn twitch_open(app: AppHandle, account: String, url: String) -> CmdResult<()> {
    twitch::open(&app, &account, &url).await
}

/// Signs the account out of Twitch's pages in the app.
#[tauri::command]
pub fn twitch_sign_out(app: AppHandle, account: String) -> CmdResult<()> {
    twitch::sign_out(&app, &account)
}

/// V108-04 "Connect Twitch pages": twitch.tv's login in the account's window; `true` once
/// signed in there.
#[tauri::command]
pub async fn twitch_connect(app: AppHandle, account: String) -> CmdResult<bool> {
    if crate::auth::accounts(&app).get(&account).is_none() {
        return Err("That account isn’t signed in here.".into());
    }
    twitch::connect(&app, &account).await
}

/// V108-04 The accounts whose Twitch pages are signed in.
#[tauri::command]
pub fn twitch_connected(app: AppHandle) -> Vec<String> {
    twitch::connected(&app)
}

/// V116-SG9 What the channel sells and where the account stands (or signed out, `account`
/// null). `recipient` picks the gift-to-one-person offers ("" = anyone).
#[tauri::command]
pub async fn subs_shop(
    app: AppHandle,
    account: Option<String>,
    login: String,
    recipient: Option<String>,
) -> CmdResult<Option<cyex_twitch::gql::sub_shop::Shop>> {
    subs::shop::shop(&app, account.as_deref(), &login, recipient.as_deref().unwrap_or_default()).await
}

/// V116-SG1 Whether the channel sells subs (the header's buttons).
#[tauri::command]
pub async fn subs_sells(app: AppHandle, login: String) -> CmdResult<bool> {
    subs::shop::sells(&app, &login).await
}

/// V116-SG5 Whether `recipient` can get a gift of this product. `None`: no such user.
#[tauri::command]
pub async fn subs_can_gift(app: AppHandle, account: String, recipient: String, product_id: String) -> CmdResult<Option<bool>> {
    subs::shop::can_gift(&app, &account, &recipient, &product_id).await
}

/// V116-SG5 Recipient suggestions.
#[tauri::command]
pub async fn subs_search_users(app: AppHandle, text: String) -> CmdResult<Vec<cyex_twitch::gql::sub_shop::User>> {
    subs::shop::search_users(&app, &text).await
}

/// V116-SG7 Opens Twitch's checkout for a product in the account's Twitch window. Only a click
/// on the pop-up's primary button calls this; paying happens on Twitch's page.
#[tauri::command]
pub async fn subs_checkout(
    app: AppHandle,
    account: String,
    product: String,
    checkout: cyex_twitch::gql::sub_shop::Checkout,
    channel_id: String,
    login: String,
) -> CmdResult<subs::shop::Opened> {
    subs::shop::checkout(&app, &account, &product, &checkout, (&channel_id, &login)).await
}

/// V116-SG11 Twitch's login in the account's Twitch window, then the checkout there. Only from
/// the pop-up's Sign in button.
#[tauri::command]
pub async fn subs_checkout_sign_in(
    app: AppHandle,
    account: String,
    product: String,
    checkout: cyex_twitch::gql::sub_shop::Checkout,
    channel_id: String,
    login: String,
) -> CmdResult<bool> {
    subs::shop::checkout_sign_in(&app, &account, &product, &checkout, (&channel_id, &login)).await
}

/// V116-SG11 Whether the account's Twitch window is signed in to twitch.tv.
#[tauri::command]
pub async fn twitch_web_session(app: AppHandle, account: String) -> bool {
    subs::shop::web_session(&app, &account).await
}
