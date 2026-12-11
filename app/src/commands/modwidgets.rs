//! IPC for V114 mod view pieces: Shield Mode (V114-07), banned users (V114-11) and the mods
//! in chat (V114-12).

use cyex_twitch::helix::moderation::BannedUser;
use tauri::AppHandle;

use crate::moderation::banned::{self, BannedPage};
use crate::moderation::shield::{self, Shield};

/// V114-07 The channel's Shield Mode; `None` while unknown. Changes come on `mod:shield`.
#[tauri::command]
pub async fn mod_shield(app: AppHandle, account: String, channel: String) -> Result<Option<Shield>, String> {
    shield::read(&app, &account, &channel).await
}

/// V114-07 The UI asks first before turning it on; off needs no confirm.
#[tauri::command]
pub async fn mod_set_shield(app: AppHandle, account: String, channel: String, on: bool) -> Result<(), String> {
    shield::set(&app, &account, &channel, on).await
}

#[tauri::command]
pub async fn mod_banned(app: AppHandle, account: String, channel: String, after: Option<String>) -> Result<BannedPage, String> {
    banned::page(&app, &account, &channel, after.as_deref()).await
}

#[tauri::command]
pub async fn mod_banned_find(app: AppHandle, account: String, channel: String, who: String) -> Result<Option<BannedUser>, String> {
    banned::find(&app, &account, &channel, &who).await
}

#[tauri::command]
pub async fn mod_active_mods(app: AppHandle, channel: String) -> Result<Vec<String>, String> {
    crate::moderation::queue::active_mods(&app, &channel).await
}
