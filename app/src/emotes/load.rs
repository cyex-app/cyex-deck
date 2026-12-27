//! Fetching sets: global ones once per run, a channel's when its chat joins, and an
//! account's own Twitch emotes (GQL sign-in first, else Helix with `user:read:emotes`).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use cyex_chat::model::Provider;
use cyex_core::pool::Pool;
use cyex_emotes::seventv::{self, socket::EventApi, socket::Topic as SevenTopic};
use cyex_emotes::{Emote, EmoteSet, Lookup, Scope};
use cyex_twitch::gql::smilies::{self, SmileyStyle};
use cyex_twitch::gql::{self, EmoteSet as TwitchSet};
use cyex_twitch::{Http, helix, ws};
use tauri::{AppHandle, Emitter, Manager};

use super::providers::Which;
use super::{Channel, Emotes};
use crate::auth::{Auth, gql_token, helix_scoped};
use crate::chat::identity;

/// V111-15 A channel's emotes count as ready this long after the join even if a provider is
/// still out, so history isn't held back by one slow one.
const READY_CAP: Duration = Duration::from_millis(1500);

/// V114-M27 Background chats read their kept sets from disk this many at a time. At a start
/// with 200 chats, all at once parsed ~100 MB of JSON together, and the heap kept that peak.
const KEPT_AT_ONCE: usize = 4;
static KEPT_GATE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(KEPT_AT_ONCE);

/// An account's Twitch emotes are fetched again after this.
const MINE_FRESH: Duration = Duration::from_secs(300);

pub(super) fn http(app: &AppHandle) -> Http {
    app.state::<Auth>().http.clone()
}

/// Global sets: those not in yet, unless a fetch or its retries run (B4: every provider
/// that failed for now is asked again). Lookups are rebuilt when they arrive.
pub(super) fn globals(app: &AppHandle) {
    let want = {
        let state = app.state::<Emotes>();
        let mut inner = state.lock();
        let want = inner.idle.not().minus(inner.globals_done);
        if inner.globals_loading || !want.any() {
            return;
        }
        inner.globals_loading = true;
        want
    };
    super::retry::globals(app.clone(), want);
}

/// A channel's sets for join `generation`. B1 Put in like a retry's (`retry::merge`), in
/// place of what a socket change or an earlier join put in first.
pub fn channel(app: AppHandle, login: String, id: String, generation: u64) {
    let idle = app.state::<Emotes>().lock().idle;
    channel_of(app, login, id, generation, idle.not());
}

/// V115-P6 Returns once views or tabs changed (a chat's lane may have). Without the tick
/// (no shown state, as in tests) it falls back to the old 100 ms look.
async fn lane_may_change(wake: &mut Option<tokio::sync::watch::Receiver<u64>>) {
    if let Some(rx) = wake {
        if rx.changed().await.is_ok() {
            return;
        }
        *wake = None;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
}

/// V110-E13 The sets of those in `want` only: a join asks for what's switched on, turning a
/// provider on asks for just that one.
pub(super) fn channel_of(app: AppHandle, login: String, id: String, generation: u64, want: Which) {
    globals(&app);
    if !want.any() {
        // Nothing to fetch: the room is as ready as it gets.
        super::retry::merge(&app, &login, generation, want, super::providers::Fetched::default());
        return;
    }
    tauri::async_runtime::spawn(async move {
        let sets_off = super::providers::current(&app).sets_off;
        // V115-P6 Subscribed before the lane is read, so no change in between is missed.
        let mut wake = crate::chat::shown::wake(&app);
        let lane = crate::chat::shown::lane(&app, &login);
        // V111-14 The kept sets first, so the chat (and its history, `ready`) has them at once.
        let (found, merged) = {
            // V114-M35 The permit is held only across the disk read and the merge: neither waits
            // on another chat's turn, so the gate can't deadlock, and a dropped task (app quit)
            // gives its permit back. A chat closed while it waited skips the read; one shown
            // while it waited stops waiting (V115-P6 the lane is read again when views or tabs
            // change, not every 100 ms).
            let _turn = if lane == cyex_twitch::pace::Lane::Front {
                None
            } else {
                let turn = loop {
                    tokio::select! {
                        turn = KEPT_GATE.acquire() => break turn.ok(),
                        () = lane_may_change(&mut wake) => {
                            if crate::chat::shown::lane(&app, &login) == cyex_twitch::pace::Lane::Front {
                                break None;
                            }
                        }
                    }
                };
                if !joined(&app, &login, generation) {
                    return;
                }
                turn
            };
            let kept = super::cache::read_many(&app, super::providers::channel_keys(&id, want)).await;
            let (found, kept) = super::providers::kept_channel(&id, sets_off, kept);
            (found, !found.any() || super::retry::merge(&app, &login, generation, found, kept))
        };
        if !merged {
            return;
        }
        let http = http(&app);
        // V111-15 Each provider's set goes in the moment it answers. `ready` (history waits for
        // it) is the last answer, or `READY_CAP` after the join if one is still out.
        let cap = {
            let (app, login) = (app.clone(), login.clone());
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(READY_CAP).await;
                super::retry::mark_ready(&app, &login, generation);
            })
        };
        let state = std::sync::Mutex::new((want, Which::default()));
        super::providers::channel_each(&http, &id, lane, want, sets_off, |which, part| {
            let pending = {
                let mut s = state.lock().unwrap();
                s.0 = s.0.minus(which);
                s.1 = s.1.or(part.failed);
                s.0
            };
            if !pending.any() {
                cap.abort();
            }
            super::cache::note_fallbacks(found, part.failed);
            super::retry::merge_part(&app, &login, generation, which, part, !pending.any());
        })
        .await;
        cap.abort();
        let failed = state.lock().unwrap().1;
        if failed.any() {
            super::retry::spawn(app, login, id, generation, failed);
        }
    });
}

