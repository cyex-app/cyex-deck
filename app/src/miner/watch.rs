//! Watch time for the slots (1.30, 1.33): every 20 s, spread over the chosen channels,
//! each gets a look at its stream and a `minute-watched` (`cyex_twitch::spade`), like
//! the reference script. Slots left by streams watched in the app (W1) aren't used.
//! V110-U68 A live channel that can earn a wanted badge takes the watch alone (`plan`),
//! every segment of its stream is looked at (also for channels with drops), a minute spade
//! turns down reads spade's address again, and watch streaks are confirmed from Twitch's
//! count once a minute while one is due. Hidden with nothing to do, the loop parks.
//! V114-47/48 Picks follow the rules and `fillSlots`; a badge can pause for watch streaks.
//! V114-52 Predictions are followed on every live listed channel, up to [`BET_TOPICS`].

use std::collections::HashSet;
use std::time::Duration;

use cyex_miner::plan::{self, Plan};
use cyex_miner::slots::{self, Candidate, SETTLE_MS, SLOTS, Streak};
use cyex_miner::stats::{Kind as StatKind, Record};
use cyex_twitch::gql::{self, Player, TV_USER_AGENT};
use cyex_twitch::hermes::Kind;
use cyex_twitch::spade;
use tauri::{AppHandle, Manager};
use tokio::time::{Instant, sleep, sleep_until};

use super::log::{self, LogKind};
use super::{Chan, gql_auth, http, lock, now_ms};

const CYCLE: Duration = Duration::from_secs(20);
/// Playback tokens last 20 minutes.
const TOKEN_AGE: i64 = 10 * 60_000;
/// Watched minutes go to the stats in chunks of at least this.
const LOG_SECS: u64 = 5 * 60;
/// Time between two credited minutes that still counts as watching.
const GAP_SECS: i64 = 30;
/// Pause after Twitch says too many requests (the reference script has none).
const BACKOFF: Duration = Duration::from_secs(60);
/// What the miner follows on each watched channel. Predictions go by `bet_topics`.
const CHANNEL_KINDS: [Kind; 4] = [Kind::Playback, Kind::Raid, Kind::Moments, Kind::Points];
/// V114-52 Channels whose predictions are followed for bets: one Hermes connection's worth
/// (50 topics, `cyex_twitch::hermes`), streams playing here first, then the list in order.
const BET_TOPICS: usize = 50;
/// V110-U68 What the miner follows on a helper channel: no raids, no bets on strangers.
const HELPER_KINDS: [Kind; 3] = [Kind::Playback, Kind::Moments, Kind::Points];
/// V110-U68 Twitch's streak count is read this often while a streak is due.
const STREAK_CHECK: i64 = 60_000;
/// V110-U68 With the count to confirm it, a streak stays due this long (Twitch grants it
/// within minutes; past this the stream likely gives none).
const STREAK_CONFIRM_SECS: u64 = 20 * 60;
/// V114-48 A streak break ends after this long even without Twitch's word (the streams may
/// be out of reach); it doesn't start again for the same streams.
const BREAK_MAX_MS: i64 = 20 * 60_000;

pub fn spawn(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let idle_wake = app.state::<super::Miner>().idle_wake.clone();
        loop {
            let picked = pick(&app);
            if picked.is_empty() {
                if super::idle::idle(&app) {
                    // Hidden with nothing to do: wait for a window or a stream to come up.
                    tokio::select! {
                        () = idle_wake.notified() => {}
                        () = sleep(cyex_miner::cadence::POLL_HIDDEN) => {}
                    }
                } else {
                    sleep(CYCLE).await;
                }
                continue;
            }
            let url = super::spade_url(&app).await;
            let each = CYCLE / picked.len() as u32;
            for id in picked {
                let next = Instant::now() + each;
                if watch_one(&app, &id, &url).await {
                    sleep(BACKOFF).await;
                    break;
                }
                sleep_until(next).await;
            }
        }
    });
}

/// Logs why a minute failed: Twitch's brake, else `text`. Returns `slow`.
fn slow_or(app: &AppHandle, id: &str, slow: bool, text: &str) -> bool {
    let name = super::claims::label(app, id);
    let text = if slow { "Twitch asked to slow down." } else { text };
    log::add(app, LogKind::Error, Some(&name), text);
    slow
}

