//! V114-09 Pushes the mod feed's monitored and restricted users into the channel's rooms,
//! so their live lines are flagged (the data lives in `moderation::low_trust`).

use cyex_chat::{LowTrust, Room};
use tauri::AppHandle;

/// One user's status changed (`None`: no longer monitored or restricted).
pub fn set(app: &AppHandle, login: &str, user_id: &str, status: Option<LowTrust>) {
    super::each_room(app, login, |room, _| {
        room.set_low_trust(user_id, status);
        Vec::new()
    });
}

/// A room opening starts with what the feed last said for its channel.
pub fn seed(app: &AppHandle, room: &mut Room) {
    let all = crate::moderation::low_trust::of_login(app, &room.login);
    room.replace_low_trust(all);
}
