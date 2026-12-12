//! V110-U68 Badge drops at run time: which live channels can earn a wanted badge (focus
//! goes to the best one, `watch.rs`), helper channels found when none in the list can,
//! looked for again after 30 minutes and shown as "For a badge", and what the inventory says
//! was earned. V114-49: up to 10 helpers per campaign (5 per search), kept across restarts
//! (`helpers.rs`), let go after 10 minutes offline or on another game, and "Add channels"
//! looks for one badge now (`find_now`).

use cyex_miner::badges::{self as core, Badge, Helper, StreamInfo};
use cyex_settings::schema::Miner as MinerSettings;
use cyex_twitch::gql::drops::Inventory;
use cyex_twitch::gql::miner as gm;
use cyex_twitch::gql::{self as gql, StreamFilter};
use tauri::{AppHandle, Manager};

use super::log::{self, LogKind};
use super::{State, gql_auth, http, lock, now_ms};
use crate::cards::{self, Card, Kind as CardKind};
use crate::toasts::Open;

/// Channels a directory search looks at.
const DIRECTORY_FIRST: usize = 30;
/// Earned badges kept for the view.
const EARNED_MAX: usize = 200;
/// Minutes in a row a helper's stream can't be reached before it is let go.
pub(super) const HELPER_FAILS: u32 = 3;
/// Campaigns looked for per channel refresh; the rest wait for the next one.
const FIND_PER_ROUND: usize = 3;

fn now_secs() -> i64 {
    now_ms() / 1000
}

/// What badges care about in a channel.
fn info(c: &super::Chan) -> StreamInfo<'_> {
    StreamInfo {
        channel_id: &c.id,
        login: &c.login,
        live: c.stream.is_some(),
        game_id: c
            .stream
            .as_ref()
            .and_then(|s| s.game.as_ref())
            .map(|g| g.0.as_str()),
        campaigns: &c.campaigns,
    }
}

/// The badge targets now: channel ids that earn a wanted badge (list first, helpers after,
/// streams playing here left out), and a stream playing here that earns one, if any.
pub(super) struct Targets {
    pub ids: Vec<String>,
    pub playing: Option<(String, String)>,
}

pub(super) fn targets(st: &State, s: &MinerSettings) -> Targets {
    let wanted = core::wanted(&st.badges, s, now_secs());
    let mut out = Targets {
        ids: Vec::new(),
        playing: None,
    };
    if wanted.is_empty() {
        return out;
    }
    for c in &st.channels {
        let Some(b) = core::target_badge(&info(c), &wanted) else {
            continue;
        };
        if st.watching.contains(&c.id) {
            out.playing.get_or_insert((c.id.clone(), b.campaign_id.clone()));
        } else {
            out.ids.push(c.id.clone());
        }
    }
    out
}

/// Some badge is wanted and still open.
pub(super) fn wanted_any(app: &AppHandle, s: &MinerSettings) -> bool {
    !core::wanted(&lock(app).badges, s, now_secs()).is_empty()
}

/// The campaign a channel would earn for, of the wanted ones.
pub(super) fn campaign_of(st: &State, s: &MinerSettings, channel_id: &str) -> Option<String> {
    let wanted = core::wanted(&st.badges, s, now_secs());
    let c = st.channels.iter().find(|c| c.id == channel_id)?;
    core::target_badge(&info(c), &wanted).map(|b| b.campaign_id.clone())
}

/// The badge by campaign, for log lines.
pub(super) fn name_of(st: &State, campaign_id: &str) -> String {
    core::current(&st.badges, campaign_id).map_or_else(String::new, |b| b.name.clone())
}

/// When a badge that waits is looked for again: the earliest retry of a wanted campaign no
/// live channel can earn. None while one is being earned.
pub(super) fn retry_at(st: &State, s: &MinerSettings, now: i64) -> Option<i64> {
    if st.focus.is_some() {
        return None;
    }
    core::wanted(&st.badges, s, now)
        .iter()
        .filter_map(|b| st.helper_tried.get(&b.campaign_id))
        .map(|t| t + core::RETRY_SECS)
        .min()
}

