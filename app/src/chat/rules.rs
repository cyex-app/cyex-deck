//! 2.6, F2, F6, C2, V104-01 The user's rules and mentions, built from settings and shared
//! by every room.
//! Twitch blocks (F2) come from each signed-in account when chat starts and after
//! account changes; `/block` and `/unblock` update them right away.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use cyex_chat::rules::Rules;
use cyex_chat::similar::RepeatCheck;
use cyex_settings::Partition;
use cyex_settings::schema::{Chat as ChatSettings, Highlights};
use cyex_twitch::blocks::BlockedUser;
use cyex_twitch::gql;
use tauri::{AppHandle, Manager};

use super::Chat;
use super::blocks::Refused;
use crate::settings::Settings;

#[derive(Default)]
pub struct RuleState {
    rules: Mutex<Arc<Rules>>,
    /// Blocked user ids per account.
    blocked: Mutex<Vec<(String, HashSet<String>)>>,
}

/// V118-S2 The lists as last read, by account: the first chats load before Twitch has answered,
/// and showed people blocked long ago. User ids only; an account that signs out leaves the file.
const KEPT: &str = "blocked-people.json";

fn kept_file(app: &AppHandle) -> Option<PathBuf> {
    crate::paths::local(app).ok().map(|l| l.join(KEPT))
}

/// The kept lists of the accounts in `signed_in`; none when there is no file or it doesn't read.
fn kept(file: &Path, signed_in: &[String]) -> Vec<(String, HashSet<String>)> {
    let lists: BTreeMap<String, HashSet<String>> =
        std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    lists.into_iter().filter(|(a, _)| signed_in.contains(a)).collect()
}

fn keep(file: &Path, lists: &[(String, HashSet<String>)]) -> std::io::Result<()> {
    let sorted: BTreeMap<&str, BTreeSet<&str>> =
        lists.iter().map(|(a, ids)| (a.as_str(), ids.iter().map(String::as_str).collect())).collect();
    let json = serde_json::to_vec(&sorted)?;
    if std::fs::read(file).is_ok_and(|old| old == json) {
        return Ok(());
    }
    cyex_settings::write_atomic(file, &json)
}

/// After the lists changed: kept for the next start, and new rules for every room.
fn changed(app: &AppHandle) {
    let lists = app.state::<RuleState>().blocked.lock().unwrap_or_else(|p| p.into_inner()).clone();
    if let Some(Err(e)) = kept_file(app).map(|f| keep(&f, &lists)) {
        eprintln!("chat: block lists not kept: {e}");
    }
    rebuild(app);
}

pub fn init(app: &AppHandle) {
    let signed_in: Vec<String> = crate::auth::accounts(app).list.into_iter().map(|a| a.user_id).collect();
    let blocked = kept_file(app).map(|f| kept(&f, &signed_in)).unwrap_or_default();
    app.manage(RuleState { blocked: Mutex::new(blocked), ..RuleState::default() });
    rebuild(app);
    load_blocked(app.clone());
}

/// The rules rooms use right now.
pub fn current(app: &AppHandle) -> Arc<Rules> {
    let state = app.state::<RuleState>();
    let rules = state.rules.lock().unwrap_or_else(|p| p.into_inner());
    rules.clone()
}

/// After settings or the block lists changed: new rules for every room.
pub fn rebuild(app: &AppHandle) {
    let settings = app.state::<Settings>();
    let h: Highlights = settings.read(Partition::Highlights);
    let c: ChatSettings = settings.read(Partition::Chat);
    let mut rules = Rules::new(&h);
    rules.repeat = c.repeats.then(|| RepeatCheck {
        threshold: f32::from(c.repeat_similarity) / 100.0,
        min: 2,
    });
    rules.plain_names = c.plain_names;
    rules.gifts_each = c.gift_subs == cyex_settings::schema::GiftSubs::Each;
    let state = app.state::<RuleState>();
    let blocked: HashSet<String> = state
        .blocked
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .flat_map(|(_, ids)| ids.iter().cloned())
        .collect();
    rules.set_blocked(blocked);
    // V116-13 Lines of any signed-in account are never a global mention (as in `chat::global`).
    rules.set_own_ids(crate::auth::accounts(app).list.iter().map(|a| a.user_id.clone()).collect());
    let rules = Arc::new(rules);
    let old = std::mem::replace(&mut *state.rules.lock().unwrap_or_else(|p| p.into_inner()), rules.clone());
    // V118-31 The unread count leaves out whispers of hidden people.
    if !old.hides_same(&rules) {
        crate::whispers::hidden_changed(app);
    }
    if let Some(chat) = app.try_state::<Chat>() {
        for entry in chat.lock().rooms.values_mut() {
            let back = entry.room.set_rules(rules.clone());
            if !back.is_empty() {
                super::queue(entry, back, &chat.wake);
            }
        }
    }
    if !old.same_people(&rules) {
        drop_hidden(app, &rules);
    }
}

