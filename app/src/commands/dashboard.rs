//! V114-20..22 IPC for the creator dashboard's Helix sections: Schedule, Subscribers and the
//! Bits leaderboard, Power-ups. `account`: whose channel (the dashboard's pick).

use cyex_twitch::helix::bits::{Leader, Period};
use cyex_twitch::helix::channel::Category;
use cyex_twitch::helix::power_ups::{Edit, PowerUp, Switch};
use cyex_twitch::helix::schedule::{Schedule, SegmentEdit};
use cyex_twitch::helix::subscribers::SubPage;
use tauri::AppHandle;

use crate::dashboard::schedule::VacationEdit;
use crate::dashboard::{community, power_ups, schedule};

#[tauri::command]
pub async fn dash_schedule(app: AppHandle, account: Option<String>) -> Result<Schedule, String> {
    schedule::read(&app, account.as_deref()).await
}

#[tauri::command]
pub async fn dash_segment_create(app: AppHandle, account: Option<String>, edit: SegmentEdit) -> Result<(), String> {
    schedule::create(&app, account.as_deref(), &edit).await
}

#[tauri::command]
pub async fn dash_segment_update(
    app: AppHandle,
    account: Option<String>,
    id: String,
    edit: SegmentEdit,
) -> Result<(), String> {
    schedule::update(&app, account.as_deref(), &id, &edit).await
}

#[tauri::command]
pub async fn dash_segment_delete(app: AppHandle, account: Option<String>, id: String) -> Result<(), String> {
    schedule::delete(&app, account.as_deref(), &id).await
}

/// `window`: vacation on between those times; none turns it off.
#[tauri::command]
pub async fn dash_vacation(app: AppHandle, account: Option<String>, window: Option<VacationEdit>) -> Result<(), String> {
    schedule::vacation(&app, account.as_deref(), window.as_ref()).await
}

#[tauri::command]
pub async fn dash_categories(app: AppHandle, account: Option<String>, query: String) -> Result<Vec<Category>, String> {
    schedule::categories(&app, account.as_deref(), &query).await
}

#[tauri::command]
pub async fn dash_subs(app: AppHandle, account: Option<String>, cursor: Option<String>) -> Result<SubPage, String> {
    community::subs(&app, account.as_deref(), cursor.as_deref()).await
}

#[tauri::command]
pub async fn dash_bits(app: AppHandle, account: Option<String>, period: Period) -> Result<Vec<Leader>, String> {
    community::leaders(&app, account.as_deref(), period).await
}

#[tauri::command]
pub async fn dash_power_ups(app: AppHandle, account: Option<String>) -> Result<Vec<PowerUp>, String> {
    power_ups::list(&app, account.as_deref()).await
}

/// What is wrong with a Power-up's fields before they are sent; none when it can be saved.
#[tauri::command]
pub fn dash_power_up_check(edit: Edit) -> Option<String> {
    edit.problem()
}

#[tauri::command]
pub async fn dash_power_up_create(app: AppHandle, account: Option<String>, edit: Edit) -> Result<Option<PowerUp>, String> {
    power_ups::create(&app, account.as_deref(), &edit).await
}

#[tauri::command]
pub async fn dash_power_up_update(
    app: AppHandle,
    account: Option<String>,
    id: String,
    edit: Edit,
) -> Result<Option<PowerUp>, String> {
    power_ups::update(&app, account.as_deref(), &id, &edit).await
}

#[tauri::command]
pub async fn dash_power_up_switch(
    app: AppHandle,
    account: Option<String>,
    id: String,
    change: Switch,
) -> Result<Option<PowerUp>, String> {
    power_ups::switch(&app, account.as_deref(), &id, change).await
}

#[tauri::command]
pub async fn dash_power_up_delete(app: AppHandle, account: Option<String>, id: String) -> Result<(), String> {
    power_ups::delete(&app, account.as_deref(), &id).await
}
