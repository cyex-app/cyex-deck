//! V114-16..19 What the streamer touches while live, beyond title and category: the
//! info card's extras (labels, branded content), the Goals panel's reads, announcements
//! and shoutouts from the manager's bar, and the optional shoutout for an incoming raider.
//! Announce and shoutout go GQL first and Helix after, like the other manager actions, so
//! they work whether or not a chat is open.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use cyex_twitch::gql::dashboard as dash;
use cyex_twitch::helix::{self, channel, goals, modes};
use cyex_settings::Partition;
use cyex_settings::schema::StreamManager;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use super::{Call, either};
use crate::auth;
use crate::needs;
use crate::settings::Settings;

/// Scopes each read needs; a token without one is asked to sign in again (V111-47).
const BROADCAST: &str = "channel:manage:broadcast";
const GOALS: &str = "channel:read:goals";
const HYPE: &str = "channel:read:hype_train";
const CHARITY: &str = "channel:read:charity";

/// Twitch lets a channel give one shoutout every two minutes; a bit of slack on top.
const SHOUTOUT_GAP: Duration = Duration::from_secs(125);
/// A raid older than this when it reaches the feed (history, a reconnect) is not welcomed.
const RAID_FRESH_MS: i64 = 120_000;

/// V114-16 The labels and branded flag; `None` when the token can't read them.
pub async fn info_extras(app: &AppHandle) -> Result<Option<channel::Extras>, String> {
    let c = Call::new(app)?;
    let Some((token, client)) = auth::helix_scoped(app, &c.channel_id, BROADCAST) else { return Ok(None) };
    channel::extras(&c.http, auth::helix_auth(&token, &client), &c.channel_id)
        .await
        .map(Some)
        .map_err(super::helix_error)
}

/// V114-16 Sets labels and branded content (Helix only: Twitch's dashboard does the same).
pub async fn set_extras(app: &AppHandle, edit: &channel::Edit) -> Result<(), String> {
    let c = Call::new(app)?;
    let Some((token, client)) = auth::helix_scoped(app, &c.channel_id, BROADCAST) else {
        return Err(needs::NEEDS_HELIX.into());
    };
    channel::set_info(&c.http, auth::helix_auth(&token, &client), &c.channel_id, edit)
        .await
        .map_err(super::helix_error)
}

/// V114-18 The Goals panel's rows. Each part is read when its scope is there; the ones that
/// aren't are named in `missing` (`goals`, `hype`, `charity`).
#[derive(Clone, Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "SmGoals")]
pub struct Overview {
    pub goals: Vec<goals::Goal>,
    pub hype: Option<goals::HypeStatus>,
    pub charity: Option<goals::Charity>,
    pub missing: Vec<String>,
}

pub async fn overview(app: &AppHandle) -> Result<Overview, String> {
    let c = Call::new(app)?;
    let id = c.channel_id.clone();
    let scoped = |scope: &str| auth::helix_scoped(app, &id, scope);
    let (g, h, ch) = (scoped(GOALS), scoped(HYPE), scoped(CHARITY));
    let mut out = Overview::default();
    for (name, has) in [("goals", g.is_some()), ("hype", h.is_some()), ("charity", ch.is_some())] {
        if !has {
            out.missing.push(name.into());
        }
    }
    fn at(t: &Option<(String, String)>) -> Option<helix::Auth<'_>> {
        t.as_ref().map(|(t, c)| auth::helix_auth(t, c))
    }
    let (goals_r, hype_r, charity_r) = tokio::join!(
        async { Some(goals::goals(&c.http, at(&g)?, &id).await) },
        async { Some(goals::hype_train(&c.http, at(&h)?, &id).await) },
        async { Some(goals::charity(&c.http, at(&ch)?, &id).await) },
    );
    let mut errors = Vec::new();
    let mut tried = 0;
    if let Some(r) = goals_r {
        tried += 1;
        match r {
            Ok(v) => out.goals = v,
            Err(e) => errors.push(e),
        }
    }
    if let Some(r) = hype_r {
        tried += 1;
        match r {
            Ok(v) => out.hype = Some(v),
            Err(e) => errors.push(e),
        }
    }
    if let Some(r) = charity_r {
        tried += 1;
        match r {
            Ok(v) => out.charity = v,
            Err(e) => errors.push(e),
        }
    }
    // Part of it failing (a channel that isn't an affiliate) just shows less; all of it, not.
    if tried > 0 && errors.len() == tried {
        return Err(super::helix_error(errors.swap_remove(0)));
    }
    Ok(out)
}