/// Who joined and who left between two rounds of slots.
pub(super) fn joined_left(old: &[String], new: &[String]) -> (Vec<String>, Vec<String>) {
    let joined = new.iter().filter(|i| !old.contains(i)).cloned().collect();
    let left = old.iter().filter(|i| !new.contains(i)).cloned().collect();
    (joined, left)
}

/// V110-U68 A streak is due: with Twitch's count to confirm it, until confirmed (or
/// [`STREAK_CONFIRM_SECS`]); without, the 7-minute guess.
pub(super) fn streak_due(streak: &Streak, confirmable: bool, now: i64) -> bool {
    if !confirmable {
        return streak.due(now);
    }
    let fresh = Streak {
        watched_secs: 0,
        ..streak.clone()
    };
    fresh.due(now) && streak.watched_secs < STREAK_CONFIRM_SECS
}

/// V110-U68 Twitch's streak count read again: the count at the stream's start, and whether
/// this stream's streak is in. `fresh`: the stream was barely watched yet, so a first count
/// is the one from before it.
pub(super) fn streak_step(start: Option<u32>, count: Option<u32>, fresh: bool) -> (Option<u32>, bool) {
    match (start, count) {
        (None, Some(_)) if fresh => (count, false),
        (Some(old), Some(new)) if new < old => (count, false),
        (Some(old), Some(new)) if new > old => (start, true),
        _ => (start, false),
    }
}

/// The stream a channel is on now, to tell a break's streams apart.
fn stream_of(c: &Chan) -> Option<&str> {
    c.stream.as_ref().map(|s| s.id.as_str())
}

/// V114-53 Switches off for a channel take it out of what they rule: no streak, no drops.
/// V114-48 A stream that can't be reached (`HELPER_FAILS` minutes in a row) or whose break
/// ran out (`spent`) has no streak to wait for. V114-49 Helpers only count as badge targets.
fn candidate(c: &Chan, s: &cyex_settings::schema::Miner, spent: &HashSet<(String, String)>, now: i64) -> Candidate {
    let sw = s.switches(&c.id);
    let unreachable = c.fails >= super::badges::HELPER_FAILS;
    let out = stream_of(c).is_some_and(|sid| spent.contains(&(c.id.clone(), sid.to_owned())));
    Candidate {
        id: c.id.clone(),
        ready: c.stream.is_some() && c.live_since > 0 && now - c.live_since >= SETTLE_MS,
        starred: s.is_starred(&c.id),
        helper: c.helper_for.is_some(),
        streak_due: sw.streak && !unreachable && !out && streak_due(&c.streak, c.streak_start.is_some(), now),
        partly_watched: c.streak.watched_secs > 0,
        streak_count: c.streak_count.filter(|_| sw.streak),
        drops: sw.drops && c.drops,
        multiplier: c.multiplier,
        balance: c.balance.unwrap_or(0),
    }
}

/// The plan for this round, the badge focus it gives and why each slot is taken (V116-08).
type Round = (Plan, Option<(String, String)>, Vec<super::SlotWhy>);

fn plan_now(st: &super::State, s: &cyex_settings::schema::Miner, now: i64) -> Round {
    if st.account.is_none() {
        return (Plan::default(), None, Vec::new());
    }
    let targets = super::badges::targets(st, s);
    let watching: HashSet<&str> = st.watching.iter().map(String::as_str).collect();
    let free = SLOTS.saturating_sub(watching.len());
    let list: Vec<Candidate> = st
        .channels
        .iter()
        .filter(|c| !watching.contains(c.id.as_str()))
        .map(|c| candidate(c, s, &st.break_spent, now))
        .collect();
    match targets.playing {
        // The stream playing here earns the badge (W1 sends its minutes): nothing else.
        Some(f) => (Plan::default(), Some(f), Vec::new()),
        None => {
            let p = plan::plan(&list, &targets.ids, &s.order, s.fill_slots, free);
            let f = p
                .focus
                .as_ref()
                .and_then(|ch| super::badges::campaign_of(st, s, ch).map(|camp| (ch.clone(), camp)));
            // Without a badge the plan is `slots::pick` on the same list: the same slots.
            let picked = match p.focus {
                None => slots::pick_why(&list, &s.order, s.fill_slots, free),
                Some(_) => Vec::new(),
            };
            let why = reasons(&p, picked);
            (p, f, why)
        }
    }
}

