//! Home and discover (1.6, 1.7) wired to Tauri. Follows are cached per account
//! (`follows`); discover lists go straight to Twitch (`discover`).

pub mod discover;
pub mod follows;
mod ics;
pub mod recaps;
pub mod schedule;

use cyex_twitch::Http;
use tauri::{AppHandle, Manager};

pub fn init(app: &AppHandle) {
    app.manage(follows::Follows::default());
    app.manage(schedule::Schedules::default());
    app.manage(recaps::Recaps::default());
}

/// V114-24..28 The client for clips by category, recaps, teams and the lists of discover:
/// Twitch, or in a test build the browse mock (`CYEX_BROWSE_MOCK`, a test data folder only).
pub(crate) fn http(app: &AppHandle) -> Http {
    let http = app.state::<crate::auth::Auth>().http.clone();
    #[cfg(feature = "mocks")]
    let http = crate::mock_url::http_via(app, http, &["CYEX_BROWSE_MOCK"], "browse");
    http
}
