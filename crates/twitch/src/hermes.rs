//! Hermes, Twitch's websocket for the old PubSub topics (`docs/research/twitch-api.md`).
//! Channel topics are read anonymously: polls and predictions (C4), celebrations (1.42),
//! pins and redemptions (1.9), and what the miner follows (08). User topics (points,
//! your bets, whispers and the bell) need a signed-in connection: welcome, then `authenticate`, then topics.
//! Subscription ids encode their topic, so a notification names its channel.

use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::clients;
use crate::clock::now_iso;
use crate::ws::{Protocol, Step};

/// Twitch asks for a keepalive every 15 s; two missed ones end the connection.
const IDLE: Duration = Duration::from_secs(35);
/// PubSub's old limit per connection; Hermes took 75 in a test (2026/10/10). `ws::Pool`
/// opens more connections past it.
const LIMIT: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Polls,
    Predictions,
    Celebrations,
    /// `pin-message`, `update-message`, `unpin-message`.
    Pins,
    /// Redemptions, and community goals (W2).
    Points,
    /// `stream-up`, `stream-down`, `viewcount`.
    Playback,
    Raid,
    Moments,
    /// The user's points: earned, spent, bonus chest ready. Signed in only.
    UserPoints,
    /// The user's bets and their results. Signed in only.
    UserPredictions,
    /// 1.26 The user's whispers, sent and received, and thread changes. Signed in only.
    Whispers,
    /// 1.26 The user's bell (onsite notifications). Signed in only.
    Onsite,
    /// 1.35 Your channel's dashboard alerts: follows, subs, gifts, cheers, raids, rewards (D30).
    ActivityAlerts,
    /// 1.35 Your channel's dashboard feed lines, for watch streaks. Signed in as the broadcaster.
    ActivityFeed,
    /// D7 Title and category changes (`broadcast-settings-update`).
    BroadcastSettings,
    /// D7 Your ad schedule and snoozes. Signed in as the broadcaster.
    AdsManager,
    /// D6 Creators asking to join your Stream Together. Signed in as the host.
    GuestStarUser,
    /// V103-15 Mod actions in a channel the user mods (`<user>.<channel>`). Signed in.
    ModActions,
    /// V103-15 AutoMod's held messages and the decisions on them (`<user>.<channel>`).
    /// Signed in as a mod there.
    AutomodQueue,
    /// V108-N04 A channel's hype train (`hype-train-events-v2`). Anonymous.
    HypeTrain,
    /// V108-N23 The user's viewer milestones, watch streaks among them
    /// (`viewer-milestones.<user>`). Signed in only.
    ViewerMilestones,
    /// V108-C35 The user's hype train rewards and whether they count for them
    /// (`hype-train-events-v1.rewards.<user>`). Signed in only.
    HypeRewards,
    /// V108-C40 The user’s own bans, timeouts and warnings in any chat
    /// (`chatrooms-user-v1.<user>`). Signed in only.
    ChatroomsUser,
}

const KINDS: [Kind; 23] = [
    Kind::Polls,
    Kind::Predictions,
    Kind::Celebrations,
    Kind::Pins,
    Kind::Points,
    Kind::Playback,
    Kind::Raid,
    Kind::Moments,
    Kind::UserPoints,
    Kind::UserPredictions,
    Kind::Whispers,
    Kind::Onsite,
    Kind::ActivityAlerts,
    Kind::ActivityFeed,
    Kind::BroadcastSettings,
    Kind::AdsManager,
    Kind::GuestStarUser,
    Kind::ModActions,
    Kind::AutomodQueue,
    Kind::HypeTrain,
    Kind::ViewerMilestones,
    Kind::HypeRewards,
    Kind::ChatroomsUser,
];

