//! V114-06 The watch streak as the Bits menu shows it: the count, how many streams to the next
//! one the account can share, whether it's shareable or shared, a suspended streak's deadline,
//! and whether this stream's step is earned (`None` when the app can't tell).
//! Earned: no field says it. A "reached" event after the stream started means earned; else
//! the account-wide `NEEDS_PROGRESS` list: the live channel listed means not yet, missing with
//! a streak means earned. Offline: neither.

use std::time::Instant;

use cyex_twitch::gql::watch_streak::{self, StreakRead};
use serde::Serialize;
use tauri::AppHandle;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use ts_rs::TS;

use super::{STREAK_AGE, STREAK_KEPT, StreakBook, call, failed, make_room, streaks};

/// twitch.tv's threshold when Twitch sends none.
const FALLBACK_THRESHOLD: u32 = 3;

/// V114-06 The account's watch streak in one channel, as the Bits menu shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StreakStatus {
    /// Streams in a row; 0 with no streak.
    pub value: u32,
    /// The next count the account can share at.
    pub threshold: u32,
    /// Streams left to it.
    pub left: u32,
    /// Twitch lets the account share this count now.
    pub shareable: bool,
    /// This count is shared already.
    pub shared: bool,
    /// `ACTIVE`, `NONE`, `SUSPENDED` ('' unknown).
    pub state: String,
    /// A suspended streak's deadline (RFC 3339).
    pub expires_at: Option<String>,
    /// This stream's step is earned; `None` offline or unknown.
    pub earned: Option<bool>,
    pub live: bool,
    pub channel_id: Option<String>,
    pub milestone_id: Option<String>,
}

impl StreakBook {
    fn status_read(&self, key: &(String, String), now: Instant) -> Option<StreakRead> {
        self.status.get(key).filter(|(at, _)| now.duration_since(*at) < STREAK_AGE).map(|(_, r)| r.clone())
    }

    fn put_status(&mut self, key: (String, String), read: StreakRead, now: Instant, generation: u64) {
        if self.generation(&key.0) != generation {
            return;
        }
        self.status.retain(|_, (at, _)| now.duration_since(*at) < STREAK_AGE);
        if !self.status.contains_key(&key) {
            make_room(&mut self.status, STREAK_KEPT, |(at, _)| *at);
        }
        self.status.insert(key, (now, read));
    }

    /// When the last "reached" event for this channel came.
    fn reached_at(&self, account: &str, channel_id: &str) -> Option<Instant> {
        self.seen.get(&(account.to_owned(), channel_id.to_owned()))?.reached.map(|(_, at)| at)
    }
}

pub async fn status(app: &AppHandle, account: &str, login: &str) -> Result<StreakStatus, String> {
    let key = (account.to_owned(), login.to_ascii_lowercase());
    let (cached, generation) = {
        let book = streaks();
        (book.status_read(&key, Instant::now()), book.generation(account))
    };
    let read = match cached {
        Some(r) => r,
        None => {
            let c = call(app, account)?;
            let r = watch_streak::read(&c.http, c.auth(), login).await.map_err(failed)?;
            streaks().put_status(key, r.clone(), Instant::now(), generation);
            r
        }
    };
    let reached = read.channel_id.as_deref().and_then(|c| streaks().reached_at(account, c));
    let since = reached.map(|at| OffsetDateTime::now_utc() - Instant::now().saturating_duration_since(at));
    let out = build(&read, since);
    #[cfg(feature = "mocks")]
    let out = super::streak_mock::status(app, login, out);
    Ok(out)
}

/// The status from a read and the time of the last "reached" event, when the app saw one.
fn build(r: &StreakRead, reached: Option<OffsetDateTime>) -> StreakStatus {
    let value = r.value.unwrap_or(0);
    let threshold = r.threshold.unwrap_or(FALLBACK_THRESHOLD);
    let status = r.share_status.as_deref().unwrap_or_default();
    let at_threshold = value > 0 && value == threshold;
    StreakStatus {
        value,
        threshold,
        left: threshold.saturating_sub(value),
        shareable: at_threshold && status == "CAN_SHARE",
        shared: value > 0 && status == "SHARED",
        state: r.state.clone().unwrap_or_default(),
        expires_at: r.expires_at.clone(),
        earned: earned(r, value, reached),
        live: r.live,
        channel_id: r.channel_id.clone(),
        milestone_id: r.milestone_id.clone(),
    }
}

