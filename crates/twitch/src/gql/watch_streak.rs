//! V114-06 The account's watch streak in one channel, for the Bits menu: the count, the next
//! threshold it can share at, the share status, a suspended streak's deadline, whether the
//! channel is live (and since when), and the account's channels that still need progress this
//! stream. Selection from twitch.tv's bundle (`RewardList`, `watchStreakMilestoneFragment`,
//! `CheckoutWatchStreaks`), validated signed out 2026/12/11 (answers null); signed-in values
//! never seen, so every field is optional.
//! - `watchStreakMilestone.value` is a string; `watchStreakThreshold` the next shareable count.
//! - `batchGetWatchStreaks(filter: NEEDS_PROGRESS)` is account-wide (no channel argument).

use serde_json::{Value, json};

use super::{Auth, query_partial};
use crate::{Http, Result};

const READ: &str = "query($login: String!) { user(login: $login) { channel { id self { \
    watchStreakMilestone(shouldIncludeAllSuspendedStreaks: false) { \
    watchStreakMilestone { id value category achievementTimestamp shareStatus } \
    watchStreakThreshold state expiresAt } } } stream { id createdAt } } \
    batchGetWatchStreaks(filter: NEEDS_PROGRESS) { channel { id } value } }";

/// One read. `None` where Twitch said nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StreakRead {
    pub channel_id: Option<String>,
    pub milestone_id: Option<String>,
    /// Streams in a row.
    pub value: Option<u32>,
    pub threshold: Option<u32>,
    /// `CAN_SHARE`, `SHARED`, ...
    pub share_status: Option<String>,
    /// `ACTIVE`, `NONE`, `SUSPENDED`.
    pub state: Option<String>,
    /// A suspended streak's deadline (RFC 3339).
    pub expires_at: Option<String>,
    pub achieved_at: Option<String>,
    /// The live stream's start (RFC 3339); `None` offline or unknown.
    pub stream_started: Option<String>,
    pub live: bool,
    /// Channel ids that still need progress this stream; `None` when the list didn't come.
    pub needs_progress: Option<Vec<String>>,
}

pub async fn read(http: &Http, auth: Auth<'_>, login: &str) -> Result<StreakRead> {
    let data: Value = query_partial(http, auth, READ, json!({ "login": login }), |d: &Value| !d["user"].is_null()).await?;
    Ok(parse(&data))
}

fn text(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

/// A count sent as a string or a number.
fn count(v: &Value) -> Option<u32> {
    match v {
        Value::String(s) => s.trim().parse().ok(),
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        _ => None,
    }
}

pub(crate) fn parse(data: &Value) -> StreakRead {
    let user = &data["user"];
    let w = &user["channel"]["self"]["watchStreakMilestone"];
    let m = &w["watchStreakMilestone"];
    let stream = &user["stream"];
    let needs_progress = data["batchGetWatchStreaks"]
        .as_array()
        .map(|all| all.iter().filter_map(|s| text(&s["channel"]["id"])).collect());
    StreakRead {
        channel_id: text(&user["channel"]["id"]),
        milestone_id: text(&m["id"]),
        value: count(&m["value"]),
        threshold: count(&w["watchStreakThreshold"]).filter(|t| *t > 0),
        share_status: text(&m["shareStatus"]),
        state: text(&w["state"]),
        expires_at: text(&w["expiresAt"]),
        achieved_at: text(&m["achievementTimestamp"]),
        stream_started: text(&stream["createdAt"]),
        live: stream.is_object() && !stream["id"].is_null(),
        needs_progress,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_signed_in_answer() {
        let d = json!({
            "user": {
                "channel": { "id": "9", "self": { "watchStreakMilestone": {
                    "watchStreakMilestone": { "id": "w1", "value": "7", "category": "WATCH_STREAK",
                        "achievementTimestamp": "2026-12-10T18:00:00Z", "shareStatus": "CAN_NOT_SHARE" },
                    "watchStreakThreshold": 10, "watchStreakCopoBonus": 450, "state": "ACTIVE", "expiresAt": null
                } } },
                "stream": { "id": "s1", "createdAt": "2026-12-11T17:00:00Z" }
            },
            "batchGetWatchStreaks": [ { "channel": { "id": "9" }, "value": "7" }, { "channel": null }, { "channel": { "id": "4" } } ]
        });
        let r = parse(&d);
        assert_eq!(r.channel_id.as_deref(), Some("9"));
        assert_eq!((r.value, r.threshold), (Some(7), Some(10)));
        assert_eq!(r.share_status.as_deref(), Some("CAN_NOT_SHARE"));
        assert_eq!(r.state.as_deref(), Some("ACTIVE"));
        assert_eq!(r.expires_at, None);
        assert!(r.live);
        assert_eq!(r.stream_started.as_deref(), Some("2026-12-11T17:00:00Z"));
        assert_eq!(r.needs_progress, Some(vec!["9".to_owned(), "4".to_owned()]));
    }

    #[test]
    fn counts_as_numbers_or_junk() {
        let d = json!({ "user": { "channel": { "self": { "watchStreakMilestone": {
            "watchStreakMilestone": { "value": 5 }, "watchStreakThreshold": 0, "state": "SUSPENDED",
            "expiresAt": "2026-12-12T10:00:00Z" } } }, "stream": null } });
        let r = parse(&d);
        assert_eq!((r.value, r.threshold), (Some(5), None));
        assert_eq!(r.expires_at.as_deref(), Some("2026-12-12T10:00:00Z"));
        assert!(!r.live);
        assert_eq!(r.needs_progress, None);
        let junk = parse(&json!({ "user": { "channel": { "self": { "watchStreakMilestone": {
            "watchStreakMilestone": { "value": "lots" } } } } } }));
        assert_eq!(junk.value, None);
    }

    #[test]
    fn signed_out_reads_empty() {
        // The live anonymous answer (2026/12/11).
        let d = json!({ "user": { "channel": { "id": "12826", "self": { "watchStreakMilestone": null } }, "stream": null },
            "batchGetWatchStreaks": null });
        let r = parse(&d);
        assert_eq!(r.channel_id.as_deref(), Some("12826"));
        assert_eq!((r.value, r.threshold, r.live, r.needs_progress), (None, None, false, None));
        assert_eq!(parse(&json!({})), StreakRead::default());
    }
}
