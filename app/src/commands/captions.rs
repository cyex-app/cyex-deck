//! Captions pass 2: the caption coordinator's commands (`crate::captions`).

use tauri::ipc::{Channel, InvokeBody, Request};
use tauri::{AppHandle, WebviewWindow};

use crate::captions::{self, Available, CaptionMsg, Models, Offer, Snapshot, Wish};

use super::CmdResult;

/// What this build can caption. Looks for files only; loads nothing.
#[tauri::command]
pub fn caption_available() -> Available {
    captions::available()
}

/// CC on for a tile in this window, captioned in `spoken` (`auto` or a language tag), in
/// English if asked and possible. Status
/// and events arrive on `on_event`.
#[tauri::command]
pub fn caption_open(app: AppHandle, window: WebviewWindow, tile: String, spoken: String, english: bool, on_event: Channel<CaptionMsg>) -> CmdResult<u32> {
    captions::open(&app, window.label(), &tile, &spoken, english, on_event)
}

/// Pass 7: what captions for a tile still have to download. Looks at the disk only.
#[tauri::command(async)]
pub fn caption_offer(app: AppHandle, wish: Wish) -> CmdResult<Offer> {
    captions::offer(&app, &wish)
}

/// The user pressed Download: the only thing that starts one.
#[tauri::command(async)]
pub fn caption_download(app: AppHandle, wish: Wish) -> CmdResult<()> {
    captions::download(&app, &wish)
}

#[tauri::command(async)]
pub fn caption_download_cancel(app: AppHandle, key: String) {
    captions::cancel(&app, &key);
}

/// The running downloads; `captions:downloads` brings the changes.
#[tauri::command]
pub fn caption_downloads() -> Snapshot {
    captions::downloads()
}

/// Settings: the installed models.
#[tauri::command]
pub async fn caption_models() -> Models {
    captions::models().await
}

#[tauri::command]
pub async fn caption_remove(app: AppHandle, id: String) -> CmdResult<()> {
    captions::remove(&app, &id).await
}

/// The tile went out of sight or came back: hidden tiles get no events, only the newest when
/// shown again (spec 21).
#[tauri::command]
pub fn caption_visible(window: WebviewWindow, session: u32, visible: bool) {
    captions::visible(window.label(), session, visible);
}

/// CC off, or the player went away.
#[tauri::command]
pub fn caption_close(window: WebviewWindow, session: u32) {
    captions::close(window.label(), session);
}

/// One tap frame: raw body (see `captions/frame.rs`). Off the UI thread; never blocks.
#[tauri::command(async)]
pub fn caption_audio(window: WebviewWindow, request: Request<'_>) -> CmdResult<()> {
    match request.body() {
        InvokeBody::Raw(b) => captions::audio(window.label(), b),
        _ => Err("Bad frame.".into()),
    }
}

/// Test builds: sessions, worker and counters for the lifecycle tests.
#[cfg(feature = "mocks")]
#[tauri::command]
pub fn caption_debug() -> captions::Debug {
    captions::debug()
}