/// V114-19 Posts an announcement on your channel in `color` (`primary`, `blue`, …).
pub async fn announce(app: &AppHandle, color: String, text: String) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Type the announcement.".into());
    }
    if text.chars().count() > 500 {
        return Err("An announcement can be 500 characters at most.".into());
    }
    let color = if modes::ANNOUNCE_COLORS.contains(&color.as_str()) { color } else { "primary".into() };
    let (color, text) = (color.as_str(), text);
    either(
        app,
        async |c: &Call| dash::commands::announce(&c.http, c.gql(), &c.channel_id, text, color).await,
        async |c: &Call| modes::announce(&c.http, c.helix(), c.room(), text, color).await,
    )
    .await
}

/// V114-19 Gives `login` a shoutout from your channel.
pub async fn shoutout(app: &AppHandle, login: String) -> Result<(), String> {
    let who = login.trim().trim_start_matches('@').to_ascii_lowercase();
    if who.is_empty() {
        return Err("Type a channel name.".into());
    }
    let mine = super::manager(app).map(|m| m.login).ok_or("Sign in for your channel first.")?;
    let to = super::actions::user_id(app, &who).await?;
    let (mine, who) = (mine.as_str(), who.as_str());
    either(
        app,
        async |c: &Call| dash::commands::shoutout(&c.http, c.gql(), mine, mine, who).await,
        async |c: &Call| modes::shoutout(&c.http, c.helix(), c.room(), &to).await,
    )
    .await
}

/// When the last automatic shoutout was tried, and for whom.
static LAST_RAID_SO: Mutex<Option<(Instant, String)>> = Mutex::new(None);

/// V114-19 How long the same raider isn't tried again (Twitch lets one person be shouted out
/// once an hour); after that a new raid from them is tried afresh.
const SAME_RAIDER: Duration = Duration::from_secs(3600);

/// V114-19 Whether to try a shoutout for `login` now: not inside Twitch's gap since the last
/// attempt, and not for the same person within [`SAME_RAIDER`].
fn may_try(last: Option<&(Instant, String)>, now: Instant, login: &str) -> bool {
    last.is_none_or(|(at, who)| {
        let since = now.duration_since(*at);
        since >= SHOUTOUT_GAP && (since >= SAME_RAIDER || !who.eq_ignore_ascii_case(login))
    })
}

/// V114-19 A raid line reached the feed. With "Shout out raiders" on, the raider gets one
/// shoutout attempt; a refusal (cooldown, not live) is only logged.
pub fn on_raid(app: &AppHandle, login: Option<&str>, ts: i64) {
    let Some(login) = login.filter(|l| !l.is_empty()) else { return };
    if crate::chat::now_ms() - ts > RAID_FRESH_MS {
        return;
    }
    let sm: StreamManager = app.state::<Settings>().read(Partition::StreamManager);
    if !sm.shout_raiders {
        return;
    }
    {
        let mut last = LAST_RAID_SO.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        if !may_try(last.as_ref(), now, login) {
            return;
        }
        *last = Some((now, login.to_owned()));
    }
    let (app, login) = (app.clone(), login.to_owned());
    tauri::async_runtime::spawn(async move {
        if let Err(e) = shoutout(&app, login.clone()).await {
            eprintln!("stream manager: no shoutout for raider {login}: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v114_19_one_attempt_inside_twitchs_gap() {
        let t0 = Instant::now();
        assert!(may_try(None, t0, "a"));
        let last = (t0, "a".to_owned());
        assert!(!may_try(Some(&last), t0 + Duration::from_secs(30), "b"));
        assert!(!may_try(Some(&last), t0 + Duration::from_secs(300), "A"));
        assert!(may_try(Some(&last), t0 + Duration::from_secs(300), "b"));
        // The same raider a day later isn't refused for ever.
        assert!(may_try(Some(&last), t0 + Duration::from_secs(3600), "a"));
    }
}
