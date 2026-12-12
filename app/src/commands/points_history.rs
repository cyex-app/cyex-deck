//! V114-35 The points menu's balance chart.

use tauri::AppHandle;

use super::CmdResult;
use crate::chat::points_history;

/// Balance samples `(unix ms, balance)` of the channel this chat shows, oldest first.
#[tauri::command]
pub fn chat_points_history(app: AppHandle, view: u32) -> CmdResult<Vec<(i64, u64)>> {
    points_history::history(&app, view)
}