/// V114-M35 The chat is still this join.
fn joined(app: &AppHandle, login: &str, generation: u64) -> bool {
    app.state::<Emotes>().lock().channels.get(login).is_some_and(|c| c.generation == generation)
}

/// E2 Puts a channel's 7TV account and set in, in place of what it had (a set switch may
/// have come in first). Call it under the Emotes lock: a leave in between would miss
/// the topics and leak them (V107-R1).
pub(super) fn put_seventv(pool: &ws::Pool<EventApi>, c: &mut Channel, ch: seventv::api::Channel) {
    pool.add(SevenTopic::User(ch.user_id.clone()));
    if let Some(old) = c.seventv_user.replace(ch.user_id) {
        pool.remove(&SevenTopic::User(old));
    }
    swap_seventv_set(pool, c, ch.set);
}

/// V111-14 7TV says the channel has no account: the kept account and set go, with their
/// topics. Call it under the Emotes lock like [`put_seventv`].
pub(super) fn clear_seventv(pool: &ws::Pool<EventApi>, c: &mut Channel) {
    for topic in take_seventv(c) {
        pool.remove(&topic);
    }
}

/// The channel's 7TV account and sets taken out; the topics they held.
fn take_seventv(c: &mut Channel) -> Vec<SevenTopic> {
    let mut topics: Vec<SevenTopic> = c.seventv_user.take().map(SevenTopic::User).into_iter().collect();
    topics.extend(c.sets.iter().filter(|s| s.provider == Provider::Seventv).map(|s| SevenTopic::Set(s.id.clone())));
    c.sets.retain(|s| s.provider != Provider::Seventv);
    topics
}

/// Swaps the channel's 7TV set and its topic, under the Emotes lock (V107-R1). The new
/// topic goes on before the old comes off, so the same set stays subscribed.
fn swap_seventv_set(pool: &ws::Pool<EventApi>, c: &mut Channel, set: Option<EmoteSet>) {
    if let Some(s) = &set {
        pool.add(SevenTopic::Set(s.id.clone()));
    }
    let old: Vec<String> = c
        .sets
        .iter()
        .filter(|s| s.provider == Provider::Seventv)
        .map(|s| s.id.clone())
        .collect();
    c.sets.retain(|s| s.provider != Provider::Seventv);
    c.sets.extend(set.map(Arc::new));
    for id in old {
        pool.remove(&SevenTopic::Set(id));
    }
}

/// V108-F32 A 7TV set switch was asked for: its ticket.
fn next_switch(c: &mut Channel) -> u64 {
    c.seventv_switch += 1;
    c.seventv_switch
}

/// V108-F32 No newer switch was asked for since `ticket`.
fn still_newest(c: &Channel, ticket: u64) -> bool {
    c.seventv_switch == ticket
}

