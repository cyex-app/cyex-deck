//! V110-T05 Test builds only: the chat line injector (`tools/mock/chat.mjs`), named by
//! `CYEX_CHAT_MOCK=http://127.0.0.1:<port>` on a test data folder. Asked for lines every
//! 500 ms; each is a raw IRC line (PRIVMSG, CLEARCHAT, CLEARMSG, USERNOTICE, NOTICE) that goes
//! through the same parser and ingest path as the real ones, into every open room of its
//! channel. Nothing is ever sent to Twitch.

use std::time::Duration;

use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::auth::Auth;

pub const VAR: &str = "CYEX_CHAT_MOCK";
const WHAT: &str = "chat";
const EVERY: Duration = Duration::from_millis(500);
/// What the injector may feed: incoming lines only. V111-30 USERSTATE answers a trapped send.
const COMMANDS: [&str; 6] = ["PRIVMSG", "CLEARCHAT", "CLEARMSG", "USERNOTICE", "NOTICE", "USERSTATE"];

#[derive(Deserialize)]
struct Batch {
    next: u64,
    lines: Vec<String>,
    /// V111-17 EventSub-shaped mod events (AutoMod holds and decisions, mod actions).
    #[serde(default)]
    events: Vec<MockEvent>,
}

/// V111-17 One event for a channel's mod feeds (`crate::moderation::feeds::mock_event`).
#[derive(Deserialize)]
struct MockEvent {
    channel: String,
    kind: String,
    event: serde_json::Value,
}

/// The channel (login) of an injectable IRC line; `None` for anything else.
pub fn target(raw: &str) -> Option<String> {
    let line = cyex_chat::irc::Line::parse(raw)?;
    if !COMMANDS.contains(&line.command) {
        return None;
    }
    line.channel().filter(|c| !c.is_empty() && *c != "jtv").map(str::to_ascii_lowercase)
}

/// V111-30 With the injector on, a chat send never reaches Twitch: the line goes to the mock
/// (`POST /_mock/sent`), which answers the way it is told to (USERSTATE, a NOTICE or nothing)
/// through the injected lines. `None`: no injector, the real writer sends. Fails closed: an
/// injector that can't run here, or a mock that doesn't answer, means not written.
pub async fn trap_send(app: &AppHandle, line: &str) -> Option<bool> {
    let base = match crate::mock_url::gated(app, &[VAR], WHAT) {
        Ok(Some(base)) => base,
        Ok(None) => return None,
        Err(_) => return Some(false),
    };
    let http = app.state::<Auth>().http.clone();
    let body = serde_json::json!({ "line": line });
    let ok = http
        .post_json::<serde_json::Value>(&format!("{base}/_mock/sent"), &body)
        .await
        .is_ok_and(|v| v["ok"].as_bool() == Some(true));
    Some(ok)
}

#[derive(Deserialize)]
struct History {
    /// False until the mock was given some (`POST /_history`): the real service answers then.
    known: bool,
    #[serde(default)]
    lines: Vec<String>,
}

/// V119-25 History lines of `login` from the injector, at most `limit`, said in `span` (unix ms).
pub async fn history(app: &AppHandle, login: &str, limit: u32, span: Option<(i64, i64)>) -> Option<Vec<String>> {
    let base = crate::mock_url::gated(app, &[VAR], WHAT).ok()??;
    let (after, before) = span.unwrap_or((0, i64::MAX));
    let url = format!("{base}/_mock/history?channel={login}&limit={limit}&after={after}&before={before}");
    let http = app.state::<Auth>().http.clone();
    http.get_json::<History>(&url).await.ok().filter(|h| h.known).map(|h| h.lines)
}

/// L131 Where an account's IRC connection goes.
#[derive(Debug, PartialEq, Eq)]
enum Irc {
    Twitch,
    /// The chat mock's `127.0.0.1:<port>` (it speaks IRC on its HTTP port).
    Mock(String),
    /// The mock sign-in without a usable chat mock: no connection at all.
    Nowhere,
}

/// L131 With the mock sign-in on, never Twitch: the chat mock, or nowhere.
fn route(mock_sign_in: bool, mock: Result<Option<String>, String>) -> Irc {
    if !mock_sign_in {
        return Irc::Twitch;
    }
    match mock {
        Ok(Some(base)) => base.strip_prefix("http://").map_or(Irc::Nowhere, |a| Irc::Mock(a.to_owned())),
        _ => Irc::Nowhere,
    }
}

