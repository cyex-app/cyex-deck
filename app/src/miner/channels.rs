//! The miner's channels (1.31, W3): the two picked first (1.44), then your list or your
//! follows. Looked up once a minute (and when Hermes says a stream went up) for who's
//! live; each live one's points context is read on going live and every 30 minutes.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use cyex_miner::slots::SETTLE_MS;
use cyex_settings::schema::{MineSource, Miner as MinerSettings};
use cyex_twitch::gql::miner::{self as gm, MinerChannel};
use cyex_twitch::hermes::Kind;
use tauri::{AppHandle, Manager};

use super::log::{self, LogKind};
use super::{Chan, Miner, gql_auth, http, lock, now_ms};

const CONTEXT_AGE: i64 = 30 * 60_000;
const DROPS_AGE: i64 = 15 * 60_000;
/// V110-F85 Points contexts read in one refresh (the oldest first); the rest wait for the next.
const CONTEXTS_PER_REFRESH: usize = 10;
/// V110-F85 A channel whose context read failed or came back empty is asked again after this.
const CONTEXT_RETRY: i64 = 5 * 60_000;

/// V110-F85 What a context read that failed (or found nothing) leaves behind: the `context_at`
/// to store, so `now - context_at >= CONTEXT_AGE` holds only [`CONTEXT_RETRY`] later.
fn context_retry_stamp(now: i64) -> i64 {
    now - CONTEXT_AGE + CONTEXT_RETRY
}

/// V110-F85 Oldest reads first, at most [`CONTEXTS_PER_REFRESH`], so no channel starves.
fn context_batch<T>(mut due: Vec<(i64, T)>) -> Vec<T> {
    due.sort_by_key(|d| d.0);
    due.into_iter().take(CONTEXTS_PER_REFRESH).map(|d| d.1).collect()
}
/// Drops are looked up for the first few live channels only.
const DROPS_CHECKED: usize = 20;
const FOLLOWS_AGE: Duration = Duration::from_secs(15 * 60);
const USER_KINDS: [Kind; 2] = [Kind::UserPoints, Kind::UserPredictions];

/// V110-F54 The least time between two refreshes that a wake starts.
const MIN_GAP: Duration = Duration::from_secs(5);

/// How much of [`MIN_GAP`] is left `since` a refresh began.
fn gap_left(since: Duration) -> Duration {
    MIN_GAP.saturating_sub(since)
}

/// (id, login, name)
type Named = (String, String, String);

#[derive(Default)]
struct Follows {
    account: String,
    at: Option<Instant>,
    list: Vec<Named>,
}

pub fn spawn(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let wake = app.state::<Miner>().wake.clone();
        let mut follows = Follows::default();
        loop {
            let started = Instant::now();
            refresh(&app, &mut follows).await;
            // V110-U68 Hidden with nothing to earn: every 5 minutes (Hermes wakes it sooner).
            let poll = super::idle::cadence(&app).poll;
            tokio::select! {
                () = tokio::time::sleep(poll) => {}
                () = wake.notified() => {
                    // V110-F54 Settings and tab changes come in bursts: wakes inside the gap run once, after it.
                    tokio::time::sleep(gap_left(started.elapsed())).await;
                }
            }
        }
    });
}

async fn refresh(app: &AppHandle, follows: &mut Follows) {
    let s = super::settings(app);
    let picked = if s.enabled {
        pick_account(app, &s)
    } else {
        Err(String::new())
    };
    let account = picked.as_ref().ok().cloned();
    set_account(app, account.clone(), picked.err().filter(|e| !e.is_empty()));

    if s.source == MineSource::Follows {
        match &account {
            Some(a) => load_follows(app, a, follows).await,
            None => follows.list.clear(),
        }
    }
    let mut wanted = wanted(&s, &follows.list);
    // V110-U68 Helper channels for badges come after the list.
    for h in super::badges::helper_channels(&lock(app)) {
        if !wanted.iter().any(|w| w.0 == h.0) {
            wanted.push(h);
        }
    }
    let Some(account) = account else {
        set_channels(app, &wanted, None);
        super::emit_status(app);
        return;
    };
    let ids: Vec<String> = wanted.iter().map(|w| w.0.clone()).collect();
    let found = match gm::streams(&http(app), &ids).await {
        Ok(found) => Some(found),
        Err(e) => {
            eprintln!("miner: live check failed: {e}");
            log::add(app, LogKind::Error, None, "Couldn’t refresh the channel list.");
            None
        }
    };
    set_channels(app, &wanted, found.as_deref());
    contexts(app, &account, &s).await;
    super::badges::prune(app, &s);
    // V110-U68 Hidden and idle, only picked badges are looked for (as with the campaigns).
    if !super::idle::idle(app) || !s.badges.picked.is_empty() {
        super::badges::find(app, &account, &s).await;
    }
    super::emit_status(app);
    super::tabs::sync_presence(app);
    super::idle::topics(app);
}