/// Replaces a channel's 7TV set, e.g. after the channel switched sets. V108-C31 Says so in
/// chat with the new set's name, unless it is the set already there.
pub fn seventv_set(app: AppHandle, login: String, set_id: Option<String>, actor: Option<String>) {
    tauri::async_runtime::spawn(async move {
        let (generation, ticket) = {
            let state = app.state::<Emotes>();
            let mut inner = state.lock();
            // V110-E13 With 7TV emotes off a channel's set switch changes nothing here.
            if inner.sets_off.seventv {
                return;
            }
            let Some(c) = inner.channels.get_mut(&login) else {
                return;
            };
            // Even a switch to the set already here makes older answers in flight stale.
            let ticket = next_switch(c);
            let mut have = c.sets.iter().filter(|s| s.provider == Provider::Seventv);
            let same = match &set_id {
                Some(id) => have.any(|s| s.id == *id),
                None => have.next().is_none(),
            };
            if same {
                return;
            }
            (c.generation, ticket)
        };
        let lane = crate::chat::shown::lane(&app, &login);
        let set = match &set_id {
            Some(id) => match seventv::api::sets(&http(&app), std::slice::from_ref(id), lane).await {
                Ok(mut s) if !s.is_empty() => {
                    let mut set = s.remove(0);
                    set.scope = Scope::Channel;
                    Some(set)
                }
                Ok(_) => return,
                Err(e) => {
                    eprintln!("emotes: no 7TV set {id} for {login}: {}", e.describe("7TV"));
                    return;
                }
            },
            None => None,
        };
        let state = app.state::<Emotes>();
        let mut inner = state.lock();
        // Gone, rejoined, or a newer switch was asked for meanwhile: this answer is stale.
        let Some(c) = inner.live(&login, generation).filter(|c| still_newest(c, ticket)) else {
            return;
        };
        let name = set.as_ref().and_then(|s| s.name.clone());
        swap_seventv_set(&state.seventv, c, set);
        inner.rebuild(&login);
        drop(inner);
        super::changed(&app, &login);
        let text = super::live::switch_line(actor.as_deref(), name.as_deref(), set_id.is_none());
        super::change_line(&app, &login, &text, None);
    });
}

/// The Twitch sets an account can use in a channel (1.40), cached for a few minutes.
/// Also keeps the account's lookup for its own lines.
pub async fn twitch_sets(
    app: &AppHandle,
    account: &str,
    channel_id: &str,
    fresh: bool,
) -> Result<Arc<Vec<TwitchSet>>, String> {
    let state = app.state::<Emotes>();
    let key = (account.to_owned(), channel_id.to_owned());
    if !fresh
        && let Some((at, sets)) = state.lock().twitch_sets.get(&key)
        && at.elapsed() < MINE_FRESH
    {
        return Ok(sets.clone());
    }
    let (sets, style) = tokio::join!(fetch_sets(app, account, channel_id), smiley_style(app, account));
    let mut inner = state.lock();
    match sets {
        Ok((mut sets, whole)) => {
            // What was there before a list with holes isn't gone.
            if !whole && let Some((_, had)) = inner.twitch_sets.get(&key) {
                sets = filled(had.as_ref().clone(), sets);
            }
            let sets = store_sets(&mut inner, key, sets, style);
            if !whole {
                tauri::async_runtime::spawn(fill(app.clone(), account.to_owned(), channel_id.to_owned()));
            }
            Ok(sets)
        }
        // V119-33 Not kept as fresh: the next look asks again.
        Err(e) if e != SIGNED_OUT => last_read(&inner.twitch_sets, &key).ok_or(e),
        Err(e) => Err(e),
    }
}

/// V119-33 The account's last list in that channel, else its newest from another one (the same but
/// for follower emotes).
fn last_read(kept: &HashMap<(String, String), (Instant, super::TwitchSets)>, key: &(String, String)) -> Option<super::TwitchSets> {
    let newest = || kept.iter().filter(|((a, _), _)| *a == key.0).max_by_key(|(_, (at, _))| *at).map(|(_, v)| v);
    kept.get(key).or_else(newest).map(|(_, s)| s.clone())
}

/// V108-C35 Reads the account's Twitch sets in a channel again and returns the emotes that
/// weren't there before: against that channel's last read, else every channel's. Nothing
/// known yet gives nothing new. A change drops the account's other channels' reads (they
/// are read again when asked for) and tells the pages (`emotes:mine-changed`), so an open
/// menu reads again; the same list again sends nothing.
pub async fn refresh_diff(app: &AppHandle, account: &str, channel_id: &str) -> Result<Vec<gql::TwitchEmote>, String> {
    let before = known(app, account, channel_id);
    refresh_diff_from(app, account, channel_id, before).await
}

/// V108-C35g The baseline `refresh_diff` would take now. A hype train takes it at its end,
/// so a menu read in the 5 s before the card's look can't become the baseline.
pub fn known(app: &AppHandle, account: &str, channel_id: &str) -> Option<Baseline> {
    let state = app.state::<Emotes>();
    let inner = state.lock();
    known_ids(&inner.twitch_sets, account, channel_id)
}

/// V108-C35g `refresh_diff` against a baseline taken earlier with `known`.
pub async fn refresh_diff_from(
    app: &AppHandle,
    account: &str,
    channel_id: &str,
    before: Option<Baseline>,
) -> Result<Vec<gql::TwitchEmote>, String> {
    let sets = twitch_sets(app, account, channel_id, true).await?;
    let (added, changed) = diff(before.as_ref(), &sets);
    if changed {
        let state = app.state::<Emotes>();
        let mut inner = state.lock();
        inner.twitch_sets.retain(|(a, c), _| a != account || c == channel_id);
        rebuild_mine(&mut inner, account);
        drop(inner);
        let _ = app.emit(MINE_CHANGED, serde_json::json!({ "account": account }));
    }
    Ok(added)
}

