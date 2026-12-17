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
use cyex_twitch::{gql, helix};
use tauri::{AppHandle, Manager};

use super::Chat;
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
    *state.rules.lock().unwrap_or_else(|p| p.into_inner()) = rules.clone();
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
        let http = app.state::<crate::auth::Auth>().http.clone();
        let mut lists = Vec::new();
        for id in crate::auth::accounts(&app).list.iter().map(|a| a.user_id.clone()) {
            // V111-47 Helix first; the list comes over GQL when there is no Helix sign-in or
            // Helix refused the token (needs::use_gql), not on any other Helix error.
            let helix_ids = if let Some((token, client_id)) =
                crate::auth::helix_scoped(&app, &id, "user:read:blocked_users")
            {
                let auth = crate::auth::helix_auth(&token, &client_id);
                Some(helix::blocks::blocked_ids(&http, auth, &id).await)
            } else {
                None
            };
            let ids = match helix_ids {
                Some(Ok(ids)) => Ok(ids),
                failed => {
                    let err = failed.and_then(Result::err);
                    let gql = crate::auth::gql_token(&app, &id)
                        .filter(|_| crate::needs::use_gql(err.as_ref().map(|e| e.status())));
                    match (gql, err) {
                        (Some((token, client_id)), _) => {
                            let auth = crate::auth::gql_auth(&token, &client_id);
                            gql::blocks::blocked_ids(&http, auth).await
                        }
                        (None, Some(e)) => Err(e),
                        (None, None) => continue,
                    }
                }
            };
            match ids {
                Ok(ids) => lists.push((id, ids.into_iter().collect())),
                Err(e) => eprintln!("chat: no block list for {id}: {e}"),
            }
        }
        *app.state::<RuleState>()
            .blocked
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = lists;
        rebuild(&app);
    });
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
