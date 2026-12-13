//! Home and discover commands (1.6, 1.7).

use cyex_twitch::gql::teams::{Team, TeamRef};
use cyex_twitch::gql::{
    self, Category, CategoryStreams, ChannelCard, Clip, ClipPeriod, ClipSort, Page, SearchResults, Story, StreamFilter,
};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::auth::Auth;
use crate::browse::recaps::{self, Recap};
use crate::browse::schedule::{self, ChannelSchedule, NextStream};
use crate::browse::{discover, follows};

use super::CmdResult;

/// 1.6 Channels the account follows. `force` fetches the whole list again.
#[tauri::command]
pub async fn home_follows(app: AppHandle, account: String, force: bool) -> CmdResult<Vec<ChannelCard>> {
    follows::follows(&app, &account, force).await
}

/// V115-L2 Home's minute: what changed in the follows since the version the page holds
/// (`have`); the whole list when it holds none or `force`.
#[tauri::command]
pub async fn home_follows_update(
    app: AppHandle,
    account: String,
    force: bool,
    have: Option<u64>,
) -> CmdResult<follows::FollowsUpdate> {
    follows::update(&app, &account, force, have).await
}

/// H2 Channels by user id, e.g. favorites. Public.
#[tauri::command]
pub async fn home_channels(app: AppHandle, ids: Vec<String>) -> CmdResult<Vec<ChannelCard>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let http = app.state::<Auth>().http.clone();
    gql::cards(&http, &ids).await.map_err(follows::error_text)
}

#[tauri::command]
pub async fn discover_streams(
    app: AppHandle,
    filter: StreamFilter,
    after: Option<String>,
) -> CmdResult<Page<ChannelCard>> {
    discover::streams(&app, &filter, after.as_deref()).await
}

#[tauri::command]
pub async fn discover_categories(app: AppHandle, after: Option<String>) -> CmdResult<Page<Category>> {
    discover::categories(&app, after.as_deref()).await
}

#[tauri::command]
pub async fn discover_category(
    app: AppHandle,
    slug: String,
    filter: StreamFilter,
    after: Option<String>,
) -> CmdResult<Option<CategoryStreams>> {
    discover::category(&app, &slug, &filter, after.as_deref()).await
}

#[tauri::command]
pub async fn discover_search(app: AppHandle, text: String) -> CmdResult<SearchResults> {
    discover::search(&app, text.trim()).await
}

#[tauri::command]
pub async fn discover_search_more(
    app: AppHandle,
    text: String,
    after: String,
) -> CmdResult<Page<ChannelCard>> {
    discover::search_more(&app, text.trim(), &after).await
}

/// H4
#[tauri::command]
pub async fn discover_followed_categories(app: AppHandle, account: String) -> CmdResult<Vec<Category>> {
    discover::followed_categories(&app, &account).await
}

/// V108-N03 A channel's upcoming streams and vacation. Public.
#[tauri::command]
pub async fn schedule_channel(app: AppHandle, login: String) -> CmdResult<ChannelSchedule> {
    schedule::channel(&app, &login).await
}

/// V108-N03 The next planned stream of each channel that has one, by user id. Never fails:
/// what couldn't be read is left out.
#[tauri::command]
pub async fn schedule_next(app: AppHandle, ids: Vec<String>) -> Vec<NextStream> {
    schedule::next(&app, ids).await
}

/// V108-N03 Saves a channel's schedule as an .ics file through a save dialog. `None`:
/// cancelled, or nothing planned; else the path.
#[tauri::command]
pub async fn schedule_save_ics(app: AppHandle, login: String, name: String) -> CmdResult<Option<String>> {
    let Some(text) = schedule::ics_text(&app, &login, &name).await? else {
        return Err("Nothing planned to save.".into());
    };
    let file = format!("{}-schedule.ics", login.trim().to_ascii_lowercase());
    let asked = app.clone();
    let picked = tokio::task::spawn_blocking(move || {
        asked
            .dialog()
            .file()
            .set_title("Save schedule")
            .set_file_name(file)
            .add_filter("Calendar", &["ics"])
            .blocking_save_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(target) = picked else { return Ok(None) };
    let path = target.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// V114-24 A category's clips by time and order. Public.
#[tauri::command]
pub async fn category_clips(app: AppHandle, slug: String, period: ClipPeriod, sort: ClipSort) -> CmdResult<Vec<Clip>> {
    gql::category_clips(&crate::browse::http(&app), &slug, period, sort).await.map_err(follows::error_text)
}

/// V114-24 What Twitch calls trending clips across categories. Public.
#[tauri::command]
pub async fn trending_clips(app: AppHandle) -> CmdResult<Vec<Clip>> {
    gql::trending_clips(&crate::browse::http(&app)).await.map_err(follows::error_text)
}

/// V114-26 The recap of each followed channel (by user id) that has one, newest first.
/// Needs a GQL sign-in.
#[tauri::command]
pub async fn recaps_followed(app: AppHandle, account: String, ids: Vec<String>) -> CmdResult<Vec<Recap>> {
    recaps::read(&app, &account, ids).await
}

/// V114-26 One channel's recap parts for the story player, oldest first.
#[tauri::command]
pub async fn channel_recap_stories(app: AppHandle, account: String, channel_id: String) -> CmdResult<Vec<Story>> {
    recaps::stories(&app, &account, &channel_id).await
}

/// V114-27 The team a channel shows, if any. Public.
#[tauri::command]
pub async fn channel_team(app: AppHandle, login: String) -> CmdResult<Option<TeamRef>> {
    gql::teams::channel_team(&crate::browse::http(&app), login.trim()).await.map_err(follows::error_text)
}

/// V114-27 A team's page by its URL name. `None` if there is no such team. Public.
#[tauri::command]
pub async fn team_page(app: AppHandle, name: String) -> CmdResult<Option<Team>> {
    gql::teams::team(&crate::browse::http(&app), name.trim()).await.map_err(follows::error_text)
}
