//! V114-11 The mod view's banned users: the channel's bans and timeouts a page at a time
//! (Helix Get Banned Users, `moderation:read` or `moderator:manage:banned_users`), and one
//! person looked up by name. Unbanning goes through `/unban` like the usercard. No GQL read
//! is known, so a GQL-only account is told it needs the Twitch sign-in.

use cyex_twitch::helix::moderation::{self as hm, BannedUser};
use serde::Serialize;
use tauri::AppHandle;
use ts_rs::TS;

use super::{Actor, codes, http};

const SCOPES: [&str; 2] = ["moderation:read", "moderator:manage:banned_users"];

/// One page of bans, newest first, and where the next starts.
#[derive(Clone, Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BannedPage {
    pub users: Vec<BannedUser>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub next: Option<String>,
}

fn err(e: cyex_twitch::Error) -> String {
    match &e {
        cyex_twitch::Error::Api { status, message } => codes::helix(*status, message),
        _ => e.to_string(),
    }
}

fn auth<'a>(app: &AppHandle, actor: &'a Actor) -> Result<cyex_twitch::helix::Auth<'a>, String> {
    SCOPES
        .iter()
        .find_map(|s| actor.helix_scoped(app, s))
        .ok_or_else(|| crate::needs::NEEDS_HELIX.to_owned())
}

pub async fn page(app: &AppHandle, account: &str, login: &str, after: Option<&str>) -> Result<BannedPage, String> {
    let actor = super::actor(app, account, login)?;
    let h = auth(app, &actor)?;
    let (users, next) = hm::banned(&http(app), h, &actor.channel_id, after, None).await.map_err(err)?;
    Ok(BannedPage { users, next })
}

/// One person's ban or timeout, by login; `None` when they aren't banned (or don't exist).
pub async fn find(app: &AppHandle, account: &str, login: &str, who: &str) -> Result<Option<BannedUser>, String> {
    let actor = super::actor(app, account, login)?;
    let h = auth(app, &actor)?;
    let who = who.trim().trim_start_matches('@');
    let Some(user) = cyex_twitch::gql::profile(&http(app), Some(who), None).await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let (users, _) = hm::banned(&http(app), h, &actor.channel_id, None, Some(&user.id)).await.map_err(err)?;
    Ok(users.into_iter().next())
}
