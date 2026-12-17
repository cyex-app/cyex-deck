//! The miner's channels (1.31, W3): starred ones not in the list (V114-47), then your list
//! or your follows. Looked up once a minute (and when Hermes says a stream went up) for who's
//! live; each live one's points context is read on going live and every 30 minutes.

use std::collections::{HashMap, HashSet};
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

    if s.uses_follows() {
        match &account {
            Some(a) => load_follows(app, a, follows).await,
            None => follows.list.clear(),
        }
    }
    let mut wanted = wanted(&s, &follows.list);
    // V110-U68 Helper channels for badges come after the list.
    for h in super::badges::helper_channels(&lock(app)) {
        if !wanted.iter().any(|w| w.named.0 == h.0) {
            wanted.push(Wanted { named: h, place: None });
        }
    }
    let Some(account) = account else {
        set_channels(app, &wanted, None);
        super::emit_status(app);
        return;
    };
    let ids: Vec<String> = wanted.iter().map(|w| w.named.0.clone()).collect();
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
    // V114-52 Who went live or offline changes whose predictions are followed.
    super::watch::topics(app);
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
    // V114-49 The new account's kept helpers, read before the lock (a file).
    let changed = lock(app).account != account;
    let kept = match (&account, changed) {
        (Some(a), true) => super::helpers::load(app, a),
        _ => Vec::new(),
    };
    let mut bets_cleared = false;
    let old = {
        let mut st = lock(app);
        st.problem = problem;
        let old = std::mem::replace(&mut st.account, account.clone());
        if old != account {
            st.slots.clear();
            // V110-U68 Badge progress and helpers belong to the account.
            st.badges.clear();
            st.badges_loaded = false;
            st.helpers = kept;
            st.helper_adds.clear();
            st.helper_tried.clear();
            st.focus = None;
            st.streak_break = false;
            st.break_since = None;
            st.break_spent.clear();
            // V114-51/52 A new session.
            st.started_at = account.as_ref().map(|_| now_ms());
            st.recent_bets.clear();
            bets_cleared = true;
            for c in &mut st.channels {
                c.balance = None;
                c.context_at = 0;
                c.drops_at = 0;
                c.token = None;
                c.streak_count = None;
                c.session = Default::default();
            }
        }
        old
    };
    if old == account {
        return;
    }
    // V114-52 The view's list of bets goes with the old session.
    if bets_cleared {
        super::emit_bets(app);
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

/// A channel to mine and its place in the list (V114-50).
struct Wanted {
    named: Named,
    place: Option<u32>,
}

/// V114-47 Starred channels not in the list, then the list or the follows (minus skipped
/// ones). Starred channels in the list keep their place. V116-07 With `ListAndFollows`, the
/// list first, then the follows not in it; with `List`, no follow is ever wanted.
fn wanted(s: &MinerSettings, follows: &[Named]) -> Vec<Wanted> {
    let own = || {
        s.channels
            .iter()
            .map(|c| (c.id.clone(), c.login.clone(), c.name.clone()))
    };
    // A skip only leaves out a follow: a channel on your list is mined (adding one unskips it).
    let in_list: HashSet<&str> = match s.source {
        MineSource::ListAndFollows => s.channels.iter().map(|c| c.id.as_str()).collect(),
        MineSource::List | MineSource::Follows => HashSet::new(),
    };
    let skip: HashSet<&str> = match s.source {
        MineSource::List => HashSet::new(),
        MineSource::Follows | MineSource::ListAndFollows => s
            .skip
            .iter()
            .map(|c| c.id.as_str())
            .filter(|id| !in_list.contains(id))
            .collect(),
    };
    let follows = || follows.iter().filter(|f| !skip.contains(f.0.as_str())).cloned();
    let listed: Vec<Named> = match s.source {
        MineSource::List => own().collect(),
        MineSource::Follows => follows().collect(),
        MineSource::ListAndFollows => own().chain(follows()).collect(),
    };
    let ids: HashSet<&str> = listed.iter().map(|l| l.0.as_str()).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    // V114-47 A skipped follow isn't mined even when starred (the view hides it).
    for c in s.starred.iter().filter(|c| !ids.contains(c.id.as_str()) && !skip.contains(c.id.as_str())) {
        if seen.insert(c.id.clone()) {
            let named = (c.id.clone(), c.login.clone(), c.name.clone());
            out.push(Wanted { named, place: None });
        }
    }
    let mut place = 0;
    for named in listed {
        if seen.insert(named.0.clone()) {
            place += 1;
            out.push(Wanted { named, place: Some(place) });
        }
    }
    out
}

/// Puts the channels in order, keeping what's known about each. `found` is the live
/// check, when it worked.
fn set_channels(app: &AppHandle, wanted: &[Wanted], found: Option<&[MinerChannel]>) {
    let now = now_ms();
    let mut st = lock(app);
    let helper_of: HashMap<String, String> = st
        .helpers
        .iter()
        .map(|h| (h.channel_id.clone(), h.campaign_id.clone()))
        .collect();
    let old = std::mem::take(&mut st.channels);
    let (list, events) = merge(old, wanted, found, &helper_of, st.account.is_none(), now);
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

/// The new list in `wanted`'s order, each channel keeping what was known about it, and the
/// went live / went offline lines to log. V115-P3 Looked up by id in maps, so a long follow
/// list costs a pass, not a search per channel.
fn merge(
    old: Vec<Chan>,
    wanted: &[Wanted],
    found: Option<&[MinerChannel]>,
    helper_of: &HashMap<String, String>,
    signed_out: bool,
    now: i64,
) -> (Vec<Chan>, Vec<(String, &'static str)>) {
    let mut events: Vec<(String, &'static str)> = Vec::new();
    let mut old: HashMap<String, Chan> = old.into_iter().map(|c| (c.id.clone(), c)).collect();
    let mut found_by: HashMap<&str, &MinerChannel> = HashMap::new();
    for f in found.unwrap_or_default() {
        found_by.entry(f.id.as_str()).or_insert(f);
    }
    let mut list = Vec::with_capacity(wanted.len());
    for w in wanted {
        let (id, login, name) = &w.named;
        let mut fresh = false;
        let mut c = match old.remove(id) {
            Some(c) => c,
            None => {
                fresh = true;
                Chan::new(id, login, name)
            }
        };
        c.helper_for = helper_of.get(id).cloned();
        c.place = w.place;
        if found.is_none() {
            if signed_out {
                c.stream = None;
                c.live_since = 0;
            }
            list.push(c);
            continue;
        }
        match found_by.get(id.as_str()) {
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
    (list, events)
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
            .filter(|c| (s.any_drops() || badges) && now - c.drops_at >= DROPS_AGE)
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
                        c.session.note_balance(ctx.balance);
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
                // V114-50 The watch streak count, at the same pace.
                if !helper {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    streak_count(app, &http, &token, &client_id, &id, now).await;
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

/// V114-50 Reads Twitch's streak count for a listed channel along with its points context.
/// A failed read keeps what was known; a count that rose since the stream began confirms
/// the streak (as `watch::confirm_streak`).
async fn streak_count(app: &AppHandle, http: &cyex_twitch::Http, token: &str, client_id: &str, id: &str, now: i64) {
    let count = match gm::watch_streak(http, gql_auth(token, client_id), id).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("miner: streak count: {e}");
            return;
        }
    };
    let mut st = lock(app);
    let Some(c) = st.channels.iter_mut().find(|c| c.id == id) else {
        return;
    };
    c.streak_count = count;
    c.streak_checked_at = now;
    let (start, earned) = super::watch::streak_step(c.streak_start, count, c.streak.watched_secs <= 2 * 60);
    c.streak_start = start;
    if earned {
        c.streak.earned();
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
    use cyex_twitch::gql::miner::MinerStream;

    fn want(id: &str, place: u32) -> Wanted {
        Wanted {
            named: (id.into(), id.into(), id.into()),
            place: Some(place),
        }
    }

    fn seen(id: &str, live: Option<&str>) -> MinerChannel {
        MinerChannel {
            id: id.into(),
            login: id.into(),
            name: id.to_uppercase(),
            avatar: None,
            stream: live.map(|s| MinerStream {
                id: s.into(),
                started_at: String::new(),
                game: None,
                title: String::new(),
                viewers: 1,
            }),
        }
    }

    #[test]
    fn v115_p3_merge_keeps_each_channel_by_id_in_the_new_order() {
        let mut kept = Chan::new("b", "b", "B");
        kept.balance = Some(500);
        kept.stream = seen("b", Some("s1")).stream;
        let old = vec![Chan::new("a", "a", "A"), kept, Chan::new("gone", "gone", "GONE")];
        let wanted = [want("c", 1), want("b", 2), want("a", 3)];
        let found = [seen("a", Some("s2")), seen("b", None), seen("a", None), seen("c", None)];
        let helpers = HashMap::from([("c".to_owned(), "camp".to_owned())]);
        let (list, events) = merge(old, &wanted, Some(&found), &helpers, false, 1_000);
        let ids: Vec<&str> = list.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["c", "b", "a"]);
        // What was known stays; the first answer per id counts.
        assert_eq!(list[1].balance, Some(500));
        assert!(list[1].stream.is_none() && list[2].stream.is_some());
        assert_eq!(list[0].helper_for.as_deref(), Some("camp"));
        assert_eq!(list[2].place, Some(3));
        assert_eq!(events, [("B".to_owned(), "Went offline."), ("A".to_owned(), "Went live.")]);
        // A failed check keeps the streams, unless signed out.
        let (kept, _) = merge(list, &wanted, None, &helpers, false, 2_000);
        assert!(kept[2].stream.is_some());
        let (out, _) = merge(kept, &wanted, None, &helpers, true, 3_000);
        assert!(out.iter().all(|c| c.stream.is_none()));
    }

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
    fn v114_47_starred_keep_their_place_and_unlisted_ones_lead() {
        let s = MinerSettings {
            starred: vec![ch("3"), ch("9")],
            channels: vec![ch("1"), ch("3"), ch("2")],
            skip: vec![ch("5")],
            ..MinerSettings::default()
        };
        let ids = |v: &[Wanted]| v.iter().map(|w| w.named.0.clone()).collect::<Vec<_>>();
        let places = |v: &[Wanted]| v.iter().map(|w| w.place).collect::<Vec<_>>();
        let w = wanted(&s, &[]);
        assert_eq!(ids(&w), ["9", "1", "3", "2"]);
        assert_eq!(places(&w), [None, Some(1), Some(2), Some(3)]);
        let follows: Vec<Named> = ["4", "5", "3"]
            .iter()
            .map(|i| (i.to_string(), String::new(), String::new()))
            .collect();
        let f = MinerSettings {
            source: MineSource::Follows,
            ..s
        };
        let w = wanted(&f, &follows);
        assert_eq!(ids(&w), ["9", "4", "3"]);
        assert_eq!(places(&w), [None, Some(1), Some(2)]);
    }

    fn named(ids: &[&str]) -> Vec<Named> {
        ids.iter().map(|i| (i.to_string(), String::new(), String::new())).collect()
    }

    /// V116-07 "Use my follows" off: whatever the follows hold, only the list (and starred
    /// channels) are wanted. On with the old `Follows` source: exactly as before.
    #[test]
    fn v116_07_with_follows_off_no_follow_is_ever_wanted() {
        let s = MinerSettings {
            starred: vec![ch("9")],
            channels: vec![ch("1"), ch("2")],
            skip: vec![ch("5")],
            ..MinerSettings::default()
        };
        let follows = named(&["4", "5", "6", "1"]);
        let ids = |v: Vec<Wanted>| v.into_iter().map(|w| w.named.0).collect::<Vec<_>>();
        let off = ids(wanted(&s, &follows));
        assert_eq!(off, ["9", "1", "2"]);
        assert!(!off.iter().any(|id| ["4", "5", "6"].contains(&id.as_str())));
        let old = MinerSettings {
            source: MineSource::Follows,
            ..s.clone()
        };
        assert_eq!(ids(wanted(&old, &follows)), ["9", "4", "6", "1"]);
    }

    /// V116-07 Your list and follows: the list in its order, then the follows not in it, minus
    /// skipped ones; a skipped channel that is on the list stays (a skip is for follows).
    #[test]
    fn v116_07_list_and_follows_puts_the_list_first() {
        let s = MinerSettings {
            source: MineSource::ListAndFollows,
            starred: vec![ch("9"), ch("6")],
            channels: vec![ch("2"), ch("1")],
            skip: vec![ch("5"), ch("1")],
            ..MinerSettings::default()
        };
        let w = wanted(&s, &named(&["1", "4", "5", "6"]));
        let ids: Vec<&str> = w.iter().map(|w| w.named.0.as_str()).collect();
        assert_eq!(ids, ["9", "2", "1", "4", "6"]);
        let places: Vec<Option<u32>> = w.iter().map(|w| w.place).collect();
        assert_eq!(places, [None, Some(1), Some(2), Some(3), Some(4)]);
        // With an empty list it is the old follows source, channel for channel.
        let empty = MinerSettings {
            channels: Vec::new(),
            skip: vec![ch("5")],
            ..s.clone()
        };
        let old = MinerSettings {
            source: MineSource::Follows,
            ..empty.clone()
        };
        let follows = named(&["1", "4", "5", "6"]);
        let a: Vec<String> = wanted(&empty, &follows).into_iter().map(|w| w.named.0).collect();
        let b: Vec<String> = wanted(&old, &follows).into_iter().map(|w| w.named.0).collect();
        assert_eq!(a, b);
    }

    /// V116-06 1.100 follows A-Z with the first 600 skipped: the miner wants the other 500,
    /// none of the skipped ones (the skip list was cut at 500 before).
    #[test]
    fn v116_06_six_hundred_skips_leave_out_six_hundred_follows() {
        let follows: Vec<Named> = (0..1_100).map(|i| (format!("{i:04}"), format!("c{i:04}"), format!("C{i:04}"))).collect();
        let mut s = MinerSettings {
            source: MineSource::Follows,
            ..MinerSettings::default()
        };
        for f in &follows[..600] {
            let c = TabChannel {
                id: f.0.clone(),
                login: f.1.clone(),
                name: f.2.clone(),
            };
            assert!(s.skip_follow(c, true));
        }
        let ids: Vec<String> = wanted(&s, &follows).into_iter().map(|w| w.named.0).collect();
        assert_eq!(ids.len(), 500);
        assert_eq!(ids[0], "0600");
    }

    #[test]
    fn v114_47_a_starred_and_skipped_follow_is_not_mined() {
        let f = MinerSettings {
            source: MineSource::Follows,
            starred: vec![ch("5"), ch("9")],
            skip: vec![ch("5")],
            ..MinerSettings::default()
        };
        let follows: Vec<Named> = vec![("4".into(), String::new(), String::new())];
        let ids: Vec<String> = wanted(&f, &follows).into_iter().map(|w| w.named.0).collect();
        assert_eq!(ids, ["9", "4"]);
        // The list source has no skip list: a starred channel stays.
        let l = MinerSettings {
            source: MineSource::List,
            ..f
        };
        assert!(wanted(&l, &[]).iter().any(|w| w.named.0 == "5"));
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