/// V110-C59 Live state and category for rule conditions, after each live check.
pub fn note_live(app: &AppHandle, channels: &[gql::ChannelInfo]) {
    let Some(chat) = app.try_state::<Chat>() else { return };
    for entry in chat.lock().rooms.values_mut() {
        if let Some(c) = channels.iter().find(|c| c.login == entry.room.login) {
            entry.room.set_stream(c.stream.is_some(), c.stream.as_ref().and_then(|s| s.game.as_deref()));
        }
    }
}

/// V110-C59 A new room starts with what the last live check said.
pub fn stream_into(app: &AppHandle, room: &mut cyex_chat::Room) {
    if let Some(c) = crate::tabs::live::snapshot(app).into_iter().find(|c| c.login == room.login) {
        room.set_stream(c.stream.is_some(), c.stream.as_ref().and_then(|s| s.game.as_deref()));
    }
}

/// F2 Every signed-in account's block list, Helix first, else GQL.
pub fn load_blocked(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let before = app.state::<RuleState>().blocked.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let mut read = Vec::new();
        for id in crate::auth::accounts(&app).list.iter().map(|a| a.user_id.clone()) {
            let list = match super::blocks::read(&app, &id).await {
                Ok(list) => Some(list.into_iter().map(|u| u.id).collect()),
                Err(Refused::NoSignIn) => None,
                Err(Refused::Twitch(e)) => {
                    eprintln!("chat: no block list for {id}: {e}");
                    None
                }
            };
            read.push((id, list));
        }
        {
            let state = app.state::<RuleState>();
            let mut now = state.blocked.lock().unwrap_or_else(|p| p.into_inner());
            *now = merged(read, &before, &now);
        }
        changed(&app);
    });
}

type Lists = Vec<(String, HashSet<String>)>;

/// The lists after a read of every signed-in account. V118-32 An account that couldn't be read keeps
/// the list it had, so nobody blocked comes back for one failed read; V118-105 nor for a sign-in
/// that isn't there yet (its token ran out overnight, the keyring still locked). V118-105 What was
/// blocked or unblocked in the app during the read (`before` to `now`) stays done.
fn merged(read: Vec<(String, Option<HashSet<String>>)>, before: &Lists, now: &Lists) -> Lists {
    let of = |lists: &Lists, id: &str| lists.iter().find(|(a, _)| a == id).map(|(_, ids)| ids.clone());
    read.into_iter()
        .filter_map(|(id, list)| {
            let current = of(now, &id);
            let Some(mut list) = list else { return current.map(|ids| (id, ids)) };
            let was = of(before, &id).unwrap_or_default();
            let is = current.unwrap_or_default();
            list.extend(is.difference(&was).cloned());
            list.retain(|u| is.contains(u) || !was.contains(u));
            Some((id, list))
        })
        .collect()
}

/// V118-79, V119-10 Who is hidden or blocked changed (by hand, or the lists came after the history):
/// their lines go from every chat, closed (parked) ones too, and from the feeds.
fn drop_hidden(app: &AppHandle, rules: &Rules) {
    if let Some(chat) = app.try_state::<Chat>() {
        let mut inner = chat.lock();
        for entry in inner.rooms.values_mut() {
            let gone = entry.room.drop_hidden(rules);
            if !gone.is_empty() {
                super::queue(entry, gone, &chat.wake);
            }
        }
        for room in inner.parked.rooms_mut() {
            room.drop_hidden(rules);
        }
    }
    super::feeds::drop_hidden(app, rules);
    super::search::forget(app);
}