/// The account set in the miner if it has a GQL sign-in, else the default account, else
/// any account that has one.
fn pick_account(app: &AppHandle, s: &MinerSettings) -> Result<String, String> {
    let accounts = crate::auth::accounts(app);
    let has = |id: &str| crate::auth::gql_token(app, id).is_some();
    if let Some(id) = &s.account {
        if has(id) {
            return Ok(id.clone());
        }
        if accounts.list.iter().any(|a| a.user_id == *id) {
            return Err(crate::needs::NEEDS_GQL.to_owned());
        }
    }
    if let Some(id) = accounts.default_id.as_deref().filter(|id| has(id)) {
        return Ok(id.to_owned());
    }
    if let Some(a) = accounts.list.iter().find(|a| has(&a.user_id)) {
        return Ok(a.user_id.clone());
    }
    Err(if accounts.list.is_empty() {
        "Sign in to mine.".into()
    } else {
        crate::needs::NEEDS_GQL.into()
    })
}

fn set_account(app: &AppHandle, account: Option<String>, problem: Option<String>) {
    let old = {
        let mut st = lock(app);
        st.problem = problem;
        let old = std::mem::replace(&mut st.account, account.clone());
        if old != account {
            st.slots.clear();
            // V110-U68 Badge progress and helpers belong to the account.
            st.badges.clear();
            st.helpers.clear();
            st.helper_adds.clear();
            st.helper_tried.clear();
            st.focus = None;
            for c in &mut st.channels {
                c.balance = None;
                c.context_at = 0;
                c.drops_at = 0;
                c.token = None;
            }
        }
        old
    };
    if old == account {
        return;
    }
    for kind in USER_KINDS {
        if let Some(o) = &old {
            crate::hermes::remove_user(app, o, kind);
        }
        if let Some(a) = &account {
            crate::hermes::add_user(app, a, kind);
        }
    }
    super::watch::topics(app);
}

/// W3 The account's follows, A-Z, read again every 15 minutes.
async fn load_follows(app: &AppHandle, account: &str, f: &mut Follows) {
    let fresh = f.account == account && f.at.is_some_and(|t| t.elapsed() < FOLLOWS_AGE);
    if fresh {
        return;
    }
    match crate::browse::follows::follows(app, account, false).await {
        Ok(cards) => {
            let mut list: Vec<Named> = cards.into_iter().map(|c| (c.id, c.login, c.name)).collect();
            list.sort_by_key(|c| c.2.to_lowercase());
            *f = Follows {
                account: account.to_owned(),
                at: Some(Instant::now()),
                list,
            };
        }
        Err(e) => {
            eprintln!("miner: follows: {e}");
            log::add(app, LogKind::Error, None, "Couldn’t refresh the channel list.");
        }
    }
}

/// The two picked first, then the list or the follows (minus skipped ones).
fn wanted(s: &MinerSettings, follows: &[Named]) -> Vec<Named> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut push = |id: &str, login: &str, name: &str| {
        if seen.insert(id.to_owned()) {
            out.push((id.to_owned(), login.to_owned(), name.to_owned()));
        }
    };
    for c in &s.first {
        push(&c.id, &c.login, &c.name);
    }
    match s.source {
        MineSource::List => {
            for c in &s.channels {
                push(&c.id, &c.login, &c.name);
            }
        }
        MineSource::Follows => {
            let skip: HashSet<&str> = s.skip.iter().map(|c| c.id.as_str()).collect();
            for (id, login, name) in follows {
                if !skip.contains(id.as_str()) {
                    push(id, login, name);
                }
            }
        }
    }
    out
}

