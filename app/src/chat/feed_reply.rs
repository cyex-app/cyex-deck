//! V114-30 Replying from a feed line (Mentions, custom feeds) into the line's own chat: the
//! room is an account's that still holds the line, the default account's first.

use tauri::{AppHandle, Manager};

use super::{Chat, Identity, RoomKey};
use crate::auth;

/// Rooms of `login` signed in as an account that still hold line `id`, best first: the
/// default account's, then one a view shows, then the rest in a steady order.
fn pick(app: &AppHandle, login: &str, id: &str, only: Option<&str>) -> Option<RoomKey> {
    let default = auth::accounts(app).default_account().map(|a| a.user_id.clone());
    let chat = app.try_state::<Chat>()?;
    let inner = chat.lock();
    let mut keys: Vec<&RoomKey> = inner
        .rooms
        .iter()
        .filter(|(k, e)| {
            k.1 == login
                && matches!(&k.0, Identity::Account(a) if only.is_none_or(|o| o == a))
                && e.room.message(id).is_some()
        })
        .map(|(k, _)| k)
        .collect();
    let shown = |k: &RoomKey| inner.views.values().any(|(v, _)| v == k);
    keys.sort_by_key(|k| {
        let is_default = matches!((&k.0, &default), (Identity::Account(a), Some(d)) if a == d);
        (!is_default, !shown(k), id_of(&k.0))
    });
    keys.first().map(|k| (*k).clone())
}

fn id_of(i: &Identity) -> String {
    match i {
        Identity::Account(a) => a.clone(),
        Identity::Anon => String::new(),
    }
}

/// The account (user id) a reply to line `id` of `login` would go out as, or `None` when no
/// signed-in chat of it still has the line.
pub fn account(app: &AppHandle, login: &str, id: &str) -> Option<String> {
    match pick(app, login, id, None)?.0 {
        Identity::Account(a) => Some(a),
        Identity::Anon => None,
    }
}

/// Sends `text` as a reply to line `id` as `account` (the user id the box named). Refused when
/// that account no longer holds the room with the line, instead of going out as another one.
pub async fn send(app: &AppHandle, login: &str, id: &str, account: &str, text: &str) -> Result<(), String> {
    let key = pick(app, login, id, Some(account)).ok_or("That account no longer has this chat.")?;
    super::run::input_in(app, key, text, Some(id.to_owned())).await
}