impl Kind {
    fn prefix(self) -> &'static str {
        match self {
            Kind::Polls => "polls.",
            Kind::Predictions => "predictions-channel-v1.",
            Kind::Celebrations => "bits-rewards-celebration-v1.",
            Kind::Pins => "pinned-chat-updates-v1.",
            Kind::Points => "community-points-channel-v1.",
            Kind::Playback => "video-playback-by-id.",
            Kind::Raid => "raid.",
            Kind::Moments => "community-moments-channel-v1.",
            Kind::UserPoints => "community-points-user-v1.",
            Kind::UserPredictions => "predictions-user-v1.",
            Kind::Whispers => "whispers.",
            Kind::Onsite => "onsite-notifications.",
            Kind::ActivityAlerts => "activity-feed-alerts-v2.",
            Kind::ActivityFeed => "activity-feed-broadcaster-v2.",
            Kind::BroadcastSettings => "broadcast-settings-update.",
            Kind::AdsManager => "ads-manager.",
            Kind::GuestStarUser => "guest-star-user-v1.",
            Kind::ModActions => "chat_moderator_actions.",
            Kind::AutomodQueue => "automod-queue.",
            Kind::HypeTrain => "hype-train-events-v2.",
            Kind::ViewerMilestones => "viewer-milestones.",
            Kind::HypeRewards => "hype-train-events-v1.rewards.",
            Kind::ChatroomsUser => "chatrooms-user-v1.",
        }
    }

    /// The topic for a channel or user id. The broadcaster's feed and ads name the channel
    /// twice (user, then channel); mod topics get `<user>.<channel>` as their id.
    fn topic(self, id: &str) -> String {
        match self {
            Kind::ActivityFeed | Kind::AdsManager => format!("{}{id}.{id}", self.prefix()),
            _ => format!("{}{id}", self.prefix()),
        }
    }

    fn code(self) -> char {
        match self {
            Kind::Polls => 'p',
            Kind::Predictions => 'r',
            Kind::Celebrations => 'c',
            Kind::Pins => 'n',
            Kind::Points => 'd',
            Kind::Playback => 'v',
            Kind::Raid => 'a',
            Kind::Moments => 'm',
            Kind::UserPoints => 'u',
            Kind::UserPredictions => 'b',
            Kind::Whispers => 'w',
            Kind::Onsite => 'o',
            Kind::ActivityAlerts => 'l',
            Kind::ActivityFeed => 'f',
            Kind::BroadcastSettings => 'g',
            Kind::AdsManager => 'k',
            Kind::GuestStarUser => 'j',
            Kind::ModActions => 'x',
            Kind::AutomodQueue => 'q',
            Kind::HypeTrain => 'h',
            Kind::ViewerMilestones => 'y',
            Kind::HypeRewards => 'e',
            Kind::ChatroomsUser => 'z',
        }
    }

    fn from_code(c: char) -> Option<Self> {
        KINDS.into_iter().find(|k| k.code() == c)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Topic {
    pub kind: Kind,
    /// The channel's user id; for user topics, the user's.
    pub channel_id: String,
}

impl Topic {
    pub fn new(kind: Kind, id: &str) -> Self {
        Self {
            kind,
            channel_id: id.to_owned(),
        }
    }
}

impl Topic {
    /// Short and reversible: `p71092938`.
    fn sub_id(&self) -> String {
        format!("{}{}", self.kind.code(), self.channel_id)
    }

    fn from_sub_id(id: &str) -> Option<Self> {
        let mut chars = id.chars();
        let kind = Kind::from_code(chars.next()?)?;
        Some(Self {
            kind,
            channel_id: chars.as_str().to_owned(),
        })
    }
}

#[derive(Debug, PartialEq)]
pub struct Event {
    pub topic: Topic,
    /// The topic's own JSON, e.g. `{"type":"POLL_UPDATE","data":{…}}`.
    pub payload: Value,
    /// V111-17 Set when Hermes refused this topic's subscription (the response's result and
    /// error, e.g. `error: ERR_BADAUTH`); `payload` is then null.
    pub refusal: Option<String>,
}

/// Reads the token fresh on each sign-in, so a refreshed one is used after reconnects.
pub type Token = Box<dyn Fn() -> Option<String> + Send>;

/// Runs when a connection after the first has its topics again.
pub type Resync = std::sync::Arc<dyn Fn() + Send + Sync>;

/// One connection. Anonymous for channel topics, or signed in for user topics too.
#[derive(Default)]
pub struct Hermes {
    token: Option<Token>,
    resync: Option<Resync>,
}

impl Hermes {
    pub fn anonymous() -> Self {
        Self::default()
    }

    /// `token` is the account's GQL (Android TV) token, without `OAuth `.
    pub fn signed_in(token: Token) -> Self {
        Self {
            token: Some(token),
            resync: None,
        }
    }

    /// Calls `f` after every reconnect, once its topics are sent, so the owner can read what
    /// it missed meanwhile.
    pub fn on_resync(mut self, f: Resync) -> Self {
        self.resync = Some(f);
        self
    }
}

impl Protocol for Hermes {
    type Topic = Topic;
    type Event = Event;

    fn label(&self) -> &'static str {
        "Hermes"
    }

    fn url(&self) -> String {
        format!("wss://hermes.twitch.tv/v1?clientId={}", clients::WEB)
    }

    fn subscribe(&self, t: &Topic) -> String {
        let id = t.sub_id();
        json!({
            "type": "subscribe",
            "id": format!("r{id}"),
            "subscribe": { "id": id, "type": "pubsub", "pubsub": { "topic": t.kind.topic(&t.channel_id) } },
            "timestamp": now_iso(),
        })
        .to_string()
    }

    fn unsubscribe(&self, t: &Topic) -> String {
        let id = t.sub_id();
        json!({
            "type": "unsubscribe",
            "id": format!("u{id}"),
            "unsubscribe": { "id": id },
            "timestamp": now_iso(),
        })
        .to_string()
    }

    fn limit(&self) -> usize {
        LIMIT
    }

    fn idle(&self) -> Duration {
        IDLE
    }

    fn gated(&self) -> bool {
        self.token.is_some()
    }

    fn resynced(&mut self) {
        if let Some(f) = &self.resync {
            f();
        }
    }

    fn read(&mut self, text: &str, out: &mpsc::UnboundedSender<Event>) -> Step {
        let Ok(frame) = serde_json::from_str::<Frame>(text) else {
            return Step::Continue;
        };
        match frame.kind.as_str() {
            "welcome" => match self.token.as_ref() {
                None => Step::Continue,
                Some(token) => match token() {
                    // L131 The mock sign-in's token never goes to Twitch.
                    Some(t) if !crate::http::is_test_token(&t) => Step::Reply(authenticate(&t)),
                    _ => Step::Reconnect,
                },
            },
            "authenticateResponse" => match frame.authenticate_response.as_ref().map(|r| r.result.as_str()) {
                Some("ok") => Step::Ready,
                _ => {
                    eprintln!("hermes: sign-in refused: {text}");
                    Step::Reconnect
                }
            },
            "subscribeResponse" => {
                let Some(r) = frame.subscribe_response.as_ref().filter(|r| r.result != "ok") else {
                    return Step::Continue;
                };
                // The request's id is `r<subscription id>` (`subscribe`).
                let topic = frame.parent_id.as_deref().and_then(|id| id.strip_prefix('r')).and_then(Topic::from_sub_id);
                if let Some(topic) = topic {
                    let why = match r.error.as_deref() {
                        Some(e) if !e.is_empty() => format!("{}: {e}", r.result),
                        _ => r.result.clone(),
                    };
                    // Only a refusal that a new sign-in can fix stops the topic; anything else
                    // (a busy server, an unknown error) is logged and the topic stays.
                    if refused_for_good(&why) {
                        eprintln!("hermes: topic refused ({}): {why}", topic.sub_id());
                        let _ = out.send(Event { topic, payload: Value::Null, refusal: Some(why) });
                    } else {
                        eprintln!("hermes: subscribe not ok ({}): {why}", topic.sub_id());
                    }
                }
                Step::Continue
            }
            "reconnect" => Step::Reconnect,
            "notification" => {
                if let Some(e) = frame.notification.and_then(Notification::event) {
                    let _ = out.send(e);
                }
                Step::Continue
            }
            _ => Step::Continue,
        }
    }
}