/// Helpers as (id, login, name) for the channel list, after the list's own channels.
pub(super) fn helper_channels(st: &State) -> Vec<(String, String, String)> {
    st.helpers
        .iter()
        .map(|h| (h.channel_id.clone(), h.login.clone(), h.login.clone()))
        .collect()
}

/// Helpers to let go of now. V114-49 With the miner off or no account none: the kept ones
/// stay (memory and file) for when it is on again; `set_account` swaps them with the account.
fn helper_drops(st: &mut State, s: &MinerSettings, now: i64) -> Vec<String> {
    if !s.enabled || st.account.is_none() {
        return Vec::new();
    }
    let mut drop = core::helpers_to_drop(&st.helpers, &st.badges, s, now, st.badges_loaded);
    let mut helpers = std::mem::take(&mut st.helpers);
    for h in &mut helpers {
        let c = st.channels.iter().find(|c| c.id == h.channel_id);
        let live = c.is_some_and(|c| c.stream.is_some());
        let offline = h.offline_too_long(live, now);
        let game = c.and_then(|c| c.stream.as_ref()).and_then(|s| s.game.as_ref()).map(|g| g.0.as_str());
        let off_game = live
            && core::current(&st.badges, &h.campaign_id).is_some_and(|b| !core::game_fits(b, game));
        let failing = c.is_some_and(|c| c.fails >= HELPER_FAILS);
        if (offline || off_game || failing) && !drop.contains(&h.channel_id) {
            drop.push(h.channel_id.clone());
        }
    }
    st.helpers = helpers;
    drop
}

/// Lets go of helpers no longer needed: badge earned, campaign over or unpicked, offline for
/// 10 minutes, on another game (V114-49), or unreachable.
pub(super) fn prune(app: &AppHandle, s: &MinerSettings) {
    let gone: Vec<(String, String)> = {
        let mut st = lock(app);
        let now = now_secs();
        let drop = helper_drops(&mut st, s, now);
        let mut gone = Vec::new();
        for id in drop {
            if let Some(c) = st.channels.iter().find(|c| c.id == id)
                && c.fails >= HELPER_FAILS
            {
                st.helper_skip.insert(id.clone());
            }
            if let Some(i) = st.helpers.iter().position(|h| h.channel_id == id) {
                let h = st.helpers.remove(i);
                gone.push((h.login, id));
            }
        }
        let kept: std::collections::HashSet<String> =
            st.helpers.iter().map(|h| h.channel_id.clone()).collect();
        st.channels
            .retain(|c| c.helper_for.is_none() || kept.contains(&c.id));
        let slots: Vec<String> = st
            .slots
            .iter()
            .filter(|id| st.channels.iter().any(|c| &c.id == *id))
            .cloned()
            .collect();
        st.slots = slots;
        gone
    };
    for (login, _) in &gone {
        log::add(
            app,
            LogKind::Badge,
            Some(login),
            "Not needed for a badge anymore.",
        );
    }
    if !gone.is_empty() {
        super::helpers::save(app);
        super::watch::topics(app);
        super::emit_status(app);
    }
}