/// Puts the channels in order, keeping what's known about each. `found` is the live
/// check, when it worked.
fn set_channels(app: &AppHandle, wanted: &[Named], found: Option<&[MinerChannel]>) {
    let now = now_ms();
    let mut st = lock(app);
    let helper_of: std::collections::HashMap<String, String> = st
        .helpers
        .iter()
        .map(|h| (h.channel_id.clone(), h.campaign_id.clone()))
        .collect();
    let mut events: Vec<(String, &str)> = Vec::new();
    let mut old: Vec<Chan> = std::mem::take(&mut st.channels);
    let mut list = Vec::with_capacity(wanted.len());
    for (id, login, name) in wanted {
        let mut fresh = false;
        let mut c = match old.iter().position(|c| c.id == *id) {
            Some(i) => old.swap_remove(i),
            None => {
                fresh = true;
                Chan::new(id, login, name)
            }
        };
        c.helper_for = helper_of.get(id).cloned();
        let Some(found) = found else {
            if st.account.is_none() {
                c.stream = None;
                c.live_since = 0;
            }
            list.push(c);
            continue;
        };
        match found.iter().find(|f| f.id == *id) {
            Some(f) => {
                c.login = f.login.clone();
                c.name = f.name.clone();
                c.avatar = f.avatar.clone();
                match (&c.stream, &f.stream) {
                    (None, Some(s)) => {
                        if !fresh {
                            events.push((c.name.clone(), "Went live."));
                        }
                        c.streak.went_live();
                        c.streak_start = None;
                        c.live_since = live_since(&s.started_at, now);
                        c.context_at = 0;
                        // V110-U68 Its campaigns are read soon: it may earn a badge.
                        c.drops_at = 0;
                    }
                    (Some(_), None) => {
                        events.push((c.name.clone(), "Went offline."));
                        went_offline(&mut c, now);
                    }
                    (Some(a), Some(b)) if a.id != b.id => {
                        c.streak.went_live();
                        c.streak_start = None;
                        c.live_since = now;
                    }
                    _ => {}
                }
                c.stream = f.stream.clone();
            }
            None => {
                if c.stream.is_some() {
                    events.push((c.name.clone(), "Went offline."));
                    went_offline(&mut c, now);
                }
                c.stream = None;
            }
        }
        list.push(c);
    }
    st.channels = list;
    let live: HashSet<&str> = st
        .channels
        .iter()
        .filter(|c| c.stream.is_some())
        .map(|c| c.id.as_str())
        .collect();
    let slots: Vec<String> = st
        .slots
        .iter()
        .filter(|id| live.contains(id.as_str()))
        .cloned()
        .collect();
    st.slots = slots;
    drop(st);
    for (name, text) in events {
        log::add(app, LogKind::Channel, Some(&name), text);
    }
}

pub(super) fn went_offline(c: &mut Chan, now: i64) {
    c.streak.went_offline(now);
    c.live_since = 0;
    c.token = None;
    c.stream = None;
}

/// A stream that started a while ago counts right away; a new one after `SETTLE_MS`.
fn live_since(started_at: &str, now: i64) -> i64 {
    let started = time::OffsetDateTime::parse(started_at, &time::format_description::well_known::Rfc3339)
        .map(|t| (t.unix_timestamp_nanos() / 1_000_000) as i64)
        .unwrap_or(now);
    if now - started >= SETTLE_MS {
        now - SETTLE_MS
    } else {
        now
    }
}