/// V114-48 Keeps the break's clock: true when a break has run [`BREAK_MAX_MS`] without
/// ending, its streams are then marked spent and the break is over.
fn break_expired(st: &mut super::State, on: bool, slots: &[String], now: i64) -> bool {
    if !on {
        st.break_since = None;
        return false;
    }
    let since = *st.break_since.get_or_insert(now);
    if now - since < BREAK_MAX_MS {
        return false;
    }
    st.break_since = None;
    let pairs: Vec<(String, String)> = slots
        .iter()
        .filter_map(|id| {
            let c = st.channels.iter().find(|c| c.id == *id)?;
            Some((id.clone(), stream_of(c)?.to_owned()))
        })
        .collect();
    // Streams that ended are forgotten.
    let live: HashSet<(String, String)> = st
        .channels
        .iter()
        .filter_map(|c| Some((c.id.clone(), stream_of(c)?.to_owned())))
        .collect();
    st.break_spent.retain(|p| live.contains(p));
    st.break_spent.extend(pairs);
    true
}

/// Picks the slots for this round and follows their Hermes topics.
fn pick(app: &AppHandle) -> Vec<String> {
    let s = super::settings(app);
    let now = now_ms();
    let (picked, changed, old, mut news, why_changed) = {
        let mut st = lock(app);
        let (mut plan, mut focus, mut why) = plan_now(&st, &s, now);
        // V114-48 A break that ran out: the same round plans again without those streams.
        let on = plan.streak_break && plan.focus.is_some();
        let expired = break_expired(&mut st, on, &plan.slots, now);
        if expired {
            (plan, focus, why) = plan_now(&st, &s, now);
        }
        let picked = plan.slots;
        let changed = picked != st.slots;
        let old = std::mem::replace(&mut st.slots, picked.clone());
        let why_changed = st.why != why;
        st.why = why;
        let mut news = focus_news(&mut st, focus);
        news.extend(break_news(&mut st, plan.streak_break && plan.focus.is_some(), expired, &picked));
        (picked, changed, old, news, why_changed)
    };
    let focus_changed = !news.is_empty();
    news.retain(|n| !n.1.is_empty());
    for (channel, text) in news {
        log::add(app, LogKind::Badge, channel.as_deref(), text);
    }
    if changed {
        let (joined, left) = joined_left(&old, &picked);
        for (ids, text) in [(joined, "Started mining."), (left, "Stopped mining.")] {
            for id in ids {
                let name = super::claims::label(app, &id);
                log::add(app, LogKind::Channel, Some(&name), text);
            }
        }
        topics(app);
    }
    if changed || focus_changed || why_changed {
        super::emit_status(app);
    }
    // V110-F78 A badge focus that starts wakes the drops loop: it read the inventory before the
    // focus (busy false) and would otherwise wait 15 minutes, not 1, for the badge's progress.
    if focus_changed && let Some(m) = app.try_state::<super::Miner>() {
        m.idle_wake.notify_waiters();
    }
    picked
}

/// V116-08 Why each slot of `plan` is taken: the badge alone, a streak break, or the rule
/// that picked it (`picked`, from `slots::pick_why`; none is Fill empty slots).
fn reasons(plan: &Plan, picked: Vec<(String, Option<cyex_settings::schema::Rule>)>) -> Vec<super::SlotWhy> {
    let why = |id: &String, rule, badge| super::SlotWhy {
        id: id.clone(),
        rule,
        badge,
    };
    if plan.focus.is_some() {
        let rule = plan.streak_break.then_some(cyex_settings::schema::Rule::Streak);
        return plan.slots.iter().map(|id| why(id, rule, !plan.streak_break)).collect();
    }
    picked.into_iter().map(|(id, rule)| why(&id, rule, false)).collect()
}

