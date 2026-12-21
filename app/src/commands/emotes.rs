//! Emote, badge and paint commands (1.37-1.41).

use cyex_chat::model::Provider;
use cyex_emotes::Looks;
use cyex_emotes::bttv::api::BotCommand;
use cyex_emotes::ffz::api::RoomBadges;
use tauri::AppHandle;

use crate::emotes::edit::{self, EditDone, EditFail, EditOp, EditOptions, NameCheck, Reachability};
use crate::emotes::{self, EmoteCard, menu::EmoteMenu};

/// Who wears what among these users (by id), with the paints and badges they use.
#[tauri::command]
pub fn emotes_looks(app: AppHandle, window: tauri::Window, users: Vec<String>) -> Looks {
    emotes::looks_for(&app, window.label(), &users)
}

/// Opt-in, channel-specific JilTV badge lookup for up to 100 logins.
#[tauri::command]
pub async fn emotes_jiltv_badges(
    app: AppHandle,
    channel: String,
    users: Vec<String>,
) -> Option<std::collections::HashMap<String, (String, String)>> {
    emotes::jiltv::lookup(&app, channel, users).await
}

/// V109-F78 A usercard opened: read what this user wears from 7TV, if it isn't known yet.
/// The answer comes as a normal looks push.
#[tauri::command]
pub fn emotes_card_look(app: AppHandle, twitch_id: String) {
    emotes::card_look(&app, &twitch_id);
}

/// 1.40 Everything the emote menu shows for a chat and the account reading it.
#[tauri::command]
pub async fn emotes_menu(
    app: AppHandle,
    login: String,
    account: Option<String>,
) -> Result<EmoteMenu, String> {
    emotes::menu::menu(&app, &login, account.as_deref()).await
}

/// 1.41 An emote card's facts.
#[tauri::command]
pub async fn emotes_card(
    app: AppHandle,
    login: String,
    provider: Provider,
    id: String,
    name: String,
    sender: Option<String>,
) -> Result<EmoteCard, String> {
    emotes::card(&app, &login, provider, &id, &name, sender.as_deref()).await
}

/// 1.39 FFZ's pictures for a channel's mods and VIPs.
#[tauri::command]
pub fn emotes_room_badges(app: AppHandle, login: String) -> RoomBadges {
    emotes::room_badges(&app, &login)
}

/// C13 Chat bot commands in a channel.
#[tauri::command]
pub async fn emotes_bot_commands(app: AppHandle, login: String) -> Result<Vec<BotCommand>, String> {
    emotes::bot_commands(&app, &login).await
}

/// C23 A user's 7TV profile picture, if they have one.
#[tauri::command]
pub async fn emotes_avatar(app: AppHandle, login: String) -> Option<cyex_emotes::seventv::api::Avatar> {
    emotes::avatar(&app, &login).await
}

/// V113-21 A Twitch user's cyex.tv profile picture, if one shows now.
#[tauri::command]
pub async fn emotes_cyextv_avatar(app: AppHandle, user_id: String) -> Option<cyex_emotes::seventv::api::Avatar> {
    emotes::cyextv_avatar(&app, &user_id).await
}

/// V116-16 Test builds only: `CYEX_7TV_CDN_MOCK=http://127.0.0.1:<port>` on a test data
/// folder stands in for the mirror host, so a dead mirror can be tried. `None` otherwise.
#[tauri::command]
pub fn emotes_cdn_mock(app: AppHandle) -> Option<String> {
    #[cfg(feature = "mocks")]
    {
        crate::mock_url::gated(&app, &["CYEX_7TV_CDN_MOCK"], "7TV picture").ok().flatten().map(|b| format!("{b}/"))
    }
    #[cfg(not(feature = "mocks"))]
    {
        let _ = app;
        None
    }
}

/// V108-C16 A Twitch user's 7TV user id, for the usercard's 7TV profile button.
#[tauri::command]
pub async fn emotes_seventv_user(app: AppHandle, twitch_id: String) -> Option<String> {
    if twitch_id.is_empty() || !twitch_id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    emotes::seventv_user(&app, &twitch_id).await
}

/// V106-31/32 Reads what the account can edit on 7TV (kept 5 min unless `fresh`).
#[tauri::command]
pub async fn emotes_edit_warm(app: AppHandle, account: String, fresh: bool) -> Reachability {
    edit::warm(&app, &account, fresh).await
}

/// V106-31/32 What the menus offer for one emote in this chat. No network.
#[tauri::command]
pub fn emotes_edit_options(
    app: AppHandle,
    account: String,
    login: String,
    emote_id: String,
    name: String,
) -> EditOptions {
    edit::options(&app, &account, &login, &emote_id, &name)
}

/// V106-31/32 Whether a name is free in a set (R16).
#[tauri::command]
pub fn emotes_edit_name(
    app: AppHandle,
    account: String,
    set_id: String,
    alias: String,
    rename_from: Option<String>,
) -> NameCheck {
    edit::name_check(&app, &account, &set_id, &alias, rename_from.as_deref())
}

/// V106-31/32 One 7TV set edit (add, remove, rename).
#[tauri::command]
pub async fn emotes_edit(app: AppHandle, account: String, op: EditOp) -> Result<EditDone, EditFail> {
    edit::run(&app, &account, op).await
}
