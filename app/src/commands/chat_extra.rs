//! Phase 8 chat commands: search (F1, C29), feeds (F4), translation (C17), recordings
//! (X6), polls and predictions (C4), power-ups (1.42) and GIFs (1.43).

use cyex_chat::model::NoticeKind;
use cyex_twitch::giphy::Gif;
use cyex_twitch::gql::gifs::GifSent;
use cyex_twitch::gql::powerups::PowerUps;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use crate::chat::catalog::ChannelCatalog;
use crate::chat::cheer::{CheerInfo, CheerSent};
use crate::chat::feeds::{self, FeedEvent, FeedLine};
use crate::chat::powerups::{self, GifInfo, PowerUpBuy};
use crate::chat::record::{self, Recording, RecordingMeta};
use crate::chat::votes::{self, VotesUpdate};
use crate::chat::{self, Chat};

use super::CmdResult;

/// F1 Search one chat, or with no view every joined chat (C29).
#[tauri::command]
pub async fn chat_search(app: AppHandle, view: Option<u32>, query: String) -> CmdResult<Vec<FeedLine>> {
    chat::search::search(&app, view, &query).await
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FeedOpened {
    pub view: u32,
    pub lines: Vec<FeedLine>,
}

/// F4 Streams a feed tab's lines.
#[tauri::command]
pub fn feed_open(app: AppHandle, window: tauri::WebviewWindow, name: String, on_event: Channel<Vec<FeedEvent>>) -> FeedOpened {
    let (view, lines) = feeds::open(&app, &name, window.label(), on_event);
    FeedOpened { view, lines }
}

/// V118-93 Badge and cheer pictures of the channels a feed draws, as far as they were read.
#[tauri::command]
pub fn feed_catalogs(app: AppHandle, logins: Vec<String>) -> Vec<(String, ChannelCatalog)> {
    chat::feed_looks::catalogs(&app, &logins)
}

/// V107-MF A rules feed's Clear: only the lines the tab hid.
#[tauri::command]
pub fn feed_clear(app: AppHandle, name: String, keys: Vec<String>) {
    feeds::remove(&app, &name, &keys);
}

/// V119-25 The main window listens to `feed:news`.
#[tauri::command]
pub fn feed_news_start(app: AppHandle) {
    feeds::hear(&app);
}

#[tauri::command]
pub fn feed_close(app: AppHandle, view: u32) {
    feeds::close(&app, view);
}

/// C17 Right-click → Translate.
#[tauri::command]
pub async fn chat_translate(app: AppHandle, view: u32, id: String) -> CmdResult<()> {
    chat::translate::one(&app, view, &id).await
}

/// C17 The window's language, the default translation target.
#[tauri::command]
pub fn chat_set_language(app: AppHandle, lang: String) {
    chat::translate::set_ui_language(&app, &lang);
}

fn view_key(app: &AppHandle, view: u32) -> CmdResult<chat::RoomKey> {
    let chat = app.state::<Chat>();
    chat.view_key(view).ok_or_else(|| "This chat is closed.".into())
}

/// X6 Starts or stops recording a chat. Returns whether it records now.
#[tauri::command]
pub fn chat_record(app: AppHandle, view: u32, on: bool) -> CmdResult<bool> {
    let key = view_key(&app, view)?;
    if on {
        record::start(&app, &key)?;
        chat::local_line(&app, &key, NoticeKind::Info, "Recording this chat.");
    } else if let Some(meta) = record::stop(&app, &key) {
        let text = format!(
            "Recording saved: {} messages. It’s in Settings → Backup and sharing.",
            meta.messages
        );
        chat::local_line(&app, &key, NoticeKind::Info, &text);
    }
    Ok(record::is_recording(&app, &key))
}

#[tauri::command]
pub fn chat_recording_state(app: AppHandle, view: u32) -> CmdResult<bool> {
    Ok(record::is_recording(&app, &view_key(&app, view)?))
}

// Off the UI thread: these read or delete whole recordings on disk.
#[tauri::command(async)]
pub fn recordings_list(app: AppHandle) -> Vec<RecordingMeta> {
    record::list(&app)
}

/// X6 The recording's meta and pictures; its events follow over `on_events` in parts, the
/// last one shorter than the rest (or empty).
#[tauri::command(async)]
pub fn recording_load(app: AppHandle, id: String, on_events: Channel<record::Part>) -> CmdResult<Recording> {
    let (head, file) = record::open(&app, &id)?;
    match file {
        Some(file) => drop(tauri::async_runtime::spawn_blocking(move || {
            record::stream(file, |part| on_events.send(part).is_ok())
        })),
        None => {
            let _ = on_events.send(Vec::new());
        }
    }
    Ok(head)
}

#[tauri::command(async)]
pub fn recording_delete(app: AppHandle, id: String) -> CmdResult<()> {
    record::delete(&app, &id)
}

/// C4 What a chat shows of polls and predictions now.
#[tauri::command]
pub fn chat_votes(app: AppHandle, login: String) -> Option<VotesUpdate> {
    votes::state(&app, &login.to_ascii_lowercase())
}

/// V108-N25 The moments found in a channel's chat so far, oldest first.
#[tauri::command]
pub fn chat_moments(app: AppHandle, login: String) -> Vec<cyex_chat::moments::Moment> {
    chat::moments::list(&app, &login)
}

/// V108-N10 Messages per second in a channel's chat.
#[tauri::command]
pub fn chat_rate(app: AppHandle, login: String) -> cyex_chat::moments::Rate {
    chat::moments::rate(&app, &login)
}

#[tauri::command]
pub async fn chat_vote(app: AppHandle, view: u32, choice: String, points: Option<u32>) -> CmdResult<()> {
    votes::vote(&app, view, &choice, points).await
}

#[tauri::command]
pub async fn chat_predict(app: AppHandle, view: u32, outcome: String, points: u64) -> CmdResult<()> {
    votes::predict(&app, view, &outcome, points).await
}

/// 1.42 Power-ups and their prices in a chat.
#[tauri::command]
pub async fn chat_power_ups(app: AppHandle, view: u32) -> CmdResult<PowerUps> {
    powerups::list(&app, view).await
}

/// 1.42 Buys a power-up for `bits`, the price the user confirmed.
#[tauri::command]
pub async fn chat_power_up(app: AppHandle, view: u32, what: PowerUpBuy, bits: u32) -> CmdResult<()> {
    powerups::buy(&app, view, what, bits).await
}

/// V107-Bn The Bits picker: rules, balance, usable cheermotes.
#[tauri::command]
pub async fn chat_cheer_info(app: AppHandle, view: u32) -> CmdResult<CheerInfo> {
    chat::cheer::info(&app, view).await
}

/// V107-Bn Sends a cheer of `bits` (what the box showed), or asks first. Spends Bits.
#[tauri::command]
pub async fn chat_cheer(
    app: AppHandle,
    view: u32,
    text: String,
    bits: u32,
    confirmed: bool,
    careful: bool,
) -> CmdResult<CheerSent> {
    chat::cheer::send(&app, view, &text, bits, confirmed, careful).await
}

#[tauri::command]
pub async fn chat_gif_info(app: AppHandle, view: u32) -> CmdResult<GifInfo> {
    powerups::gif_info(&app, view).await
}

#[tauri::command]
pub async fn chat_gif_search(app: AppHandle, view: u32, query: String, offset: u32) -> CmdResult<Vec<Gif>> {
    powerups::gif_search(&app, view, &query, offset).await
}

#[tauri::command]
pub async fn chat_gif_send(
    app: AppHandle,
    view: u32,
    id: String,
    url: String,
    search: String,
) -> CmdResult<GifSent> {
    powerups::gif_send(&app, view, &id, &url, &search).await
}

/// V108-N12 The channel's shared chat session now (none and nobody when it isn't in one).
#[tauri::command]
pub fn chat_shared_state(app: AppHandle, channel: String) -> chat::shared::SharedChatUpdate {
    chat::shared::state(&app, &channel)
}

/// V114-30 The account a reply to a feed line would go out as (its user id), when a signed-in
/// chat of the channel still has the line.
#[tauri::command]
pub fn chat_reply_account(app: AppHandle, channel: String, id: String) -> Option<String> {
    chat::feed_reply::account(&app, &channel, &id)
}

/// V114-30 Replies to a feed line in its own chat, as `account` (refused if it lost the chat).
#[tauri::command]
pub async fn chat_feed_reply(app: AppHandle, channel: String, id: String, account: String, text: String) -> CmdResult<()> {
    chat::feed_reply::send(&app, &channel, &id, &account, &text).await
}

/// V111-53 The line is still in a joined room of the channel, so a feed tab can show it in its chat.
#[tauri::command]
pub fn chat_has_line(app: AppHandle, channel: String, id: String) -> bool {
    chat::peek::find(&app, &channel, &id).is_some()
}