/// V118-32 The list Settings just read, for the rules too (blocked on twitch.tv meanwhile).
pub fn note_list(app: &AppHandle, account: &str, list: &[BlockedUser]) {
    let ids: HashSet<String> = list.iter().map(|u| u.id.clone()).collect();
    {
        let state = app.state::<RuleState>();
        let mut lists = state.blocked.lock().unwrap_or_else(|p| p.into_inner());
        match lists.iter_mut().find(|(a, _)| a == account) {
            Some((_, old)) if *old == ids => return,
            Some((_, old)) => *old = ids,
            None => lists.push((account.to_owned(), ids)),
        }
    }
    changed(app);
}

/// `/block` or `/unblock` went through.
pub fn note_block(app: &AppHandle, account: &str, target: &str, blocked: bool) {
    {
        let state = app.state::<RuleState>();
        let mut lists = state.blocked.lock().unwrap_or_else(|p| p.into_inner());
        let pos = lists.iter().position(|(a, _)| a == account).unwrap_or_else(|| {
            lists.push((account.to_owned(), HashSet::new()));
            lists.len() - 1
        });
        if blocked {
            lists[pos].1.insert(target.to_owned());
        } else {
            lists[pos].1.remove(target);
        }
    }
    changed(app);
}

/// Some signed-in account blocks this user.
pub fn is_blocked(app: &AppHandle, user_id: &str) -> bool {
    let state = app.state::<RuleState>();
    let lists = state.blocked.lock().unwrap_or_else(|p| p.into_inner());
    lists.iter().any(|(_, ids)| ids.contains(user_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn v118_105_an_account_that_cant_be_read_keeps_its_blocks() {
        let had: Lists = vec![("1".into(), set(&["7", "8"])), ("2".into(), set(&["9"]))];
        // 1 has no sign-in ready, 2 was read, 3 is new, and an account signed out since goes.
        let now = merged(vec![("1".into(), None), ("2".into(), Some(set(&["5"])))], &had, &had);
        assert_eq!(now, vec![("1".into(), set(&["7", "8"])), ("2".into(), set(&["5"]))], "9 was unblocked on Twitch");
        assert_eq!(merged(vec![("3".into(), None), ("2".into(), None)], &had, &had), vec![("2".into(), set(&["9"]))]);
    }

    #[test]
    fn v118_105_a_block_made_during_the_read_stays() {
        let before: Lists = vec![("1".into(), set(&["7", "8"]))];
        // Meanwhile 5 was blocked and 8 unblocked here; Twitch's answer is from before that.
        let now: Lists = vec![("1".into(), set(&["7", "5"]))];
        assert_eq!(merged(vec![("1".into(), Some(set(&["7", "8", "6"])))], &before, &now), vec![("1".into(), set(&["7", "5", "6"]))]);
        let first: Lists = vec![("1".into(), set(&["5"]))];
        assert_eq!(merged(vec![("1".into(), Some(set(&["7"])))], &vec![], &first), vec![("1".into(), set(&["5", "7"]))]);
    }

    #[test]
    fn v118_s2_the_last_block_lists_are_there_at_the_next_start() {
        let dir = std::env::temp_dir().join(format!("cyex-blocked-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(KEPT);
        let both = ["1".to_owned(), "2".to_owned()];
        assert!(kept(&file, &both).is_empty(), "a first start");
        let lists = vec![("1".to_owned(), HashSet::from(["7".to_owned(), "8".to_owned()])), ("2".to_owned(), HashSet::new())];
        keep(&file, &lists).unwrap();
        assert_eq!(kept(&file, &both), lists);
        // Signed out meanwhile: that list isn't used, and goes with the next save.
        assert!(kept(&file, &both[1..]).iter().all(|(a, _)| a == "2"));
        keep(&file, &lists[1..]).unwrap();
        assert!(!std::fs::read_to_string(&file).unwrap().contains('7'));
        std::fs::write(&file, "{ \"1\": [\"7\"").unwrap();
        assert!(kept(&file, &both).is_empty(), "cut short: as without one");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
