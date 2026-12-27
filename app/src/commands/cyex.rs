//! V109-B02 The cyex cosmetics area's commands (Settings → Accounts).

use tauri::AppHandle;

use crate::cyex::check::{self, Stage};
use crate::cyex::{self, CyexEquipped, CyexHistory, CyexView};

#[tauri::command]
pub async fn cyex_view(app: AppHandle, account: String, browser: Option<bool>) -> CyexView {
    cyex::view(&app, &account, browser.unwrap_or(false)).await
}

/// V119-26 Where the account's Twitch check waits for the user, if it does.
#[tauri::command]
pub fn cyex_check_stage(account: String) -> Option<Stage> {
    check::stage(&account)
}

/// V119-26 Shows Twitch's window (or its page in the browser) again.
#[tauri::command]
pub async fn cyex_check_show(app: AppHandle, account: String) -> Result<(), String> {
    check::show(&app, &account)
}

/// V119-26 "Use your browser instead": the running check goes on there.
#[tauri::command]
pub fn cyex_check_browser(account: String) {
    check::to_browser(&account);
}

/// V119-26 Ends a check that waits in the browser.
#[tauri::command]
pub fn cyex_check_cancel(app: AppHandle, account: String) {
    check::cancel(&app, &account);
}

/// Rejects with the message to show.
#[tauri::command]
pub async fn cyex_equip(app: AppHandle, account: String, main: Option<String>, custom: bool) -> Result<CyexEquipped, String> {
    cyex::equip(&app, &account, main, custom).await
}

/// What the code gave, as a line; rejects with the message to show.
#[tauri::command]
pub async fn cyex_redeem(app: AppHandle, account: String, code: String) -> Result<String, String> {
    cyex::redeem(&app, &account, &code).await
}

/// V109-B06 The cyex Plus uploads; rejects with the message to show.
#[tauri::command]
pub async fn cyex_badge_history(app: AppHandle, account: String) -> Result<CyexHistory, String> {
    cyex::history(&app, &account).await
}

/// V109-B06 Puts an earlier approved upload back live; rejects with the message to show.
#[tauri::command]
pub async fn cyex_badge_restore(app: AppHandle, account: String, id: u64) -> Result<(), String> {
    cyex::restore(&app, &account, id).await
}

/// V109-B07 An own upload's preview picture (PNG bytes); rejects with the message to show.
#[tauri::command]
pub async fn cyex_badge_preview(app: AppHandle, account: String, url: String) -> Result<tauri::ipc::Response, String> {
    cyex::preview(&app, &account, &url).await.map(tauri::ipc::Response::new)
}
