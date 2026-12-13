//! V115-ST2 Watch stats commands (15). The data never leaves this PC: no network here, and
//! nothing of it is logged (`stats/guard_tests.rs`). Queries read files off the runtime's
//! workers and work while stats are off (read-only).

use cyex_stats::{
    WatchCategoryPage, WatchCategoryRow, WatchChannelPage, WatchChannelRow, WatchChat, WatchDay, WatchDayRow, WatchDelete,
    WatchMilestones, WatchOverview, WatchRange, WatchReport, WatchStatus, WatchStreamList, WatchStreamSort, WatchClipRow,
};
use tauri::AppHandle;

use super::CmdResult;
use crate::stats;

/// Pieces a window measured. Cheap: dropped at once while stats are off. An error means they
/// weren't saved: the page keeps them for its next send. `open`: the window counts or holds
/// pieces (`true`), or this is its last send (`false`), so a close waits for it (V115-ST2).
#[tauri::command]
pub async fn stats_watch(app: AppHandle, window: tauri::Window, reports: Vec<WatchReport>, open: Option<bool>) -> CmdResult<()> {
    stats::watch::report(&app, window.label(), reports, open).await
}

#[tauri::command]
pub async fn stats_status(app: AppHandle) -> WatchStatus {
    stats::status(&app).await
}

#[tauri::command]
pub async fn stats_overview(app: AppHandle, range: WatchRange) -> WatchOverview {
    stats::query(&app, move |q| q.overview(&range)).await.unwrap_or_default()
}

#[tauri::command]
pub async fn stats_history(app: AppHandle, month: String) -> Vec<WatchDayRow> {
    stats::query(&app, move |q| q.history(&month)).await.unwrap_or_default()
}

#[tauri::command]
pub async fn stats_day(app: AppHandle, day: String) -> Option<WatchDay> {
    stats::query(&app, move |q| q.day(&day)).await.flatten()
}

#[tauri::command]
pub async fn stats_channels(app: AppHandle, range: WatchRange) -> Vec<WatchChannelRow> {
    stats::query(&app, move |q| q.channels(&range)).await.unwrap_or_default()
}

#[tauri::command]
pub async fn stats_channel(app: AppHandle, key: String, range: WatchRange) -> Option<WatchChannelPage> {
    let logins = stats::account_logins(&app);
    stats::query(&app, move |q| q.channel(&key, &range, &logins)).await.flatten()
}

#[tauri::command]
pub async fn stats_categories(app: AppHandle, range: WatchRange) -> Vec<WatchCategoryRow> {
    stats::query(&app, move |q| q.categories(&range)).await.unwrap_or_default()
}

#[tauri::command]
pub async fn stats_category(app: AppHandle, name: Option<String>, range: WatchRange) -> Option<WatchCategoryPage> {
    stats::query(&app, move |q| q.category(name.as_deref(), &range)).await.flatten()
}

#[tauri::command]
pub async fn stats_streams(
    app: AppHandle,
    channel: Option<String>,
    sort: WatchStreamSort,
    offset: u32,
    limit: u32,
) -> WatchStreamList {
    stats::query(&app, move |q| q.streams(channel.as_deref(), sort, offset, limit)).await.unwrap_or_default()
}

#[tauri::command]
pub async fn stats_clips(app: AppHandle, range: WatchRange) -> Vec<WatchClipRow> {
    stats::query(&app, move |q| q.clips(&range)).await.unwrap_or_default()
}

#[tauri::command]
pub async fn stats_chat(app: AppHandle, account: Option<String>, range: WatchRange) -> WatchChat {
    let logins = stats::account_logins(&app);
    let current = stats::current_account(&app);
    stats::query(&app, move |q| q.chat(account.or(current).as_deref(), &range, &logins)).await.unwrap_or_default()
}

#[tauri::command]
pub async fn stats_milestones(app: AppHandle) -> WatchMilestones {
    stats::query(&app, |q| q.milestones()).await.unwrap_or_default()
}

/// Rust save dialog; false = cancelled.
#[tauri::command]
pub async fn stats_export(app: AppHandle) -> CmdResult<bool> {
    stats::export::run(&app).await
}

#[tauri::command]
pub async fn stats_delete(app: AppHandle, scope: WatchDelete) -> CmdResult<()> {
    stats::delete(&app, scope).await
}