fn earned(r: &StreakRead, value: u32, reached: Option<OffsetDateTime>) -> Option<bool> {
    if !r.live {
        return None;
    }
    let started = r.stream_started.as_deref().and_then(|s| OffsetDateTime::parse(s, &Rfc3339).ok());
    if let (Some(at), Some(start)) = (reached, started)
        && at >= start
    {
        return Some(true);
    }
    let channel = r.channel_id.as_deref()?;
    let list = r.needs_progress.as_ref()?;
    if list.iter().any(|c| c == channel) {
        Some(false)
    } else if value > 0 {
        Some(true)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    fn live(value: u32, threshold: Option<u32>, share: &str, needs: Option<&[&str]>) -> StreakRead {
        StreakRead {
            channel_id: Some("9".into()),
            milestone_id: Some("w".into()),
            value: Some(value),
            threshold,
            share_status: Some(share.into()),
            state: Some("ACTIVE".into()),
            stream_started: Some("2026-12-11T17:00:00Z".into()),
            live: true,
            needs_progress: needs.map(|n| n.iter().map(|s| (*s).to_owned()).collect()),
            ..StreakRead::default()
        }
    }

    #[test]
    fn counts_to_the_next_threshold() {
        let s = build(&live(7, Some(10), "CAN_NOT_SHARE", None), None);
        assert_eq!((s.value, s.threshold, s.left, s.shareable, s.shared), (7, 10, 3, false, false));
        let s = build(&live(5, Some(5), "CAN_SHARE", None), None);
        assert_eq!((s.left, s.shareable), (0, true));
        let s = build(&live(5, Some(5), "SHARED", None), None);
        assert_eq!((s.shareable, s.shared), (false, true));
        // No threshold: twitch.tv's 3. Above it (a stale threshold): none left, not shareable.
        assert_eq!(build(&live(1, None, "", None), None).left, 2);
        let s = build(&live(12, Some(10), "CAN_SHARE", None), None);
        assert_eq!((s.left, s.shareable), (0, false));
        // Nothing at all.
        let s = build(&StreakRead::default(), None);
        assert_eq!((s.value, s.left, s.shareable, s.shared, s.earned), (0, 3, false, false, None));
    }

    #[test]
    fn earned_only_when_the_app_can_tell() {
        let e = |r: StreakRead, at| build(&r, at).earned;
        // The list: listed = not yet, missing with a streak = earned.
        assert_eq!(e(live(4, Some(5), "", Some(&["9", "3"])), None), Some(false));
        assert_eq!(e(live(4, Some(5), "", Some(&["3"])), None), Some(true));
        // No streak and not listed, or no list: unknown.
        assert_eq!(e(live(0, Some(3), "", Some(&[])), None), None);
        assert_eq!(e(live(4, Some(5), "", None), None), None);
        // A reached event after the start wins; one from before doesn't.
        assert_eq!(e(live(4, Some(5), "", Some(&["9"])), Some(datetime!(2026-12-11 18:00 UTC))), Some(true));
        assert_eq!(e(live(4, Some(5), "", Some(&["9"])), Some(datetime!(2026-12-10 18:00 UTC))), Some(false));
        // Offline: neither.
        let off = StreakRead { live: false, ..live(4, Some(5), "", Some(&["9"])) };
        assert_eq!(e(off, Some(datetime!(2026-12-11 18:00 UTC))), None);
    }

    #[test]
    fn status_reads_kept_and_dropped_with_the_channel() {
        let mut b = StreakBook::default();
        let t = Instant::now();
        let key = ("1".to_owned(), "chan".to_owned());
        b.put_status(key.clone(), live(4, Some(5), "", None), t, 0);
        assert!(b.status_read(&key, t).is_some());
        assert_eq!(b.status_read(&key, t + STREAK_AGE), None);
        b.reached("1", "9", Some(5), t);
        assert_eq!(b.status_read(&key, t), None);
        assert_eq!(b.reached_at("1", "9"), Some(t));
        // A read from before the event isn't kept.
        b.put_status(key.clone(), live(4, Some(5), "", None), t, 0);
        assert_eq!(b.status_read(&key, t), None);
    }
}
