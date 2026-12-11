//! V114-05 Test builds only: `CYEX_STREAK_MOCK` on a test data folder offers a shareable watch
//! streak in every chat (the count, default 5) and answers its share itself, so it never reaches
//! Twitch. The channel id still comes from the real read. Set off a test data folder: nothing.

use std::time::Duration;

use cyex_twitch::gql::milestones::Milestone;
use tauri::AppHandle;

const VAR: &str = "CYEX_STREAK_MOCK";
const ID: &str = "mock-streak-";

fn value(app: &AppHandle) -> Option<u32> {
    let raw = std::env::var(VAR).ok().filter(|v| !v.trim().is_empty())?;
    crate::paths::webview(app)?;
    Some(raw.trim().parse::<u32>().unwrap_or(5).max(1))
}

fn milestone(login: &str, value: u32) -> Milestone {
    Milestone {
        id: format!("{ID}{}-{value}", login.to_ascii_lowercase()),
        category: "WATCH_STREAK".into(),
        value,
        state: "ACTIVE".into(),
        share_status: "CAN_SHARE".into(),
    }
}

/// The mock's streak in place of Twitch's, when it is on.
pub fn patch(app: &AppHandle, login: &str, real: Option<Milestone>) -> Option<Milestone> {
    match value(app) {
        Some(v) => Some(milestone(login, v)),
        None => real,
    }
}

/// `None`: not the mock's milestone, the real share runs.
pub async fn share(milestone_id: &str) -> Option<Result<(), String>> {
    if !milestone_id.starts_with(ID) {
        return None;
    }
    tokio::time::sleep(Duration::from_millis(400)).await;
    eprintln!("streak mock: shared {milestone_id}");
    Some(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mock_streak_is_shareable() {
        let m = milestone("Chan", 7);
        assert!(m.is_streak() && m.id.starts_with(ID));
        assert_eq!((m.value, m.share_status.as_str()), (7, "CAN_SHARE"));
    }
}