const MINE_CHANGED: &str = "emotes:mine-changed";

/// Whether the ids are of the same channel, and the ids (see `known_ids`).
pub type Baseline = (bool, HashSet<String>);

/// V108-C35 The emote ids of the account's last read in `channel_id`, else of all its
/// channels; `None` when there is none. Ids are by emote, not set.
fn known_ids(
    kept: &HashMap<(String, String), (Instant, super::TwitchSets)>,
    account: &str,
    channel_id: &str,
) -> Option<Baseline> {
    let ids = |s: &super::TwitchSets| s.iter().flat_map(|s| s.emotes.iter().map(|e| e.id.clone())).collect::<Vec<_>>();
    if let Some((_, s)) = kept.get(&(account.to_owned(), channel_id.to_owned())) {
        return Some((true, ids(s).into_iter().collect()));
    }
    let all: HashSet<String> = kept.iter().filter(|((a, _), _)| a == account).flat_map(|(_, (_, s))| ids(s)).collect();
    (!all.is_empty()).then_some((false, all))
}

/// V108-C35 What came in, and whether the list changed: an emote came, or (against the same
/// channel) one went.
fn diff(before: Option<&Baseline>, sets: &[TwitchSet]) -> (Vec<gql::TwitchEmote>, bool) {
    let Some((same, before)) = before else { return (Vec::new(), false) };
    let mut seen = HashSet::new();
    let added: Vec<gql::TwitchEmote> = sets
        .iter()
        .flat_map(|s| s.emotes.iter())
        .filter(|e| !before.contains(&e.id) && seen.insert(e.id.clone()))
        .cloned()
        .collect();
    let now: HashSet<&str> = sets.iter().flat_map(|s| s.emotes.iter().map(|e| e.id.as_str())).collect();
    let gone = *same && before.iter().any(|id| !now.contains(id.as_str()));
    let changed = !added.is_empty() || gone;
    (added, changed)
}

/// Caches fetched sets in the account's smiley style. A style picked while the fetch ran
/// wins over `read`, the one read alongside it.
fn store_sets(inner: &mut super::Inner, key: (String, String), mut sets: Vec<TwitchSet>, read: SmileyStyle) -> super::TwitchSets {
    smilies::apply(&mut sets, inner.smilies.get(&key.0).copied().unwrap_or(read));
    share_lists(&mut sets);
    let sets = Arc::new(sets);
    let account = key.0.clone();
    inner.twitch_sets.insert(key, (Instant::now(), sets.clone()));
    rebuild_mine(inner, &account);
    sets
}

const SIGNED_OUT: &str = "Sign in to use your Twitch emotes.";

/// The Twitch sets as Twitch lists them, through GQL or Helix. V119-33 A list GQL can't give is asked
/// for through Helix, then through GQL for the account's own channel (Twitch's trouble can sit in
/// one channel). A list with holes says so (`false`): sets that came without their channel get it from
/// one of their emotes, the rest is for [`fill`].
async fn fetch_sets(app: &AppHandle, account: &str, channel_id: &str) -> Result<(Vec<TwitchSet>, bool), String> {
    let http = http(app);
    // V108-C35 Test builds: the hype train mock answers the account's emotes too.
    #[cfg(feature = "mocks")]
    let http = crate::chat::hype_mock::http(app, http);
    let web = gql_token(app, account);
    let gql = async |channel: &str| {
        let (token, client_id) = web.as_ref()?;
        Some(gql::available_emotes(&http, crate::auth::gql_auth(token, client_id), channel).await)
    };
    let helix = async || helix_sets(app, &http, account, channel_id).await;
    let first = match gql(channel_id).await {
        Some(Err(e)) if e.status() == Some(200) => e,
        Some(Ok(mut got)) if !got.whole => {
            find_owners(&http, &mut got.sets).await;
            return Ok((got.sets, false));
        }
        Some(done) => return done.map(|a| (a.sets, true)).map_err(|e| e.to_string()),
        None => return helix().await.ok_or(SIGNED_OUT)?.map(|s| (s, true)).map_err(|e| e.to_string()),
    };
    eprintln!("emotes: GQL has no emote list for {account} in {channel_id}, asking elsewhere: {first}");
    match helix().await {
        Some(Ok(sets)) => return Ok((sets, true)),
        Some(Err(e)) => eprintln!("emotes: nor has Helix: {e}"),
        None => {}
    }
    if channel_id != account
        && let Some(Ok(mut got)) = gql(account).await
    {
        find_owners(&http, &mut got.sets).await;
        return Ok((got.sets, false));
    }
    Err("Twitch couldn’t list your emotes, so they look locked. Try again in a moment.".into())
}