/// L131 An account's IRC connection with the mock sign-in on (`auth::test_token`): the chat
/// mock's IRC, or nowhere. `None`: Twitch, as usual.
pub fn irc(app: &AppHandle) -> Option<cyex_chat::irc::Connect> {
    match route(crate::auth::test_token::on(), crate::mock_url::gated(app, &[VAR], WHAT)) {
        Irc::Twitch => None,
        Irc::Mock(addr) => Some(cyex_chat::irc::plain(Some(addr))),
        Irc::Nowhere => Some(cyex_chat::irc::plain(None)),
    }
}

/// Starts asking the mock for lines (once, in `setup`).
pub fn start(app: &AppHandle) {
    let Ok(Some(base)) = crate::mock_url::gated(app, &[VAR], WHAT) else { return };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let http = app.state::<Auth>().http.clone();
        let mut after = 0u64;
        loop {
            tokio::time::sleep(EVERY).await;
            let Ok(batch) = http.get_json::<Batch>(&format!("{base}/_mock/lines?after={after}")).await else { continue };
            after = batch.next;
            for raw in batch.lines {
                if let Some(channel) = target(&raw) {
                    super::session::inject(&app, &channel, &raw);
                }
            }
            for e in batch.events {
                if e.kind == "whisper" {
                    crate::whispers::mock_incoming(&app, &e.event);
                    continue;
                }
                crate::moderation::feeds::mock_event(&app, &e.channel, &e.kind, &e.event);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t05_only_incoming_chat_lines_with_a_channel_are_fed() {
        let msg = "@display-name=A;id=1;room-id=1;tmi-sent-ts=1;user-id=2 :a!a@a.tmi.twitch.tv PRIVMSG #Chan :hi";
        assert_eq!(target(msg).as_deref(), Some("chan"));
        assert_eq!(
            target("@ban-duration=60;target-user-id=7 :tmi.twitch.tv CLEARCHAT #chan :u7").as_deref(),
            Some("chan")
        );
        assert_eq!(target("@login=a;target-msg-id=1 :tmi.twitch.tv CLEARMSG #chan :hi").as_deref(), Some("chan"));
        for refused in [
            ":tmi.twitch.tv NOTICE * :all chats",
            ":tmi.twitch.tv USERSTATE *",
            ":a!a@a.tmi.twitch.tv JOIN #chan",
            ":tmi.twitch.tv RECONNECT",
            "PING :x",
            "garbage",
            "",
        ] {
            assert_eq!(target(refused), None, "{refused}");
        }
    }

    #[test]
    fn t05_a_batch_decodes() {
        let b: Batch = serde_json::from_str(r#"{"next":3,"lines":["a","b"]}"#).unwrap();
        assert_eq!((b.next, b.lines.len(), b.events.len()), (3, 2, 0));
        // V111-17
        let b: Batch = serde_json::from_str(
            r#"{"next":4,"lines":[],"events":[{"channel":"c","kind":"automod.message.hold","event":{"message_id":"m"}}]}"#,
        )
        .unwrap();
        assert_eq!((b.events[0].channel.as_str(), b.events[0].kind.as_str()), ("c", "automod.message.hold"));
    }

    #[test]
    fn l131_the_mock_sign_in_never_talks_to_twitch_irc() {
        let gated = |raw: &str| crate::mock_url::pick(Some(raw), true, WHAT);
        assert_eq!(route(true, gated("http://127.0.0.1:5260")), Irc::Mock("127.0.0.1:5260".into()));
        assert_eq!(route(true, Ok(None)), Irc::Nowhere, "no chat mock: nowhere, not Twitch");
        for refused in ["https://irc.chat.twitch.tv", "http://127.0.0.1:1@irc.chat.twitch.tv", "http://localhost:5260"] {
            assert_eq!(route(true, gated(refused)), Irc::Nowhere, "{refused}");
        }
        assert_eq!(route(true, crate::mock_url::pick(Some("http://127.0.0.1:5260"), false, WHAT)), Irc::Nowhere);
        assert_eq!(route(false, gated("http://127.0.0.1:5260")), Irc::Twitch, "a real sign-in: Twitch as before");
    }

    #[test]
    fn t05_gated_like_every_other_mock() {
        assert_eq!(crate::mock_url::pick(None, false, WHAT), Ok(None));
        assert!(crate::mock_url::pick(Some("http://127.0.0.1:5260"), false, WHAT).is_err(), "real data: refused");
        assert!(crate::mock_url::pick(Some("https://twitch.tv"), true, WHAT).is_err());
        assert!(crate::mock_url::pick(Some("http://127.0.0.1:5260"), true, WHAT).unwrap().is_some());
    }
}