fn authenticate(token: &str) -> String {
    json!({
        "type": "authenticate",
        "id": crate::random::hex(10),
        "authenticate": { "token": token },
        "timestamp": now_iso(),
    })
    .to_string()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Frame {
    #[serde(rename = "type")]
    kind: String,
    notification: Option<Notification>,
    authenticate_response: Option<AuthResponse>,
    parent_id: Option<String>,
    subscribe_response: Option<SubResponse>,
}

/// V111-17 Whether a subscribe result means the sign-in can't have this topic (bad auth,
/// forbidden, missing permission) rather than a passing failure.
fn refused_for_good(why: &str) -> bool {
    let w = why.to_ascii_uppercase();
    ["AUTH", "FORBIDDEN", "PERMISSION", "UNAUTHORIZED", "NOT_ALLOWED"].iter().any(|k| w.contains(k))
}

#[derive(Deserialize)]
struct SubResponse {
    result: String,
    error: Option<String>,
}

#[derive(Deserialize)]
struct AuthResponse {
    result: String,
}

#[derive(Deserialize)]
struct Notification {
    subscription: Sub,
    pubsub: Option<String>,
}

#[derive(Deserialize)]
struct Sub {
    id: String,
}

impl Notification {
    fn event(self) -> Option<Event> {
        Some(Event {
            topic: Topic::from_sub_id(&self.subscription.id)?,
            payload: serde_json::from_str(&self.pubsub?).ok()?,
            refusal: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames() {
        let t = Topic {
            kind: Kind::Polls,
            channel_id: "71092938".into(),
        };
        let mut h = Hermes::anonymous();
        let sub = h.subscribe(&t);
        assert!(sub.contains(r#""topic":"polls.71092938""#) && sub.contains(r#""id":"p71092938""#));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let note = r#"{"type":"notification","notification":{"subscription":{"id":"p71092938"},"type":"pubsub","pubsub":"{\"type\":\"POLL_UPDATE\",\"data\":{\"poll\":{\"poll_id\":\"x\"}}}"}}"#;
        assert!(matches!(h.read(note, &tx), Step::Continue));
        let e = rx.try_recv().unwrap();
        assert_eq!(e.topic, t);
        assert_eq!(e.payload["type"], "POLL_UPDATE");
        assert!(matches!(
            h.read(r#"{"type":"reconnect","reconnect":{"url":"x"}}"#, &tx),
            Step::Reconnect
        ));
        assert!(matches!(h.read(r#"{"type":"keepalive"}"#, &tx), Step::Continue));
    }

    #[test]
    fn signs_in_before_topics() {
        let mut h = Hermes::signed_in(Box::new(|| Some("tok".into())));
        assert!(h.gated());
        let (tx, _rx) = mpsc::unbounded_channel();
        let welcome = r#"{"id":"a","type":"welcome","welcome":{"keepaliveSec":15,"sessionId":"s"}}"#;
        let Step::Reply(line) = h.read(welcome, &tx) else { panic!("no sign-in") };
        assert!(line.contains(r#""type":"authenticate""#) && line.contains(r#""token":"tok""#));
        let ok = r#"{"id":"b","type":"authenticateResponse","authenticateResponse":{"result":"ok"}}"#;
        assert!(matches!(h.read(ok, &tx), Step::Ready));
        let bad = r#"{"id":"c","type":"authenticateResponse","authenticateResponse":{"result":"error","error":"bad"}}"#;
        assert!(matches!(h.read(bad, &tx), Step::Reconnect));
        assert!(!Hermes::anonymous().gated());
    }

    #[test]
    fn l131_the_mock_sign_in_is_never_sent() {
        let mut h = Hermes::signed_in(Box::new(|| Some("cyex-test-abc".into())));
        let (tx, _rx) = mpsc::unbounded_channel();
        let welcome = r#"{"id":"a","type":"welcome","welcome":{"keepaliveSec":15,"sessionId":"s"}}"#;
        assert!(matches!(h.read(welcome, &tx), Step::Reconnect));
    }

    #[test]
    fn v111_17_a_refused_subscribe_names_its_topic() {
        let mut h = Hermes::signed_in(Box::new(|| Some("tok".into())));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let t = Topic::new(Kind::AutomodQueue, "1294600497.71092938");
        let bad = format!(
            r#"{{"id":"x","type":"subscribeResponse","parentId":"r{}","subscribeResponse":{{"result":"error","error":"ERR_BADAUTH"}}}}"#,
            t.sub_id()
        );
        assert!(matches!(h.read(&bad, &tx), Step::Continue));
        let e = rx.try_recv().unwrap();
        assert_eq!(e.topic, t);
        assert!(e.payload.is_null());
        assert_eq!(e.refusal.as_deref(), Some("error: ERR_BADAUTH"));
        // An accepted one, and one for a topic we don't know, say nothing.
        let ok = format!(r#"{{"type":"subscribeResponse","parentId":"r{}","subscribeResponse":{{"result":"ok"}}}}"#, t.sub_id());
        h.read(&ok, &tx);
        h.read(r#"{"type":"subscribeResponse","parentId":"r?zz","subscribeResponse":{"result":"error"}}"#, &tx);
        h.read(r#"{"type":"subscribeResponse","subscribeResponse":{"result":"error"}}"#, &tx);
        // A passing failure keeps the topic.
        let busy = format!(r#"{{"type":"subscribeResponse","parentId":"r{}","subscribeResponse":{{"result":"error","error":"ERR_SERVER"}}}}"#, t.sub_id());
        h.read(&busy, &tx);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn resync_calls_the_owner() {
        let n = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = n.clone();
        let mut h = Hermes::anonymous().on_resync(std::sync::Arc::new(move || {
            seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }));
        h.resynced();
        assert_eq!(n.load(std::sync::atomic::Ordering::SeqCst), 1);
        Hermes::anonymous().resynced();
    }

    #[test]
    fn every_kind_round_trips() {
        for k in KINDS {
            let t = Topic::new(k, "42");
            assert_eq!(Topic::from_sub_id(&t.sub_id()), Some(t));
        }
    }

    #[test]
    fn the_broadcaster_feed_names_the_channel_twice() {
        let feed = Hermes::anonymous().subscribe(&Topic::new(Kind::ActivityFeed, "7"));
        assert!(feed.contains(r#""topic":"activity-feed-broadcaster-v2.7.7""#));
        let alerts = Hermes::anonymous().subscribe(&Topic::new(Kind::ActivityAlerts, "7"));
        assert!(alerts.contains(r#""topic":"activity-feed-alerts-v2.7""#));
    }

    #[test]
    fn mod_topics_name_the_user_and_the_channel() {
        // V103-15 Taken with a mod's GQL token (checked 2026/10/11); the id stays short.
        let t = Topic::new(Kind::ModActions, "1294600497.71092938");
        let sub = Hermes::anonymous().subscribe(&t);
        assert!(sub.contains(r#""topic":"chat_moderator_actions.1294600497.71092938""#));
        assert!(t.sub_id().len() < 30);
        assert_eq!(Topic::from_sub_id(&t.sub_id()), Some(t));
        let q = Hermes::anonymous().subscribe(&Topic::new(Kind::AutomodQueue, "1.2"));
        assert!(q.contains(r#""topic":"automod-queue.1.2""#));
    }
}
