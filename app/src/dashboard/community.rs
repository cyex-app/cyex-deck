//! V114-21 Subscribers (`channel:read:subscriptions`) and the Bits leaderboard (`bits:read`).

use cyex_twitch::helix::bits::{self, Leader, Period};
use cyex_twitch::helix::subscribers::{self, SubPage};
use tauri::AppHandle;

use super::{fail, now_rfc3339, own};

const SUBS: &str = "channel:read:subscriptions";
const BITS: &str = "bits:read";
/// The most Twitch ranks in one answer.
const TOP: u8 = 100;

/// A page of subscribers after `cursor`.
pub async fn subs(app: &AppHandle, account: Option<&str>, cursor: Option<&str>) -> Result<SubPage, String> {
    let o = own(app, account, Some(SUBS))?;
    subscribers::subscribers(&o.http, o.auth(), &o.id, cursor).await.map_err(|e| fail(&e))
}

/// The top 100 cheerers of `period`.
pub async fn leaders(app: &AppHandle, account: Option<&str>, period: Period) -> Result<Vec<Leader>, String> {
    let o = own(app, account, Some(BITS))?;
    bits::leaderboard(&o.http, o.auth(), period, &now_rfc3339(), TOP).await.map_err(|e| fail(&e))
}
