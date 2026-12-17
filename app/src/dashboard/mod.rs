//! V114-20..22 The creator dashboard's Helix sections: the schedule, subscribers and the Bits
//! leaderboard, and Custom Power-ups. Each call acts on the account the dashboard has picked
//! (its own channel) with that account's Helix token, only when the token has the scope the
//! call needs; without it the line is the usual "needs the Twitch sign-in" (the UI shows Add).
//! Mocks (`CYEX_GQL_DASHBOARD_MOCK`, mocks builds, test data folder only) get the same calls
//! with a fake sign-in, scope checks skipped.

pub mod community;
pub mod power_ups;
pub mod schedule;
pub mod teams;

use cyex_twitch::{Error, Http, helix};
use tauri::AppHandle;

use crate::needs::NEEDS_HELIX;

/// Who calls: the account's Helix token for its own channel.
pub struct Own {
    pub http: Http,
    /// The account's user id: the channel too.
    pub id: String,
    token: String,
    client_id: String,
}

impl Own {
    pub fn auth(&self) -> helix::Auth<'_> {
        crate::auth::helix_auth(&self.token, &self.client_id)
    }
}

fn http(app: &AppHandle) -> Http {
    let http = crate::streammanager::http(app);
    #[cfg(feature = "mocks")]
    let http = crate::mock_url::http_via(app, http, &crate::streammanager::gql_call::MOCK_VARS, "dashboard");
    http
}

/// The call for `account` (the manager's when `None`). `scope`: one the token must hold;
/// `None` takes any Helix token.
pub fn own(app: &AppHandle, account: Option<&str>, scope: Option<&str>) -> Result<Own, String> {
    let id = match account {
        Some(a) => a.to_owned(),
        None => crate::streammanager::manager(app).ok_or(NEEDS_HELIX)?.account_id,
    };
    let http = http(app);
    if http.mock_base().is_some() {
        return Ok(Own { http, id, token: "mock-token".into(), client_id: "mock-client".into() });
    }
    let (token, client_id) = match scope {
        Some(s) => crate::auth::helix_scoped(app, &id, s),
        None => crate::auth::helix_token(app, &id),
    }
    .ok_or(NEEDS_HELIX)?;
    Ok(Own { http, id, token, client_id })
}

/// What Twitch said, as a short line.
pub fn fail(e: &Error) -> String {
    match e {
        Error::Api { status, message } => crate::moderation::codes::helix(*status, message),
        other => other.to_string(),
    }
}

/// Now, as Twitch reads a time (RFC 3339).
pub fn now_rfc3339() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

/// An RFC 3339 time as an instant, or `None`.
pub fn parse_time(text: &str) -> Option<time::OffsetDateTime> {
    time::OffsetDateTime::parse(text.trim(), &time::format_description::well_known::Rfc3339).ok()
}
