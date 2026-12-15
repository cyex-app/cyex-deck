//! V116-10 IPC for Discord activity.

use tauri::{AppHandle, WebviewWindow};

use crate::discord_activity::{self, DiscordActivityState, OnAir};
use crate::windows;

/// What plays in the main window's tab on screen (or the held one), `None` for nothing. Only
/// the main window counts: a popped-out tab is ignored.
#[tauri::command]
pub fn discord_activity_on_air(app: AppHandle, window: WebviewWindow, on_air: Option<OnAir>) {
    if window.label() == windows::MAIN {
        discord_activity::set_on_air(&app, on_air);
    }
}

/// Whether this build can share, how the link stands and whether it's paused.
#[tauri::command]
pub fn discord_activity_state() -> DiscordActivityState {
    discord_activity::snapshot()
}

/// Settings' Resume (and Pause): the same as the tray's.
#[tauri::command]
pub fn discord_activity_pause(app: AppHandle, paused: bool) -> DiscordActivityState {
    discord_activity::set_paused(&app, paused);
    discord_activity::snapshot()
}