async fn helix_sets(app: &AppHandle, http: &Http, account: &str, channel_id: &str) -> Option<cyex_twitch::Result<Vec<TwitchSet>>> {
    let (token, client_id) = helix_scoped(app, account, "user:read:emotes")?;
    let mut sets = helix::user_emotes(http, crate::auth::helix_auth(&token, &client_id), account, channel_id).await;
    if let Ok(sets) = &mut sets {
        name_owners(http, sets).await;
    }
    Some(sets)
}

/// V119-33 What Twitch's web list left out, from Helix: its list comes in pages, so it isn't waited for.
/// An open menu reads again when it's there.
async fn fill(app: AppHandle, account: String, channel_id: String) {
    let http = http(&app);
    #[cfg(feature = "mocks")]
    let http = crate::chat::hype_mock::http(&app, http);
    let all = match helix_sets(&app, &http, &account, &channel_id).await {
        Some(Ok(all)) => all,
        Some(Err(e)) => return eprintln!("emotes: the holes stay, no list from Helix: {e}"),
        None => return,
    };
    let state = app.state::<Emotes>();
    let mut inner = state.lock();
    let key = (account.clone(), channel_id);
    // Signed out or the tab closed meanwhile.
    let Some((_, had)) = inner.twitch_sets.get(&key) else { return };
    let count = |s: &[TwitchSet]| s.iter().map(|s| s.emotes.len()).sum::<usize>();
    let before = count(had);
    let sets = filled(all, had.as_ref().clone());
    let more = count(&sets) > before;
    let style = inner.smilies.get(&account).copied().unwrap_or(SmileyStyle::Robot);
    store_sets(&mut inner, key, sets, style);
    drop(inner);
    if more {
        let _ = app.emit(MINE_CHANGED, serde_json::json!({ "account": account }));
    }
}

/// V119-33 Helix's list (complete) with what only GQL says: tiers, modifiers, and sets Helix leaves out.
fn filled(mut all: Vec<TwitchSet>, web: Vec<TwitchSet>) -> Vec<TwitchSet> {
    // Helix's sets are a channel's sub emotes of every tier together: the same emotes are the same set.
    let of: HashMap<String, usize> = all.iter().enumerate().flat_map(|(i, s)| s.emotes.iter().map(move |e| (e.id.clone(), i))).collect();
    for w in web {
        let at = all.iter().position(|s| s.id == w.id).or_else(|| w.emotes.iter().find_map(|e| of.get(&e.id).copied()));
        let Some(s) = at.map(|i| &mut all[i]) else {
            all.push(w);
            continue;
        };
        if s.emotes.len() <= w.emotes.len() {
            s.tier = s.tier.or(w.tier);
        }
        s.owner = s.owner.take().or(w.owner);
        let emotes = Arc::make_mut(&mut s.emotes);
        for e in w.emotes.iter() {
            match emotes.iter_mut().find(|x| x.id == e.id && x.name == e.name) {
                Some(x) => x.modifiers.clone_from(&e.modifiers),
                None => emotes.push(e.clone()),
            }
        }
    }
    all
}

/// V119-33 A channel's set that came without its channel: any of its emotes knows it.
async fn find_owners(http: &Http, sets: &mut [TwitchSet]) {
    let first = |s: &TwitchSet| s.emotes.iter().find(|e| matches!(e.kind, gql::EmoteKind::Subscription | gql::EmoteKind::Follower)).map(|e| e.id.clone());
    let ask: Vec<String> = sets.iter().filter(|s| s.owner.as_ref().is_none_or(|o| o.name.is_empty())).filter_map(first).collect();
    if ask.is_empty() {
        return;
    }
    let known = gql::owners_of(http, &ask).await;
    for s in sets.iter_mut().filter(|s| s.owner.as_ref().is_none_or(|o| o.name.is_empty())) {
        if let Some(o) = first(s).and_then(|id| known.get(&id)) {
            s.owner = Some(o.clone());
        }
    }
}

/// V114-M26 Distinct Twitch emote lists kept; past this the rest go unshared.
const TWITCH_LISTS_CAP: usize = 50_000;

/// V114-M26 One copy of each emote list: an account reads mostly the same sets in every
/// channel it opens (and two accounts share Twitch's global ones).
fn share_lists(sets: &mut [TwitchSet]) {
    static LISTS: OnceLock<Pool<Vec<gql::TwitchEmote>>> = OnceLock::new();
    let pool = LISTS.get_or_init(|| Pool::new(TWITCH_LISTS_CAP));
    for s in sets {
        s.emotes = pool.share(&*s.emotes, |_| s.emotes.clone());
    }
}

