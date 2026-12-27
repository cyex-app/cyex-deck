//! 1.40 For accounts with only a Helix sign-in: the emotes they can use
//! (`user:read:emotes`), their name color (`user:manage:chat_color`) and, for M11,
//! sending a message to learn its id (`user:write:chat`).

use std::collections::HashMap;

use serde::Deserialize;

use super::{Auth, get, post};
use crate::gql::{EmoteKind, EmoteOwner, EmoteSet, TwitchEmote};
use crate::http::{empty, json};
use crate::{Error, Http, Result};

const MAX_PAGES: usize = 30;

#[derive(Deserialize)]
struct Page {
    data: Vec<RawEmote>,
    #[serde(default)]
    pagination: Pagination,
}

#[derive(Default, Deserialize)]
struct Pagination {
    cursor: Option<String>,
}

#[derive(Deserialize)]
struct RawEmote {
    id: String,
    name: String,
    emote_type: String,
    emote_set_id: String,
    #[serde(default)]
    owner_id: String,
    #[serde(default)]
    format: Vec<String>,
}

/// Every emote the user can use, grouped into sets. `broadcaster_id` adds that channel's
/// follower emotes. Owners carry only their id; names are for the caller to fill in.
pub async fn user_emotes(
    http: &Http,
    auth: Auth<'_>,
    user_id: &str,
    broadcaster_id: &str,
) -> Result<Vec<EmoteSet>> {
    let mut raw = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut req = get(http, auth, "/chat/emotes/user").query(&[("user_id", user_id)]);
        if !broadcaster_id.is_empty() {
            req = req.query(&[("broadcaster_id", broadcaster_id)]);
        }
        if let Some(c) = &after {
            req = req.query(&[("after", c)]);
        }
        let page: Page = json(req).await?;
        let done = page.data.is_empty();
        raw.extend(page.data);
        after = page.pagination.cursor.filter(|c| !c.is_empty());
        if done || after.is_none() {
            break;
        }
    }
    Ok(group(raw))
}

fn group(raw: Vec<RawEmote>) -> Vec<EmoteSet> {
    let mut order: Vec<String> = Vec::new();
    let mut sets: HashMap<String, EmoteSet> = HashMap::new();
    for e in raw {
        // V119-33 Sub and Bits emotes come without a set id since 2026/12: one set a channel and kind.
        let key = if e.emote_set_id.is_empty() { format!("{}-{}", e.emote_type, e.owner_id) } else { e.emote_set_id.clone() };
        let set = sets.entry(key.clone()).or_insert_with(|| {
            order.push(key.clone());
            EmoteSet {
                id: key,
                owner: (!matches!(e.owner_id.as_str(), "" | "0" | "twitch" | "139075904")).then(|| {
                    EmoteOwner {
                        id: e.owner_id.clone(),
                        login: String::new(),
                        name: String::new(),
                        avatar: None,
                    }
                }),
                emotes: Default::default(),
                tier: None,
            }
        });
        std::sync::Arc::make_mut(&mut set.emotes).push(TwitchEmote {
            kind: EmoteKind::classify(&e.emote_set_id, &e.emote_type),
            animated: e.format.iter().any(|f| f == "animated"),
            id: e.id,
            name: e.name,
            set_id: e.emote_set_id,
            modifiers: Vec::new(),
        });
    }
    order.into_iter().filter_map(|id| sets.remove(&id)).collect()
}

/// M11 Sends a chat message and returns its id; [`Error::Refused`] with Twitch's reason
/// when it was dropped (AutoMod, slow mode, …).
pub async fn send_message(http: &Http, auth: Auth<'_>, broadcaster_id: &str, sender_id: &str, text: &str) -> Result<String> {
    send_message_with(http, auth, broadcaster_id, sender_id, text, false).await
}