/// Sets the badge focus; log lines for what changed.
fn focus_news(st: &mut super::State, focus: Option<(String, String)>) -> Vec<(Option<String>, String)> {
    if st.focus == focus {
        return Vec::new();
    }
    let mut out = Vec::new();
    let old = std::mem::replace(&mut st.focus, focus.clone());
    st.focus_warned = false;
    match focus {
        Some((ch, camp)) => {
            let name = st
                .channels
                .iter()
                .find(|c| c.id == ch)
                .map_or_else(|| ch.clone(), |c| c.name.clone());
            let badge = super::badges::name_of(st, &camp);
            if st.watching.contains(&ch) {
                out.push((Some(name), format!("Earning the {} with the stream playing here.", cyex_miner::badges::phrase(&badge))));
            } else {
                out.push((Some(name.clone()), format!("Watching only {name} for the {}.", cyex_miner::badges::phrase(&badge))));
                if !st.watching.is_empty() && !st.focus_warned {
                    st.focus_warned = true;
                    out.push((None, "A stream plays here too: the badge gets the other slot.".to_owned()));
                }
            }
        }
        None => {
            if let Some((_, camp)) = old {
                let badge = super::badges::name_of(st, &camp);
                let open = cyex_miner::badges::open_campaigns(&st.badges, now_ms() / 1000).contains(&camp);
                if open {
                    out.push((None, format!("The {} waits: nothing live can earn it now.", cyex_miner::badges::phrase(&badge))));
                }
            }
        }
    }
    out
}

/// V114-48 Log lines for a streak break that starts or ends while a badge is earned. An
/// ended break with no focus left says nothing (`focus_news` did); an empty text only marks
/// a change.
fn break_news(st: &mut super::State, on: bool, expired: bool, slots: &[String]) -> Vec<(Option<String>, String)> {
    if st.streak_break == on {
        return Vec::new();
    }
    st.streak_break = on;
    let Some((ch, camp)) = st.focus.clone() else {
        return vec![(None, String::new())];
    };
    let badge = cyex_miner::badges::phrase(&super::badges::name_of(st, &camp));
    let name = |id: &str| {
        st.channels
            .iter()
            .find(|c| c.id == id)
            .map_or_else(|| id.to_owned(), |c| c.name.clone())
    };
    let text = if expired {
        format!("No watch streak came in after 20 minutes. Back to watching only {} for the {badge}.", name(&ch))
    } else if on {
        let names: Vec<String> = slots.iter().map(|id| name(id)).collect();
        format!("Pausing the {badge} for watch streaks on {}.", names.join(" and "))
    } else {
        format!("Back to watching only {} for the {badge}.", name(&ch))
    };
    vec![(None, text)]
}

/// V114-52 Whose predictions to follow for bets: streams playing here, then live listed
/// channels (no helpers) in list order, up to [`BET_TOPICS`]. None with bets off.
fn bet_channels(st: &super::State, bets_on: bool) -> HashSet<String> {
    if !bets_on || st.account.is_none() {
        return HashSet::new();
    }
    let live = st
        .channels
        .iter()
        .filter(|c| c.stream.is_some() && c.helper_for.is_none())
        .map(|c| &c.id);
    let mut out = HashSet::new();
    for id in st.watching.iter().chain(live) {
        if out.len() >= BET_TOPICS {
            break;
        }
        out.insert(id.clone());
    }
    out
}