/// The account's lookup for its own lines, from every channel's sets it has. V114-M26 A
/// set read in many channels is turned into records once (its list is shared, see
/// [`share_lists`]); which channel's copy wins a name was never fixed.
fn rebuild_mine(inner: &mut super::Inner, account: &str) {
    let mut seen = HashSet::new();
    let mine: Vec<EmoteSet> = inner
        .twitch_sets
        .iter()
        .filter(|((a, _), _)| a == account)
        .flat_map(|(_, (_, s))| s.iter())
        .filter(|s| seen.insert(Arc::as_ptr(&s.emotes)))
        .map(|s| {
            let emotes = s.emotes.iter().map(twitch_emote).collect();
            EmoteSet::new(s.id.clone(), Provider::Twitch, Scope::Global, emotes)
        })
        .collect();
    inner
        .mine
        .insert(account.to_owned(), Arc::new(Lookup::build(mine.iter())));
}

/// V107-Mk The account's smiley style: read once a run with the GQL sign-in, Robot without.
/// A failed read answers Robot this time but is not kept, so the next fetch reads again;
/// opening the chat identity reads it too. Test builds with the identity mock set read it
/// there (or nothing, when it is unusable), never from Twitch.
async fn smiley_style(app: &AppHandle, account: &str) -> SmileyStyle {
    if let Some(s) = app.state::<Emotes>().lock().smilies.get(account) {
        return *s;
    }
    let Ok(base) = identity::mock_base(app) else {
        return SmileyStyle::Robot;
    };
    let Some((token, client_id)) = identity::gql(app, account, base.as_deref()) else {
        return SmileyStyle::Robot;
    };
    let auth = crate::auth::gql_auth(&token, &client_id);
    match smilies::smilies(&http(app), auth, base.as_deref()).await {
        Ok(s) => *app.state::<Emotes>().lock().smilies.entry(account.to_owned()).or_insert(s.current),
        Err(e) => {
            eprintln!("emotes: no smiley style for {account}: {e}");
            SmileyStyle::Robot
        }
    }
}

/// V107-Mk A new smiley style: the menu and own lines switch art at once, no refetch.
/// Cached sets always carry the stored style, so the same style again changes nothing.
pub fn set_smiley_style(app: &AppHandle, account: &str, style: SmileyStyle) {
    restyle(&mut app.state::<Emotes>().lock(), account, style);
}

fn restyle(inner: &mut super::Inner, account: &str, style: SmileyStyle) {
    if inner.smilies.insert(account.to_owned(), style) == Some(style) {
        return;
    }
    for ((a, _), (_, sets)) in inner.twitch_sets.iter_mut() {
        if a == account {
            let mut fresh = sets.as_ref().clone();
            smilies::apply(&mut fresh, style);
            share_lists(&mut fresh);
            *sets = Arc::new(fresh);
        }
    }
    rebuild_mine(inner, account);
}

/// Loads the account's Twitch emotes in the background, once per run unless `fresh`.
pub fn mine(app: AppHandle, account: String, channel_id: String, fresh: bool) {
    {
        let state = app.state::<Emotes>();
        let mut inner = state.lock();
        if !fresh && (inner.mine.contains_key(&account) || !inner.mine_loading.insert(account.clone())) {
            return;
        }
    }
    tauri::async_runtime::spawn(async move {
        if let Err(e) = twitch_sets(&app, &account, &channel_id, fresh).await {
            eprintln!("emotes: no Twitch emotes for {account}: {e}");
        }
        app.state::<Emotes>().lock().mine_loading.remove(&account);
    });
}

pub fn twitch_emote(e: &gql::TwitchEmote) -> Emote {
    let mut emote = Emote::new(Provider::Twitch, e.id.clone(), e.name.clone());
    emote.animated = e.animated;
    emote
}