/// Looks for helper channels for every wanted badge that nothing live in the list can
/// earn, when its retry is due.
pub(super) async fn find(app: &AppHandle, account: &str, s: &MinerSettings) {
    let now = now_secs();
    let due: Vec<Badge> = {
        let mut st = lock(app);
        let wanted: Vec<Badge> = core::wanted(&st.badges, s, now).into_iter().cloned().collect();
        let mut due = Vec::new();
        for b in wanted {
            let live = st.channels.iter().any(|c| core::is_target(&info(c), &b));
            let adds = st.helper_adds.get(&b.campaign_id).copied().unwrap_or(0);
            let room = core::helpers_wanted(&st.helpers, &b.campaign_id, adds, s);
            if live || room == 0 || !core::retry_due(st.helper_tried.get(&b.campaign_id).copied(), now) {
                continue;
            }
            if due.len() >= FIND_PER_ROUND {
                break;
            }
            st.helper_tried.insert(b.campaign_id.clone(), now);
            due.push(b);
        }
        due
    };
    if due.is_empty() {
        return;
    }
    let Some((token, client_id)) = crate::auth::gql_token(app, account) else {
        return;
    };
    let mut added = false;
    for (i, b) in due.into_iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        }
        let room = {
            let st = lock(app);
            let adds = st.helper_adds.get(&b.campaign_id).copied().unwrap_or(0);
            core::helpers_wanted(&st.helpers, &b.campaign_id, adds, s)
        };
        added |= !add_for(app, &token, &client_id, &b, room).await.is_empty();
    }
    if added {
        super::helpers::save(app);
        super::channels::nudge(app);
    }
}

/// Finds up to `room` live channels not known yet that can earn `b` and keeps them as
/// helpers. Returns their logins.
async fn add_for(app: &AppHandle, token: &str, client_id: &str, b: &Badge, room: usize) -> Vec<String> {
    if room == 0 {
        return Vec::new();
    }
    // V114-49 The account the search began for: helpers belong to it.
    let account = lock(app).account.clone();
    let found = candidates(app, b).await;
    let known: Vec<String> = {
        let st = lock(app);
        st.channels
            .iter()
            .map(|c| c.id.clone())
            .chain(st.helpers.iter().map(|h| h.channel_id.clone()))
            .chain(st.helper_skip.iter().cloned())
            .collect()
    };
    let fresh: Vec<(String, String)> = found.into_iter().filter(|(id, _)| !known.contains(id)).collect();
    if fresh.is_empty() {
        return Vec::new();
    }
    let ids: Vec<String> = fresh.iter().map(|f| f.0.clone()).collect();
    let running = match super::source::channels(app, &http(app), gql_auth(token, client_id), &ids).await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("miner: badge channels: {e}");
            return Vec::new();
        }
    };
    let now = now_secs();
    let picked: Vec<(String, String)> = {
        let mut st = lock(app);
        if st.account != account {
            return Vec::new();
        }
        let picked = pick_new(&mut st.helpers, fresh, &running, &b.campaign_id, room, now);
        *st.helper_adds.entry(b.campaign_id.clone()).or_default() += picked.len() as u32;
        picked
    };
    for (_, login) in &picked {
        log::add(
            app,
            LogKind::Badge,
            Some(login),
            format!("Found for the {}.", core::phrase(&b.name)),
        );
    }
    picked.into_iter().map(|p| p.1).collect()
}

/// V114-49 Keeps up to `room` of the `fresh` channels that run `campaign` as helpers, read
/// under the lock: ones kept meanwhile (the finder and "Add channels" race) are skipped and
/// the cap is checked again.
fn pick_new(
    helpers: &mut Vec<Helper>,
    fresh: Vec<(String, String)>,
    running: &[(String, Vec<String>)],
    campaign: &str,
    room: usize,
    now: i64,
) -> Vec<(String, String)> {
    let room = room.min(core::helper_room(helpers, campaign));
    let picked: Vec<(String, String)> = fresh
        .into_iter()
        .filter(|(id, _)| !helpers.iter().any(|h| h.channel_id == *id && h.campaign_id == campaign))
        .filter(|(id, _)| running.iter().any(|(c, camps)| c == id && camps.iter().any(|x| x == campaign)))
        .take(room)
        .collect();
    for (id, login) in &picked {
        helpers.push(Helper::new(id, login, campaign, now));
    }
    picked
}

