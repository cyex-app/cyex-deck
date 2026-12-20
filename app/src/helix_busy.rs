//! V117-18 A user's action that waits for Twitch's request budget (see `cyex_twitch::helix::limit`)
//! shows "Twitch is busy, retrying" in the main window until the wait is over (`twitch:busy`).

use tauri::{AppHandle, Emitter};

use crate::windows::MAIN;

const EVENT: &str = "twitch:busy";

pub fn init(app: &AppHandle) {
    let app = app.clone();
    cyex_twitch::helix::on_busy(move |busy| {
        let _ = app.emit_to(MAIN, EVENT, busy);
    });
}
