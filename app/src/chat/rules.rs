//! 2.6, F2, F6, C2, V104-01 The user's rules and mentions, built from settings and shared
//! by every room.
//! Twitch blocks (F2) come from each signed-in account when chat starts and after
//! account changes; `/block` and `/unblock` update them right away.

use std::collections::HashSet;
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

pub fn init(app: &AppHandle) {
    app.manage(RuleState::default());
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
            entry.room.set_rules(rules.clone());
        }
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
        let mut lists = Vec::new();
        for id in crate::auth::accounts(&app).list.iter().map(|a| a.user_id.clone()) {
            match super::blocks::read(&app, &id).await {
                Ok(list) => lists.push((id, list.into_iter().map(|u| u.id).collect())),
                Err(Refused::NoSignIn) => {}
                // V118-32 The list read before stays, so nobody blocked comes back for one failed read.
                Err(Refused::Twitch(e)) => {
                    eprintln!("chat: no block list for {id}: {e}");
                    let state = app.state::<RuleState>();
                    let old = state.blocked.lock().unwrap_or_else(|p| p.into_inner());
                    lists.extend(old.iter().find(|(a, _)| *a == id).cloned());
                }
            }
        }
        *app.state::<RuleState>()
            .blocked
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = lists;
        rebuild(&app);
    });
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
    rebuild(app);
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
    rebuild(app);
}

/// Some signed-in account blocks this user.
pub fn is_blocked(app: &AppHandle, user_id: &str) -> bool {
    let state = app.state::<RuleState>();
    let lists = state.blocked.lock().unwrap_or_else(|p| p.into_inner());
    lists.iter().any(|(_, ids)| ids.contains(user_id))
}
