//! V114-07 Shield Mode per channel: the one place its state lives. The mod feeds
//! (`channel.shield_mode.begin/end`), our own turn on/off (`/shield`, the mod view and the
//! stream manager, all through `run::command`) and a Helix read when a view first asks keep
//! it. The UI hears every change on `mod:shield`; the GIF gate (1.43) reads it too.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use cyex_moderation::command::ModCommand;
use cyex_twitch::helix::moderation as hm;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use super::http;

const READ: &str = "moderator:read:shield_mode";

/// A channel's Shield Mode, as far as the deck knows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Shield {
    pub channel_id: String,
    pub on: bool,
    /// Who turned it on, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub by: Option<String>,
}

/// V114-07 How long a view trusts what is kept before it reads Helix again (a feed that
/// dropped, or a channel we stopped watching, can't say it ended).
const FRESH: Duration = Duration::from_secs(300);

/// What is kept for a channel and when it was last confirmed.
#[derive(Default)]
pub struct ShieldState(Mutex<HashMap<String, (Shield, Instant)>>);

pub fn init(app: &AppHandle) {
    app.manage(ShieldState::default());
}

fn known(app: &AppHandle, channel_id: &str) -> Option<Shield> {
    let s = app.try_state::<ShieldState>()?;
    let map = s.0.lock().unwrap_or_else(|p| p.into_inner());
    map.get(channel_id).map(|(sh, _)| sh.clone())
}

/// [`known`] only while it was confirmed within [`FRESH`].
fn known_fresh(app: &AppHandle, channel_id: &str) -> Option<Shield> {
    let s = app.try_state::<ShieldState>()?;
    let map = s.0.lock().unwrap_or_else(|p| p.into_inner());
    map.get(channel_id).filter(|(_, at)| is_fresh(*at, Instant::now())).map(|(sh, _)| sh.clone())
}

fn is_fresh(at: Instant, now: Instant) -> bool {
    now.saturating_duration_since(at) < FRESH
}

/// 1.43 Whether the channel is in Shield Mode (unknown counts as off).
pub fn is_on(app: &AppHandle, channel_id: &str) -> bool {
    known(app, channel_id).is_some_and(|s| s.on)
}

/// Shield Mode went on or off (a feed, our own change or a read): kept, and the UI told
/// when it changed.
pub fn changed(app: &AppHandle, channel_id: &str, on: bool, by: Option<String>) {
    let Some(s) = app.try_state::<ShieldState>() else { return };
    let next = Shield { channel_id: channel_id.to_owned(), on, by: by.filter(|b| on && !b.is_empty()) };
    let told = {
        let mut map = s.0.lock().unwrap_or_else(|p| p.into_inner());
        let merged = merge(map.get(channel_id).map(|(sh, _)| sh.clone()), next);
        match &merged {
            Some(m) => {
                map.insert(channel_id.to_owned(), (m.clone(), Instant::now()));
            }
            // Unchanged, but confirmed again.
            None => {
                if let Some(e) = map.get_mut(channel_id) {
                    e.1 = Instant::now();
                }
            }
        }
        merged
    };
    if let Some(sh) = told {
        let _ = app.emit("mod:shield", sh);
    }
}

/// What to keep and tell after `next` arrives over `old`: `None` when nothing changed. A
/// repeat without a name keeps the name already known.
fn merge(old: Option<Shield>, mut next: Shield) -> Option<Shield> {
    if let Some(o) = old {
        if next.on && next.by.is_none() && o.on {
            next.by = o.by.clone();
        }
        if o == next {
            return None;
        }
    }
    Some(next)
}

/// The channel's Shield Mode for a view: what's known and fresh, else read over Helix. `None`:
/// unknown (no Twitch sign-in with the read scope, or Twitch said no).
pub async fn read(app: &AppHandle, account: &str, login: &str) -> Result<Option<Shield>, String> {
    let actor = super::actor(app, account, login)?;
    if let Some(s) = known_fresh(app, &actor.channel_id) {
        return Ok(Some(s));
    }
    let Some(h) = actor.helix_scoped(app, READ) else { return Ok(known(app, &actor.channel_id)) };
    let Ok(st) = hm::shield(&http(app), h, actor.room()).await else { return Ok(known(app, &actor.channel_id)) };
    let by = if st.moderator_name.is_empty() { st.moderator_login } else { st.moderator_name };
    changed(app, &actor.channel_id, st.is_active, Some(by));
    Ok(known(app, &actor.channel_id))
}

/// Turns it on or off, the way `/shield` and `/shieldoff` do (Helix, else the GQL twin).
pub async fn set(app: &AppHandle, account: &str, login: &str, on: bool) -> Result<(), String> {
    super::run::command(app, account, login, ModCommand::Shield(on)).await.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(on: bool, by: Option<&str>) -> Shield {
        Shield { channel_id: "1".into(), on, by: by.map(str::to_owned) }
    }

    #[test]
    fn v114_07_a_kept_state_goes_stale_after_five_minutes() {
        let t0 = Instant::now();
        assert!(is_fresh(t0, t0 + Duration::from_secs(299)));
        assert!(!is_fresh(t0, t0 + Duration::from_secs(300)));
        assert!(is_fresh(t0 + Duration::from_secs(5), t0), "a clock that stepped back isn't stale");
    }

    #[test]
    fn v114_07_only_changes_are_told() {
        assert_eq!(merge(None, sh(false, None)), Some(sh(false, None)), "the first read is news");
        assert_eq!(merge(Some(sh(true, Some("M"))), sh(true, None)), None, "a repeat without a name keeps it");
        assert_eq!(merge(Some(sh(true, None)), sh(true, Some("M"))), Some(sh(true, Some("M"))), "a name fills in");
        assert_eq!(merge(Some(sh(true, Some("M"))), sh(false, None)), Some(sh(false, None)));
        assert_eq!(merge(Some(sh(false, None)), sh(false, None)), None);
    }
}