/// V114-49 "Add channels": looks for live channels for one badge now, past the finder's
/// timer and session count (still 10 per campaign), and picks the badge when auto is off.
/// The logins added, or what to tell the user.
pub(crate) async fn find_now(app: &AppHandle, campaign_id: &str) -> Result<Vec<String>, String> {
    let Some((_, token, client_id)) = super::signed_in(app) else {
        return Err("Sign in to mine.".into());
    };
    let now = now_secs();
    let (b, room) = {
        let st = lock(app);
        let Some(b) = core::current(&st.badges, campaign_id).cloned() else {
            return Err("That badge isn’t running anymore.".into());
        };
        if b.earned {
            return Err(format!("The {} is earned already.", core::phrase(&b.name)));
        }
        if !b.open(now) {
            return Err("That badge isn’t running anymore.".into());
        }
        let room = core::helper_room(&st.helpers, campaign_id);
        (b, room)
    };
    if room == 0 {
        return Err(format!(
            "The {} has {} channels already.",
            core::phrase(&b.name),
            core::HELPERS_PER_CAMPAIGN
        ));
    }
    let added = add_for(app, &token, &client_id, &b, room).await;
    lock(app).helper_tried.insert(campaign_id.to_owned(), now);
    if added.is_empty() {
        return Err(format!(
            "Nothing live that isn’t in your list can earn the {} right now.",
            core::phrase(&b.name)
        ));
    }
    let s = super::settings(app);
    if !s.badges.wants(campaign_id) {
        let _ = app
            .state::<crate::settings::Settings>()
            .update::<MinerSettings>(app, cyex_settings::Partition::Miner, |m| m.badges.pick(campaign_id, true));
    }
    super::helpers::save(app);
    super::channels::nudge(app);
    super::emit_status(app);
    Ok(added)
}

/// Live channels that may earn `b`: its allow list, else its game's directory by viewers.
async fn candidates(app: &AppHandle, b: &Badge) -> Vec<(String, String)> {
    if let Some(mocked) = super::source::mock_helpers(app) {
        return mocked;
    }
    let http = http(app);
    if !b.allowed.is_empty() {
        let logins: Vec<String> = b.allowed.iter().take(100).map(|a| a.login.clone()).collect();
        return match gm::streams_by_logins(&http, &logins).await {
            Ok(found) => found
                .into_iter()
                .filter(|c| {
                    c.stream.as_ref().is_some_and(|s| {
                        b.game_id.is_empty() || s.game.as_ref().is_some_and(|g| g.0 == b.game_id)
                    })
                })
                .take(DIRECTORY_FIRST)
                .map(|c| (c.id, c.login))
                .collect(),
            Err(e) => {
                eprintln!("miner: badge allow list: {e}");
                Vec::new()
            }
        };
    }
    if b.game_slug.is_empty() {
        return Vec::new();
    }
    let filter = StreamFilter::default();
    match gql::category(&http, gql::Auth::PUBLIC, &b.game_slug, &filter, None).await {
        Ok(Some(cat)) => cat
            .streams
            .items
            .into_iter()
            .filter(|c| c.stream.as_ref().is_some_and(|s| !s.rerun))
            .take(DIRECTORY_FIRST)
            .map(|c| (c.id, c.login))
            .collect(),
        Ok(None) => Vec::new(),
        Err(e) => {
            eprintln!("miner: badge directory: {e}");
            Vec::new()
        }
    }
}