/// V108-N12 The same, and with `for_source_only` in a Shared Chat session the message stays
/// in this channel instead of going to every channel in the session. Needs `user:write:chat`.
pub async fn send_message_with(
    http: &Http,
    auth: Auth<'_>,
    broadcaster_id: &str,
    sender_id: &str,
    text: &str,
    source_only: bool,
) -> Result<String> {
    let req = post(http, auth, "/chat/messages").json(&send_body(broadcaster_id, sender_id, text, source_only));
    let page: Sent = json(req).await?;
    let first = page.data.into_iter().next().ok_or_else(|| Error::Refused("NOT_SENT".into()))?;
    match (first.is_sent, first.message_id) {
        (true, Some(id)) if !id.is_empty() => Ok(id),
        _ => Err(Error::Refused(
            first.drop_reason.map(|d| d.message).unwrap_or_else(|| "Twitch didn’t send it.".into()),
        )),
    }
}

/// The request body; `for_source_only` is only sent when asked for, so plain sends stay as before.
fn send_body(broadcaster_id: &str, sender_id: &str, text: &str, source_only: bool) -> serde_json::Value {
    let mut body = serde_json::json!({ "broadcaster_id": broadcaster_id, "sender_id": sender_id, "message": text });
    if source_only {
        body["for_source_only"] = serde_json::Value::Bool(true);
    }
    body
}

#[derive(Deserialize)]
struct Sent {
    data: Vec<SentMessage>,
}

#[derive(Deserialize)]
struct SentMessage {
    message_id: Option<String>,
    is_sent: bool,
    drop_reason: Option<DropReason>,
}

#[derive(Deserialize)]
struct DropReason {
    message: String,
}

/// A named color (`blue_violet`) or `#RRGGBB` (Prime or Turbo only).
pub async fn set_chat_color(http: &Http, auth: Auth<'_>, user_id: &str, color: &str) -> Result<()> {
    let req = http
        .0
        .put(format!("{}/chat/color", super::BASE))
        .header("Client-Id", auth.client_id)
        .bearer_auth(auth.token)
        .query(&[("user_id", user_id), ("color", color)]);
    empty(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_only_is_sent_only_when_asked() {
        let plain = send_body("1", "2", "hi", false);
        assert!(plain.get("for_source_only").is_none());
        assert_eq!(plain["message"], "hi");
        assert_eq!(send_body("1", "2", "hi", true)["for_source_only"], true);
    }

    #[test]
    fn v119_33_emotes_without_a_set_group_by_channel() {
        let e = |id: &str, owner: &str, kind: &str| format!(r#"{{"id":"{id}","name":"n{id}","emote_type":"{kind}","emote_set_id":"","owner_id":"{owner}","format":["static"]}}"#);
        let list = [e("1", "7", "subscriptions"), e("2", "8", "subscriptions"), e("3", "7", "subscriptions"), e("4", "7", "bitstier")].join(",");
        let p: Page = serde_json::from_str(&format!(r#"{{"data":[{list}]}}"#)).unwrap();
        let got: Vec<_> = group(p.data).into_iter().map(|s| (s.owner.unwrap().id, s.emotes[0].kind, s.emotes.iter().map(|e| e.id.clone()).collect::<Vec<_>>().join(" "))).collect();
        assert_eq!(got, [("7".into(), EmoteKind::Subscription, "1 3".into()), ("8".into(), EmoteKind::Subscription, "2".into()), ("7".into(), EmoteKind::Bits, "4".to_owned())]);
    }

    #[test]
    fn emotes_group_by_set() {
        let p: Page = serde_json::from_str(
            r#"{"data":[
              {"id":"25","name":"Kappa","emote_type":"globals","emote_set_id":"0","owner_id":"0","format":["static"]},
              {"id":"1","name":"xqcL","emote_type":"subscriptions","emote_set_id":"19503","owner_id":"71092938","format":["static","animated"]},
              {"id":"2","name":"xqcA","emote_type":"subscriptions","emote_set_id":"19503","owner_id":"71092938","format":["static"]}
            ],"template":"x","pagination":{}}"#,
        )
        .unwrap();
        let sets = group(p.data);
        assert_eq!(sets.len(), 2);
        assert!(sets[0].owner.is_none());
        assert_eq!(sets[0].emotes[0].kind, EmoteKind::Global);
        assert_eq!(sets[1].owner.as_ref().unwrap().id, "71092938");
        assert!(sets[1].emotes[0].animated);
        assert_eq!(sets[1].emotes.len(), 2);
    }
}
