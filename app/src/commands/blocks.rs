//! V118-32 Settings → Ignores: the Twitch block list and the pictures of its people.

use cyex_twitch::blocks::BlockedUser;
use cyex_twitch::gql::{self, Picture};
use tauri::AppHandle;

use crate::chat::{blocks, usercard};

use super::CmdResult;

/// Everyone `account` blocked on Twitch, the newest first.
#[tauri::command]
pub async fn blocks_list(app: AppHandle, account: String) -> CmdResult<Vec<BlockedUser>> {
    blocks::list(&app, &account).await
}

/// Blocks or unblocks someone on Twitch, with no chat open.
#[tauri::command]
pub async fn blocks_set(app: AppHandle, account: String, user: BlockedUser, on: bool) -> CmdResult<()> {
    blocks::set(&app, &account, &user, on).await
}

/// Profile pictures by user id or login, public. Unknown and banned people are left out.
#[tauri::command]
pub async fn people_pictures(app: AppHandle, ids: Vec<String>, logins: Vec<String>) -> CmdResult<Vec<Picture>> {
    gql::pictures(&usercard::http(&app), &ids, &logins).await.map_err(|e| e.to_string())
}