/// Follows the Hermes topics of the slots and of streams watched in the app, and V114-52
/// the predictions of the channels bets may go to.
pub(super) fn topics(app: &AppHandle) {
    let bets_on = super::settings(app).bets.enabled;
    let (bet_add, bet_remove) = {
        let mut st = lock(app);
        let want = bet_channels(&st, bets_on);
        let add: Vec<String> = want.difference(&st.bet_topics).cloned().collect();
        let remove: Vec<String> = st.bet_topics.difference(&want).cloned().collect();
        st.bet_topics = want;
        (add, remove)
    };
    for id in bet_add {
        crate::hermes::add(app, Kind::Predictions, &id);
    }
    for id in bet_remove {
        crate::hermes::remove(app, Kind::Predictions, &id);
    }
    // (id, kinds) to add and to remove; a channel keeps the kinds it was followed with.
    let (add, remove) = {
        let mut st = lock(app);
        let want: HashSet<String> = if st.account.is_some() {
            st.slots.iter().chain(st.watching.iter()).cloned().collect()
        } else {
            HashSet::new()
        };
        let add: Vec<String> = want.difference(&st.followed).cloned().collect();
        let remove: Vec<String> = st.followed.difference(&want).cloned().collect();
        st.followed = want;
        let add: Vec<(String, &'static [Kind])> = add
            .into_iter()
            .map(|id| {
                let helper = st.helpers.iter().any(|h| h.channel_id == id);
                if helper {
                    st.helper_topics.insert(id.clone());
                }
                (id, kinds(helper))
            })
            .collect();
        let remove: Vec<(String, &'static [Kind])> = remove
            .into_iter()
            .map(|id| {
                let helper = st.helper_topics.remove(&id);
                (id, kinds(helper))
            })
            .collect();
        (add, remove)
    };
    for (id, kinds) in add {
        for kind in kinds {
            crate::hermes::add(app, *kind, &id);
        }
    }
    for (id, kinds) in remove {
        for kind in kinds {
            crate::hermes::remove(app, *kind, &id);
        }
    }
    super::idle::topics(app);
}

fn kinds(helper: bool) -> &'static [Kind] {
    if helper { &HELPER_KINDS } else { &CHANNEL_KINDS }
}

/// One minute for one channel. True when Twitch asked to slow down.
async fn watch_one(app: &AppHandle, id: &str, spade_url: &str) -> bool {
    let Some((account, token, client_id)) = super::signed_in(app) else {
        return false;
    };
    let now = now_ms();
    // V114-53 Its own drops switch.
    let claim_drops = super::settings(app).switches(id).drops;
    let found = {
        let st = lock(app);
        let focus = st.focus.as_ref().is_some_and(|f| f.0 == id);
        st.channels.iter().find(|c| c.id == id).and_then(|c| {
            let stream = c.stream.clone()?;
            let cached = kept(c.token.as_ref(), &stream.id, now);
            Some((c.login.clone(), stream, cached, focus || (claim_drops && c.drops)))
        })
    };
    let Some((login, stream, cached, all)) = found else {
        return false;
    };
    let http = http(app);
    let (playback, issued, media) = match cached {
        Some(k) => k,
        None => {
            match gql::stream_token(&http, gql_auth(&token, &client_id), None, &login, Player::SITE).await {
                Ok(t) => {
                    set_token(app, id, Some(super::Playback { token: t.clone(), at: now, media: None }));
                    (t, now, None)
                }
                Err(e) => {
                    eprintln!("miner: no playback token for {login}: {e}");
                    super::badges::reached(app, id, false);
                    return slow_or(app, id, e.is_rate_limited(), "Couldn’t reach the stream.");
                }
            }
        }
    };
    // V110-U68 Every segment for a badge or drops: that is what moves their progress.
    let (read, touched) = look(&http, &login, &playback, media.clone(), all).await;
    if let Err(e) = touched {
        eprintln!("miner: couldn't reach {login}'s stream: {e}");
        set_token(app, id, None);
        super::badges::reached(app, id, false);
        return slow_or(app, id, e.is_rate_limited(), "Couldn’t reach the stream.");
    }
    if let Some(url) = read.filter(|u| media.as_ref() != Some(u)) {
        keep_media(app, id, issued, &stream.id, url);
    }
    super::badges::reached(app, id, true);
    let minute = spade::Minute {
        channel_id: id,
        login: &login,
        broadcast_id: &stream.id,
        user_id: &account,
        game: stream.game.as_ref().map(|(i, n)| (i.as_str(), n.as_str())),
    };
    match spade::send(&http, spade_url, &spade::payload(&minute), TV_USER_AGENT).await {
        Ok(204) => {
            credit(app, &account, id);
            confirm_streak(app, &token, &client_id, id).await;
            false
        }
        Ok(status) => {
            eprintln!("miner: spade didn't take a minute for {login} ({status})");
            if status == 429 {
                slow_or(app, id, true, "");
            } else {
                // V110-U68 The address may have moved: read it again for the next minute.
                super::forget_spade(app);
            }
            status == 429
        }
        Err(e) => {
            eprintln!("miner: spade: {e}");
            e.is_rate_limited()
        }
    }
}

/// V110-U68 Once a minute while a streak is due on `id`, Twitch's streak count: when it
/// rose since the stream began, the streak is in (even if its points event was missed).
async fn confirm_streak(app: &AppHandle, token: &str, client_id: &str, id: &str) {
    let now = now_ms();
    let due = {
        let st = lock(app);
        st.channels.iter().find(|c| c.id == id).is_some_and(|c| {
            c.streak.missing
                && now - c.streak_checked_at >= STREAK_CHECK
                && streak_due(&c.streak, c.streak_start.is_some(), now)
        })
    };
    if !due {
        return;
    }
    let (count, read) = match gql::miner::watch_streak(&http(app), gql_auth(token, client_id), id).await {
        Ok(c) => (c, true),
        Err(e) => {
            eprintln!("miner: streak count: {e}");
            (None, false)
        }
    };
    let earned = {
        let mut st = lock(app);
        let Some(c) = st.channels.iter_mut().find(|c| c.id == id) else {
            return;
        };
        c.streak_checked_at = now;
        // V114-50 The table shows it; a failed read keeps what was known.
        if read {
            c.streak_count = count;
        }
        let (start, earned) = streak_step(c.streak_start, count, c.streak.watched_secs <= 2 * 60);
        c.streak_start = start;
        if earned {
            c.streak.earned();
        }
        earned
    };
    if earned {
        let name = super::claims::label(app, id);
        log::add(app, LogKind::Points, Some(&name), "Watch streak earned.");
        super::emit_status(app);
    }
}

fn set_token(app: &AppHandle, id: &str, token: Option<super::Playback>) {
    let mut st = lock(app);
    if let Some(c) = st.channels.iter_mut().find(|c| c.id == id) {
        c.token = token;
    }
}

/// V115-L4 The kept token while it is young enough (with when it was issued), and the media
/// playlist read with it when that was on this broadcast.
fn kept(p: Option<&super::Playback>, broadcast: &str, now: i64) -> Option<(gql::AccessToken, i64, Option<String>)> {
    let p = p.filter(|p| now - p.at < TOKEN_AGE)?;
    let media = p.media.as_ref().filter(|(b, _)| b == broadcast).map(|(_, url)| url.clone());
    Some((p.token.clone(), p.at, media))
}

/// V115-L4 Looks at the stream through the kept media playlist. Without one, or when it fails
/// (except for Twitch's brake), through the master as before, so a minute only fails where it
/// failed before. The media playlist address that was read, and the result.
async fn look(
    http: &cyex_twitch::Http,
    login: &str,
    token: &gql::AccessToken,
    kept: Option<String>,
    all: bool,
) -> (Option<String>, cyex_twitch::Result<usize>) {
    if let Some(url) = kept {
        match spade::touch_media(http, &url, TV_USER_AGENT, all, true).await {
            Ok(n) => return (Some(url), Ok(n)),
            Err(e) if e.is_rate_limited() => return (None, Err(e)),
            Err(e) => eprintln!("miner: kept playlist of {login}: {e}; reading the master again"),
        }
    }
    match spade::media_url(http, login, token).await {
        Ok(url) => {
            let touched = spade::touch_media(http, &url, TV_USER_AGENT, all, false).await;
            (Some(url), touched)
        }
        Err(e) => (None, Err(e)),
    }
}

/// V115-L4 Keeps the media playlist with the token it was read with (not with a newer one).
fn keep_media(app: &AppHandle, id: &str, issued: i64, broadcast: &str, url: String) {
    let mut st = lock(app);
    if let Some(p) = st.channels.iter_mut().find(|c| c.id == id).and_then(|c| c.token.as_mut()).filter(|p| p.at == issued) {
        p.media = Some((broadcast.to_owned(), url));
    }
}

/// Counts the time since the last credited minute toward the streak and the stats.
fn credit(app: &AppHandle, account: &str, id: &str) {
    let now = now_ms();
    let minutes = {
        let mut st = lock(app);
        let Some(c) = st.channels.iter_mut().find(|c| c.id == id) else {
            return;
        };
        let secs = if c.watched_at > 0 {
            ((now - c.watched_at) / 1000).clamp(0, GAP_SECS) as u64
        } else {
            CYCLE.as_secs()
        };
        c.watched_at = now;
        c.streak.watched_secs += secs;
        c.session.add_secs(secs);
        c.unlogged_secs += secs;
        (c.unlogged_secs >= LOG_SECS).then(|| {
            let m = c.unlogged_secs / 60;
            c.unlogged_secs -= m * 60;
            m
        })
    };
    if let Some(m) = minutes {
        let rec = Record {
            m: m as u32,
            ..Record::new(now, StatKind::Watched, 0)
        };
        super::stats::record(app, account, id, &rec);
    }
}

#[cfg(test)]
mod tests {
    use super::{BET_TOPICS, BREAK_MAX_MS, Streak, bet_channels, break_expired, candidate, joined_left, streak_due, streak_step};
    use std::collections::HashSet;
    use crate::miner::{Chan, State};
    use cyex_twitch::gql::miner::MinerStream;

    fn live(id: &str) -> Chan {
        let mut c = Chan::new(id, id, id);
        c.stream = Some(MinerStream {
            id: "b".into(),
            started_at: String::new(),
            game: None,
            title: String::new(),
            viewers: 0,
        });
        c
    }

    #[test]
    fn v114_52_predictions_follow_live_listed_channels_up_to_the_cap() {
        let mut st = State {
            account: Some("me".into()),
            watching: vec!["tab".into()],
            ..State::default()
        };
        st.channels.push(Chan::new("off", "off", "off"));
        let mut helper = live("helper");
        helper.helper_for = Some("camp".into());
        st.channels.push(helper);
        for i in 0..60 {
            st.channels.push(live(&i.to_string()));
        }
        let got = bet_channels(&st, true);
        assert_eq!(got.len(), BET_TOPICS);
        // Streams playing here first, then the list in order; no helpers, nothing offline.
        assert!(got.contains("tab") && got.contains("0") && got.contains("48"));
        assert!(!got.contains("49") && !got.contains("helper") && !got.contains("off"));
        assert!(bet_channels(&st, false).is_empty());
        st.account = None;
        assert!(bet_channels(&st, true).is_empty());
    }

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn joined_and_left_between_rounds() {
        let (j, l) = joined_left(&v(&["a", "b"]), &v(&["b", "c"]));
        assert_eq!(j, v(&["c"]));
        assert_eq!(l, v(&["a"]));
        assert_eq!(joined_left(&v(&["a"]), &v(&["a"])), (vec![], vec![]));
    }

    #[test]
    fn v110_u68_streaks_are_confirmed_by_the_count() {
        // First read early in the stream: the count from before it.
        assert_eq!(streak_step(None, Some(4), true), (Some(4), false));
        // Read late without a start: nothing to compare with.
        assert_eq!(streak_step(None, Some(4), false), (None, false));
        assert_eq!(streak_step(Some(4), Some(4), false), (Some(4), false));
        assert_eq!(streak_step(Some(4), Some(5), false), (Some(4), true));
        // A missed stream reset it: count from the new value.
        assert_eq!(streak_step(Some(4), Some(1), false), (Some(1), false));
        assert_eq!(streak_step(Some(4), None, false), (Some(4), false));
    }

    #[test]
    fn v110_u68_a_confirmable_streak_stays_due_past_seven_minutes() {
        let s = Streak {
            watched_secs: 8 * 60,
            ..Streak::default()
        };
        assert!(!streak_due(&s, false, 1_000_000));
        assert!(streak_due(&s, true, 1_000_000));
        let long = Streak {
            watched_secs: 21 * 60,
            ..Streak::default()
        };
        assert!(!streak_due(&long, true, 1_000_000));
    }

    #[test]
    fn v114_48_an_unreachable_stream_has_no_streak_to_wait_for() {
        let s = cyex_settings::schema::Miner::default();
        let mut c = live("a");
        let none = HashSet::new();
        assert!(candidate(&c, &s, &none, 1_000_000).streak_due);
        c.fails = crate::miner::badges::HELPER_FAILS;
        assert!(!candidate(&c, &s, &none, 1_000_000).streak_due);
        c.fails = 0;
        let spent: HashSet<(String, String)> = [("a".to_owned(), "b".to_owned())].into();
        assert!(!candidate(&c, &s, &spent, 1_000_000).streak_due);
        // Another stream of the channel is a new chance.
        c.stream.as_mut().unwrap().id = "b2".into();
        assert!(candidate(&c, &s, &spent, 1_000_000).streak_due);
    }

    #[test]
    fn v116_08_reasons_name_the_badge_the_break_or_the_rule() {
        use cyex_miner::plan::Plan;
        use cyex_settings::schema::Rule;
        let badge = Plan {
            slots: vec!["b".into()],
            focus: Some("b".into()),
            streak_break: false,
        };
        let r = super::reasons(&badge, Vec::new());
        assert!(r.len() == 1 && r[0].badge && r[0].rule.is_none());
        let pause = Plan {
            slots: vec!["s".into(), "t".into()],
            focus: Some("b".into()),
            streak_break: true,
        };
        let r = super::reasons(&pause, Vec::new());
        assert!(r.iter().all(|w| !w.badge && w.rule == Some(Rule::Streak)));
        let plain = Plan {
            slots: vec!["a".into(), "c".into()],
            ..Plan::default()
        };
        let r = super::reasons(&plain, vec![("a".into(), Some(Rule::Starred)), ("c".into(), None)]);
        assert_eq!((r[0].rule, r[1].rule, r[1].badge), (Some(Rule::Starred), None, false));
    }

    #[test]
    fn v114_49_helpers_are_flagged_so_they_take_no_slot() {
        let s = cyex_settings::schema::Miner::default();
        let mut c = live("h");
        assert!(!candidate(&c, &s, &HashSet::new(), 0).helper);
        c.helper_for = Some("camp".into());
        assert!(candidate(&c, &s, &HashSet::new(), 0).helper);
    }

    #[test]
    fn v114_48_a_break_ends_after_20_minutes_and_does_not_start_again_for_that_stream() {
        let mut st = State::default();
        st.channels.push(live("a"));
        st.channels.push(live("b"));
        let slots = v(&["a", "b"]);
        let t0 = 5_000_000;
        assert!(!break_expired(&mut st, true, &slots, t0));
        assert!(!break_expired(&mut st, true, &slots, t0 + BREAK_MAX_MS - 1));
        assert!(break_expired(&mut st, true, &slots, t0 + BREAK_MAX_MS));
        assert!(st.break_spent.contains(&("a".to_owned(), "b".to_owned())));
        assert_eq!(st.break_spent.len(), 2);
        assert!(st.break_since.is_none());
        // A break that ended on its own resets the clock.
        assert!(!break_expired(&mut st, true, &slots, t0 + BREAK_MAX_MS + 1));
        assert!(!break_expired(&mut st, false, &slots, t0 + BREAK_MAX_MS + 2));
        assert!(st.break_since.is_none());
    }

    #[test]
    fn v115_l4_the_media_playlist_lives_and_dies_with_its_token_and_broadcast() {
        use super::{TOKEN_AGE, kept};
        use crate::miner::Playback;
        let token = cyex_twitch::gql::AccessToken { value: "v".into(), signature: "s".into() };
        let url = "https://m/160.m3u8".to_owned();
        let p = Playback { token: token.clone(), at: 1_000, media: Some(("b1".into(), url.clone())) };
        // Same broadcast, token young: token and playlist kept.
        assert_eq!(kept(Some(&p), "b1", 1_000 + TOKEN_AGE - 1), Some((token.clone(), 1_000, Some(url))));
        // Another broadcast (a restart): the token stays, the playlist is read again.
        assert_eq!(kept(Some(&p), "b2", 2_000), Some((token, 1_000, None)));
        // Token too old: both go.
        assert_eq!(kept(Some(&p), "b1", 1_000 + TOKEN_AGE), None);
        assert_eq!(kept(None, "b1", 0), None);
    }
}
