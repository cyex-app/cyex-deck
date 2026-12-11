//! V114-09 Who is monitored or restricted, per channel, as far as the mod feed has told us
//! (EventSub `channel.suspicious_user.message` and `.update`; Twitch has no list to ask for).
//! Chat flags their live lines (`chat::low_trust`); the mod view's widget reads `list`.

use std::collections::HashMap;
use std::sync::Mutex;

use cyex_chat::LowTrust;
use cyex_eventsub::events::{Event, Who};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

/// Statuses kept per channel; the oldest go first.
const KEEP: usize = 1000;

/// One monitored or restricted user in a channel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LowTrustEntry {
    pub user_id: String,
    pub login: String,
    pub display: String,
    /// `true`: restricted, `false`: monitored.
    pub restricted: bool,
    /// When the feed last said so, ms.
    #[ts(type = "number")]
    pub ts: i64,
}

impl LowTrustEntry {
    pub fn status(&self) -> LowTrust {
        if self.restricted { LowTrust::Restricted } else { LowTrust::Monitored }
    }
}

/// Channel id -> user id -> entry.
#[derive(Default)]
pub struct Sets(Mutex<HashMap<String, HashMap<String, LowTrustEntry>>>);

pub fn init(app: &AppHandle) {
    app.manage(Sets::default());
}

/// The feed's events that carry a status: records it, and tells the channel's rooms.
/// Called once per event before `feeds::route` handles it.
pub fn observe(app: &AppHandle, channel_id: &str, login: Option<&str>, ev: &Event) {
    match ev {
        Event::Suspicious { user, status, .. } | Event::SuspiciousChanged { user, status, .. } => {
            set(app, channel_id, login, user, status);
        }
        _ => {}
    }
}

/// Records `status` (Twitch's `low_trust_status`) for a user; anything but monitored or
/// restricted clears them.
pub fn set(app: &AppHandle, channel_id: &str, login: Option<&str>, user: &Who, status: &str) {
    if user.id.is_empty() {
        return;
    }
    let parsed = LowTrust::parse(status);
    let changed = match app.try_state::<Sets>() {
        Some(sets) => {
            let mut all = sets.0.lock().unwrap_or_else(|p| p.into_inner());
            update(all.entry(channel_id.to_owned()).or_default(), user, parsed, crate::chat::now_ms())
        }
        None => false,
    };
    if changed && let Some(login) = login {
        crate::chat::low_trust::set(app, login, &user.id, parsed);
    }
}

/// Whether the map changed.
fn update(map: &mut HashMap<String, LowTrustEntry>, user: &Who, status: Option<LowTrust>, now: i64) -> bool {
    let Some(status) = status else {
        return map.remove(&user.id).is_some();
    };
    let entry = LowTrustEntry {
        user_id: user.id.clone(),
        login: user.login.clone(),
        display: if user.name.is_empty() { user.login.clone() } else { user.name.clone() },
        restricted: status == LowTrust::Restricted,
        ts: now,
    };
    // Same status again (every message of theirs says it): nothing to push.
    let same = map.get(&user.id).is_some_and(|e| e.restricted == entry.restricted);
    map.insert(user.id.clone(), entry);
    if map.len() > KEEP
        && let Some(old) = map.values().min_by_key(|e| e.ts).map(|e| e.user_id.clone())
    {
        map.remove(&old);
    }
    !same
}

/// Everyone known in a channel, newest first.
pub fn list(app: &AppHandle, channel_id: &str) -> Vec<LowTrustEntry> {
    let Some(sets) = app.try_state::<Sets>() else { return Vec::new() };
    let all = sets.0.lock().unwrap_or_else(|p| p.into_inner());
    let mut out: Vec<LowTrustEntry> = all.get(channel_id).map(|m| m.values().cloned().collect()).unwrap_or_default();
    out.sort_by_key(|e| std::cmp::Reverse(e.ts));
    out
}

/// For a room opening: (user id, status) of its channel.
pub fn of_login(app: &AppHandle, login: &str) -> Vec<(String, LowTrust)> {
    let Some(id) = super::channel_id(app, login) else { return Vec::new() };
    list(app, &id).into_iter().map(|e| (e.user_id.clone(), e.status())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(id: &str) -> Who {
        Who { id: id.into(), login: format!("u{id}"), name: String::new() }
    }

    #[test]
    fn tracks_status_changes_and_clears() {
        let mut m = HashMap::new();
        assert!(update(&mut m, &who("1"), LowTrust::parse("active_monitoring"), 1));
        assert!(!update(&mut m, &who("1"), LowTrust::parse("active_monitoring"), 2), "same again");
        assert_eq!(m["1"].ts, 2);
        assert!(update(&mut m, &who("1"), LowTrust::parse("restricted"), 3));
        assert!(m["1"].restricted && m["1"].display == "u1");
        assert!(update(&mut m, &who("1"), LowTrust::parse("none"), 4));
        assert!(m.is_empty());
        assert!(!update(&mut m, &who("1"), None, 5), "nothing to clear");
    }

    #[test]
    fn keeps_a_bounded_set() {
        let mut m = HashMap::new();
        for i in 0..=KEEP {
            update(&mut m, &who(&i.to_string()), Some(LowTrust::Monitored), i as i64);
        }
        assert_eq!(m.len(), KEEP);
        assert!(!m.contains_key("0"));
    }
}