/// Helix only gives owner ids; names come from the public user lookup.
async fn name_owners(http: &Http, sets: &mut [TwitchSet]) {
    let mut ids: Vec<String> = sets
        .iter()
        .filter_map(|s| s.owner.as_ref().map(|o| o.id.clone()))
        .collect();
    ids.sort();
    ids.dedup();
    let Ok(cards) = gql::cards(http, &ids).await else {
        return;
    };
    for s in sets.iter_mut() {
        if let Some(o) = &mut s.owner
            && let Some(c) = cards.iter().find(|c| c.id == o.id)
        {
            o.login.clone_from(&c.login);
            o.name.clone_from(&c.name);
            o.avatar.clone_from(&c.avatar);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyex_twitch::gql::{EmoteKind, TwitchEmote};

    fn sets() -> Vec<TwitchSet> {
        let emote = |id: &str, name: &str| TwitchEmote {
            id: id.into(),
            name: name.into(),
            set_id: "0".into(),
            kind: EmoteKind::Global,
            animated: false,
            modifiers: Vec::new(),
        };
        vec![TwitchSet { id: "0".into(), owner: None, emotes: vec![emote("25", "Kappa"), emote("1", ":)")].into(), tier: None }]
    }

    #[test]
    fn v119_33_holes_are_filled_from_helix() {
        let set = |id: &str, owner: Option<&str>, tier, emotes: &[(&str, &[&str])]| TwitchSet {
            id: id.into(),
            owner: owner.map(|o| gql::EmoteOwner { id: o.into(), login: o.into(), name: o.into(), avatar: None }),
            emotes: emotes
                .iter()
                .map(|(e, m)| TwitchEmote { id: (*e).into(), name: format!("n{e}"), set_id: id.into(), kind: EmoteKind::Subscription, animated: false, modifiers: m.iter().map(|m| (*m).into()).collect() })
                .collect::<Vec<_>>()
                .into(),
            tier,
        };
        // GQL: one set without its channel, the channel's other set missing, one Helix doesn't have.
        let web = vec![set("1", None, Some(2), &[("a", &["BW"])]), set("9", Some("x"), None, &[("z", &[])])];
        let all = vec![set("1", Some("sat"), None, &[("a", &[]), ("b", &[])]), set("2", Some("sat"), None, &[("c", &[])])];
        let got = filled(all, web);
        assert_eq!(got, [set("1", Some("sat"), None, &[("a", &["BW"]), ("b", &[])]), set("2", Some("sat"), None, &[("c", &[])]), set("9", Some("x"), None, &[("z", &[])])]);
    }

    #[test]
    fn v119_33_a_failed_read_keeps_the_last_one() {
        let k = |a: &str, c: &str| (a.to_owned(), c.to_owned());
        let mut kept = HashMap::new();
        assert!(last_read(&kept, &k("me", "1")).is_none());
        let (old, new) = (Instant::now(), Instant::now() + Duration::from_secs(1));
        let (a, b, other) = (Arc::new(sets()), Arc::new(sets()), Arc::new(sets()));
        kept.insert(k("me", "1"), (old, a.clone()));
        kept.insert(k("me", "2"), (new, b.clone()));
        kept.insert(k("alt", "3"), (new + Duration::from_secs(1), other));
        assert!(Arc::ptr_eq(&last_read(&kept, &k("me", "1")).unwrap(), &a), "its own channel first");
        assert!(Arc::ptr_eq(&last_read(&kept, &k("me", "9")).unwrap(), &b), "else the newest");
        assert!(last_read(&kept, &k("nobody", "3")).is_none(), "never another account's");
    }

    #[test]
    fn v108_c35_new_emotes_against_the_last_read() {
        let mut kept = HashMap::new();
        assert_eq!(known_ids(&kept, "me", "1"), None);
        // Nothing known: nothing is new, nothing changed.
        assert_eq!(diff(None, &sets()), (Vec::new(), false));
        let mut old = sets();
        Arc::make_mut(&mut old[0].emotes).truncate(1);
        kept.insert(("me".to_owned(), "2".to_owned()), (Instant::now(), Arc::new(old.clone())));
        // Another channel's read stands in for this one.
        let other = known_ids(&kept, "me", "1").unwrap();
        assert!(!other.0 && other.1.contains("25"));
        let (added, changed) = diff(Some(&other), &sets());
        assert_eq!(added.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), [":)"]);
        assert!(changed);
        // The same list again sends nothing.
        kept.insert(("me".to_owned(), "1".to_owned()), (Instant::now(), Arc::new(sets())));
        let same = known_ids(&kept, "me", "1").unwrap();
        assert!(same.0);
        assert_eq!(diff(Some(&same), &sets()), (Vec::new(), false));
        // One gone from the same channel is a change with nothing new.
        assert_eq!(diff(Some(&same), &old), (Vec::new(), true));
        // But one channel lacking another's emote is not.
        assert_eq!(diff(Some(&other), &old), (Vec::new(), false));
    }

    #[test]
    fn v108_c35g_a_baseline_taken_earlier_outlives_a_refresh() {
        let mut old = sets();
        Arc::make_mut(&mut old[0].emotes).truncate(1);
        let mut kept = HashMap::new();
        kept.insert(("me".to_owned(), "1".to_owned()), (Instant::now(), Arc::new(old)));
        let baseline = known_ids(&kept, "me", "1").unwrap();
        // Something else (the menu) reads the new list into the cache meanwhile.
        kept.insert(("me".to_owned(), "1".to_owned()), (Instant::now(), Arc::new(sets())));
        let live = known_ids(&kept, "me", "1").unwrap();
        // The live cache as baseline finds nothing; the one taken earlier finds the emote.
        assert_eq!(diff(Some(&live), &sets()), (Vec::new(), false));
        let (added, changed) = diff(Some(&baseline), &sets());
        assert_eq!(added.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), [":)"]);
        assert!(changed);
    }

    #[test]
    fn v108_f32_only_the_newest_switch_lands() {
        let mut inner = super::super::Inner::default();
        let (ready, _) = tokio::sync::watch::channel(false);
        inner.channels.insert(
            "c".into(),
            Channel {
                id: "1".into(),
                generation: 3,
                retry: None,
                sets: Vec::new(),
                seventv_user: None,
                seventv_switch: 0,
                cyextv_personal_off: false,
                cyextv_modifiers: Default::default(),
                ffz_badges: Default::default(),
                lookup: Arc::default(),
                whole: false,
                ready,
            },
        );
        let a = next_switch(inner.channels.get_mut("c").unwrap());
        let b = next_switch(inner.channels.get_mut("c").unwrap());
        assert!(inner.live("c", 3).is_some_and(|c| still_newest(c, b)));
        assert!(!inner.live("c", 3).is_some_and(|c| still_newest(c, a)));
        // A rejoin is another generation.
        assert!(inner.live("c", 4).is_none());
    }

    /// V111-14 7TV answering "no account" drops the kept account and set (and their topics),
    /// leaving BTTV's and FFZ's sets.
    #[test]
    fn v111_14_no_7tv_account_clears_the_kept_one() {
        let set = |p, id: &str| Arc::new(EmoteSet::new(id, p, Scope::Channel, Vec::new()));
        let mut c = Channel {
            id: "1".into(),
            generation: 1,
            retry: None,
            sets: vec![set(Provider::Seventv, "s7"), set(Provider::Bttv, "b")],
            seventv_user: Some("u7".into()),
            seventv_switch: 0,
            cyextv_personal_off: false,
            cyextv_modifiers: Default::default(),
            ffz_badges: Default::default(),
            lookup: Arc::default(),
            whole: false,
            ready: tokio::sync::watch::channel(false).0,
        };
        let topics = take_seventv(&mut c);
        assert_eq!(topics, [SevenTopic::User("u7".into()), SevenTopic::Set("s7".into())]);
        assert!(c.seventv_user.is_none());
        assert_eq!(c.sets.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["b"]);
        assert!(take_seventv(&mut c).is_empty());
    }

    fn own(inner: &super::super::Inner, name: &str) -> String {
        inner.mine["me"].get(name).map(|e| e.id.to_string()).unwrap_or_default()
    }

    #[test]
    fn v107_mk_own_smileys_follow_the_style() {
        let mut inner = super::super::Inner::default();
        let key = ("me".to_owned(), "9".to_owned());
        store_sets(&mut inner, key.clone(), sets(), SmileyStyle::Robot);
        assert_eq!(own(&inner, ":)"), "1");

        restyle(&mut inner, "me", SmileyStyle::Glitch);
        assert_eq!(own(&inner, ":)"), "440");
        assert_eq!(own(&inner, "Kappa"), "25");
        // The same style again leaves the cached sets alone.
        let before = inner.twitch_sets[&key].1.clone();
        restyle(&mut inner, "me", SmileyStyle::Glitch);
        assert!(Arc::ptr_eq(&before, &inner.twitch_sets[&key].1));

        // A fetch that read Robot before the pick still lands in Glitch.
        store_sets(&mut inner, ("me".into(), "10".into()), sets(), SmileyStyle::Robot);
        assert!(inner.twitch_sets.values().all(|(_, s)| s.iter().flat_map(|s| s.emotes.iter()).all(|e| e.id != "1")));

        restyle(&mut inner, "me", SmileyStyle::Robot);
        assert_eq!(own(&inner, ":)"), "1");
    }

    #[test]
    fn v114_m26_channels_share_an_accounts_lists_until_one_changes() {
        let mut inner = super::super::Inner::default();
        let a = store_sets(&mut inner, ("me".into(), "1".into()), sets(), SmileyStyle::Robot);
        let b = store_sets(&mut inner, ("me".into(), "2".into()), sets(), SmileyStyle::Robot);
        assert!(Arc::ptr_eq(&a[0].emotes, &b[0].emotes), "one list for both channels");
        let mut other = sets();
        let mut extra = other[0].emotes[0].clone();
        extra.id = "30".into();
        extra.name = "Other".into();
        Arc::make_mut(&mut other[0].emotes).push(extra);
        let c = store_sets(&mut inner, ("me".into(), "3".into()), other, SmileyStyle::Robot);
        let c0 = c.iter().find(|s| s.id == "0").unwrap();
        assert!(!Arc::ptr_eq(&a[0].emotes, &c0.emotes));
        assert_eq!((a[0].emotes.len(), c0.emotes.len()), (2, 3), "the change stays in its channel");
        assert_eq!(own(&inner, "Kappa"), "25");
    }
}