/// Points contexts (balance, chest, multipliers, goals) of live channels that are new or
/// 30 minutes old, and drops of the first few.
async fn contexts(app: &AppHandle, account: &str, s: &MinerSettings) {
    let now = now_ms();
    // V110-U68 Campaigns are read for drops and for badges.
    let badges = super::badges::wanted_any(app, s);
    let (due, drops_due): (Vec<(String, String, bool)>, Vec<String>) = {
        let st = lock(app);
        let live = st.channels.iter().filter(|c| c.stream.is_some());
        let due = context_batch(
            live.clone()
                .filter(|c| now - c.context_at >= CONTEXT_AGE)
                .map(|c| (c.context_at, (c.id.clone(), c.login.clone(), c.helper_for.is_some())))
                .collect(),
        );
        let listed = live.clone().filter(|c| c.helper_for.is_none()).take(DROPS_CHECKED);
        let helpers = live.filter(|c| c.helper_for.is_some());
        let drops = listed
            .chain(helpers)
            .filter(|c| (s.claim_drops || badges) && now - c.drops_at >= DROPS_AGE)
            .map(|c| c.id.clone())
            .collect();
        (due, drops)
    };
    if due.is_empty() && drops_due.is_empty() {
        return;
    }
    let Some((token, client_id)) = crate::auth::gql_token(app, account) else {
        return;
    };
    let http = http(app);
    for (id, login, helper) in due {
        match gm::points_context(&http, gql_auth(&token, &client_id), &login).await {
            Ok(Some(ctx)) => {
                {
                    let mut st = lock(app);
                    if let Some(c) = st.channels.iter_mut().find(|c| c.id == id) {
                        c.balance = Some(ctx.balance);
                        c.multiplier = ctx.multiplier;
                        c.context_at = now;
                    }
                }
                // V114-35 After the lock: it writes a file.
                crate::chat::points_history::note(app, account, &id, ctx.balance);
                if let Some(claim) = &ctx.claim {
                    super::claims::bonus(app, account, &id, claim).await;
                }
                // V110-U68 No points toward a stranger's goals.
                if s.goals && !helper {
                    super::goals::contribute(app, account, &ctx).await;
                }
            }
            Ok(None) => stamp_context_retry(app, &id, now),
            Err(e) => {
                eprintln!("miner: points of {login}: {e}");
                stamp_context_retry(app, &id, now);
                // V110-F85 Twitch said slow down: the other channels wait for the next refresh.
                if e.is_rate_limited() {
                    break;
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    if drops_due.is_empty() {
        return;
    }
    // V110-U68 30 channels a request (`channels_campaigns`), the requests 400 ms apart.
    for chunk in drops_due.chunks(cyex_twitch::gql::drops::CHANNELS_BATCH) {
        let found = super::source::channels(app, &http, gql_auth(&token, &client_id), chunk).await;
        if let Err(e) = &found {
            eprintln!("miner: drop campaigns: {e}");
        }
        let found = found.unwrap_or_default();
        {
            let mut st = lock(app);
            let done = st.done_campaigns.clone();
            for c in st.channels.iter_mut().filter(|c| chunk.contains(&c.id)) {
                c.drops_at = now;
                if let Some((_, camps)) = found.iter().find(|f| f.0 == c.id) {
                    c.drops = has_drops_left(camps, &done);
                    c.campaigns = camps.clone();
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
}

/// V110-F85 Stamps a channel so its context isn't asked for again before [`CONTEXT_RETRY`].
fn stamp_context_retry(app: &AppHandle, id: &str, now: i64) {
    if let Some(c) = lock(app).channels.iter_mut().find(|c| c.id == id) {
        c.context_at = context_retry_stamp(now);
    }
}

/// V110-U68 A campaign running here that isn't fully claimed yet: the Drops rule means
/// drops still to earn.
fn has_drops_left(campaigns: &[String], done: &HashSet<String>) -> bool {
    campaigns.iter().any(|c| !done.contains(c))
}

/// Hermes said a mined stream went up: look now instead of within the minute.
pub fn nudge(app: &AppHandle) {
    // V110-U68 Wakes the parked loops too.
    super::idle::wake_all(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v110_f85_a_failed_context_read_waits_5_minutes_and_a_refresh_reads_a_few() {
        let now = 100 * 60_000;
        let stamp = context_retry_stamp(now);
        assert!(now + CONTEXT_RETRY - stamp >= CONTEXT_AGE);
        assert!(now + CONTEXT_RETRY - 1 - stamp < CONTEXT_AGE);
        // Not due a minute later, due after five.
        assert!(now + 60_000 - stamp < CONTEXT_AGE);
        let due: Vec<(i64, usize)> = (0..25).map(|n| (1_000 - n as i64, n)).collect();
        let batch = context_batch(due);
        assert_eq!(batch.len(), CONTEXTS_PER_REFRESH);
        // The oldest stamps (the highest n) come first.
        assert_eq!(batch[0], 24);
        assert!(context_batch(Vec::<(i64, u8)>::new()).is_empty());
    }

    #[test]
    fn v110_f54_wakes_wait_out_the_gap() {
        assert_eq!(gap_left(Duration::from_secs(1)), Duration::from_secs(4));
        assert_eq!(gap_left(Duration::from_secs(9)), Duration::ZERO);
    }
    use cyex_settings::schema::TabChannel;

    fn ch(id: &str) -> TabChannel {
        TabChannel {
            id: id.into(),
            login: format!("c{id}"),
            name: format!("C{id}"),
        }
    }

    #[test]
    fn first_ones_lead_and_skips_drop_out() {
        let s = MinerSettings {
            first: vec![ch("3")],
            channels: vec![ch("1"), ch("3"), ch("2")],
            skip: vec![ch("5")],
            ..MinerSettings::default()
        };
        let ids = |v: Vec<Named>| v.into_iter().map(|c| c.0).collect::<Vec<_>>();
        assert_eq!(ids(wanted(&s, &[])), ["3", "1", "2"]);
        let follows: Vec<Named> = ["4", "5"]
            .iter()
            .map(|i| (i.to_string(), String::new(), String::new()))
            .collect();
        let f = MinerSettings {
            source: MineSource::Follows,
            ..s
        };
        assert_eq!(ids(wanted(&f, &follows)), ["3", "4"]);
    }

    #[test]
    fn v110_u68_fully_claimed_campaigns_leave_no_drops() {
        let done: HashSet<String> = ["a".to_owned()].into();
        assert!(!has_drops_left(&["a".into()], &done));
        assert!(has_drops_left(&["a".into(), "b".into()], &done));
        assert!(!has_drops_left(&[], &done));
    }

    #[test]
    fn old_streams_count_at_once() {
        let now = 1_791_630_000_000;
        assert_eq!(live_since("2026-10-10T09:00:00Z", now), now - SETTLE_MS);
        assert_eq!(live_since("not a date", now), now);
    }
}