/// The inventory's progress and earned rewards, applied to the badges; earned ones get a
/// log line and a card.
pub(super) fn apply_inventory(app: &AppHandle, inv: &Inventory) {
    let now = now_secs();
    let s = super::settings(app);
    let newly = {
        let mut st = lock(app);
        let added = core::add_from_inventory(&mut st.badges, inv, now);
        if !added.is_empty() {
            eprintln!("miner: {} badge(s) from the inventory", added.len());
        }
        let focus = st.focus.clone();
        let watched: Vec<(String, String, Vec<String>)> = st
            .channels
            .iter()
            .filter(|c| st.slots.contains(&c.id) || st.watching.contains(&c.id))
            .map(|c| (c.id.clone(), c.name.clone(), c.campaigns.clone()))
            .collect();
        let channel = |campaign: &str| {
            if let Some((ch, camp)) = &focus
                && camp == campaign
            {
                return watched
                    .iter()
                    .find(|w| &w.0 == ch)
                    .map(|w| (w.0.clone(), w.1.clone()));
            }
            watched
                .iter()
                .find(|w| w.2.iter().any(|c| c == campaign))
                .map(|w| (w.0.clone(), w.1.clone()))
        };
        let mut badges = std::mem::take(&mut st.badges);
        let newly = core::apply_inventory(&mut badges, inv, now, channel);
        st.badges = badges;
        st.earned.extend(newly.iter().cloned());
        let over = st.earned.len().saturating_sub(EARNED_MAX);
        st.earned.drain(..over);
        newly
    };
    for e in &newly {
        let text = match &e.channel {
            Some(ch) => format!("Earned the {} watching {ch}.", core::phrase(&e.name)),
            None => format!("Earned the {}.", core::phrase(&e.name)),
        };
        log::add(app, LogKind::Badge, e.channel.as_deref(), text);
        let body = if e.game.is_empty() {
            e.name.clone()
        } else {
            format!("{}\n{}", e.name, e.game)
        };
        let image = (!e.image.is_empty()).then(|| e.image.clone());
        cards::show(
            app,
            Card {
                kind: CardKind::Drop,
                title: "Badge earned".into(),
                text: body,
                image,
                open: Open::Drops,
            },
        );
    }
    if !newly.is_empty() {
        prune(app, &s);
    }
}

/// A minute for a helper failed or worked: unreachable ones go after a few tries.
pub(super) fn reached(app: &AppHandle, channel_id: &str, ok: bool) {
    let mut st = lock(app);
    if let Some(c) = st.channels.iter_mut().find(|c| c.id == channel_id) {
        c.fails = if ok { 0 } else { c.fails + 1 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(id: &str, camp: &str) -> Helper {
        Helper::new(id, id, camp, 0)
    }

    #[test]
    fn v114_49_kept_helpers_are_not_let_go_with_the_miner_off_or_without_an_account() {
        let mut st = State {
            account: Some("me".into()),
            helpers: vec![kept("1", "c")],
            ..State::default()
        };
        let mut s = MinerSettings {
            enabled: false,
            ..MinerSettings::default()
        };
        assert!(helper_drops(&mut st, &s, 1_000).is_empty());
        s.enabled = true;
        st.account = None;
        assert!(helper_drops(&mut st, &s, 1_000).is_empty());
        assert_eq!(st.helpers.len(), 1);
        // On, with a loaded campaign list that has no such campaign: let go for real.
        st.account = Some("me".into());
        st.badges_loaded = true;
        assert_eq!(helper_drops(&mut st, &s, 1_000), ["1"]);
    }

    #[test]
    fn v114_49_a_search_skips_helpers_kept_meanwhile_and_checks_the_cap_again() {
        let running = |ids: &[&str]| -> Vec<(String, Vec<String>)> {
            ids.iter().map(|i| ((*i).to_owned(), vec!["c".to_owned()])).collect()
        };
        let fresh = |ids: &[&str]| -> Vec<(String, String)> {
            ids.iter().map(|i| ((*i).to_owned(), format!("l{i}"))).collect()
        };
        let mut helpers = vec![kept("1", "c")];
        let got = pick_new(&mut helpers, fresh(&["1", "2"]), &running(&["1", "2"]), "c", 5, 0);
        assert_eq!(got, [("2".to_owned(), "l2".to_owned())]);
        assert_eq!(helpers.len(), 2);
        // The same ids again (the other search finished second): nothing twice.
        assert!(pick_new(&mut helpers, fresh(&["1", "2"]), &running(&["1", "2"]), "c", 5, 0).is_empty());
        // The cap holds even when `room` was read before others were added.
        let mut full: Vec<Helper> = (0..9).map(|i| kept(&format!("h{i}"), "c")).collect();
        let got = pick_new(&mut full, fresh(&["x", "y", "z"]), &running(&["x", "y", "z"]), "c", 5, 0);
        assert_eq!(got.len(), 1);
        assert_eq!(full.len(), 10);
    }
}
