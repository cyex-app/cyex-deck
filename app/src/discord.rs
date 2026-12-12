//! V114-38 Go-live alerts to your own Discord webhook. When a channel alerts (`alerts::alert`)
//! and Settings has a webhook, one small embed (channel, title, category, link) is posted to
//! it. The webhook link is a secret: it isn't logged, errors never carry it, and it lives in the
//! credential store (`Settings::discord_webhook`) and isn't in share codes or exports
//! (`cyex_settings::store::without_private`).

use std::sync::LazyLock;
use std::time::Duration;

use cyex_settings::Partition;
use cyex_settings::schema::{Browse, DiscordLive, DiscordScope, Notifications, valid_webhook};
use cyex_twitch::gql::ChannelCard;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::settings::Settings;

/// Discord's limits for an embed's title, description and a field's value.
const TITLE_MAX: usize = 256;
const TEXT_MAX: usize = 1000;
/// Twitch purple, as a plain colour for the embed's edge.
const COLOR: u32 = 0x9146FF;

static CLIENT: LazyLock<Option<reqwest::Client>> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent(cyex_core::app::user_agent())
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()
});

/// A channel alerted: posts it, off the alert's way. `message` is the streamer's own go-live
/// message, which reads better than the title when there is one.
pub fn go_live(app: &AppHandle, card: &ChannelCard, message: Option<&str>) {
    // The link lives in the credential store, the rest of the setting in the partition.
    let mut hook = app.state::<Settings>().read::<Notifications>(Partition::Notifications).discord;
    hook.url = app.state::<Settings>().discord_webhook();
    if hook.url.is_empty() {
        return;
    }
    let favorites: Vec<String> = match hook.scope {
        DiscordScope::All => Vec::new(),
        DiscordScope::Favorites => app
            .state::<Settings>()
            .read::<Browse>(Partition::Browse)
            .favorites
            .into_iter()
            .map(|c| c.id)
            .collect(),
    };
    let Some((url, body)) = plan(&hook, &favorites, card, message) else { return };
    let Some(client) = CLIENT.as_ref() else { return };
    let client = client.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(note) = deliver(&client, &url, &body).await {
            // Never the address: only what went wrong.
            eprintln!("discord: not delivered ({note})");
        }
    });
}

/// What to post and where, or `None`: no valid webhook, the channel is out of scope, or it
/// isn't live. `favorites` are channel ids, read only for `DiscordScope::Favorites`.
fn plan(hook: &DiscordLive, favorites: &[String], card: &ChannelCard, message: Option<&str>) -> Option<(String, Value)> {
    if !valid_webhook(&hook.url) {
        return None;
    }
    if hook.scope == DiscordScope::Favorites && !favorites.contains(&card.id) {
        return None;
    }
    let stream = card.stream.as_ref()?;
    let said = message.map(str::trim).filter(|m| !m.is_empty()).unwrap_or(stream.title.trim());
    let mut embed = json!({
        "title": cut(&format!("{} is live", card.name), TITLE_MAX),
        "url": format!("https://www.twitch.tv/{}", card.login),
        "color": COLOR,
    });
    if !said.is_empty() {
        embed["description"] = json!(cut(said, TEXT_MAX));
    }
    if let Some(game) = &stream.game {
        embed["fields"] = json!([{ "name": "Category", "value": cut(&game.name, TEXT_MAX), "inline": true }]);
    }
    if let Some(avatar) = card.avatar.as_deref().filter(|a| a.starts_with("https://")) {
        embed["thumbnail"] = json!({ "url": avatar });
    }
    // `allowed_mentions` empty: a title with @everyone in it pings nobody.
    Some((hook.url.clone(), json!({ "allowed_mentions": { "parse": [] }, "embeds": [embed] })))
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max - 1).collect();
    out.push('…');
    out
}

/// One POST. The error is a short word, never the address (reqwest's own errors carry it).
async fn deliver(client: &reqwest::Client, url: &str, body: &Value) -> Result<(), String> {
    let res = client
        .post(url)
        .json(body)
        .send()
        .await
        .map_err(|e| if e.is_timeout() { "timed out".to_owned() } else { "no connection".to_owned() })?;
    let status = res.status();
    if status.is_success() { Ok(()) } else { Err(format!("status {}", status.as_u16())) }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use cyex_twitch::gql::{GameRef, LiveStream};

    use super::*;

    const HOOK: &str = "https://discord.com/api/webhooks/123/tok-en_1";

    fn card(id: &str, game: Option<&str>) -> ChannelCard {
        ChannelCard {
            id: id.into(),
            login: "somebody".into(),
            name: "SomeBody".into(),
            avatar: Some("https://static-cdn.jtvnw.net/a.png".into()),
            stream: Some(LiveStream {
                title: "Ranked  @everyone".into(),
                viewers: 5,
                started_at: "2026-12-11T10:00:00Z".into(),
                rerun: false,
                game: game.map(|name| GameRef { id: "1".into(), slug: String::new(), name: name.into() }),
                tags: Vec::new(),
            }),
            last_live: None,
            last_game: None,
            last_title: None,
        }
    }

    fn hook(url: &str, scope: DiscordScope) -> DiscordLive {
        DiscordLive { url: url.into(), scope }
    }

    #[test]
    fn the_embed_has_channel_title_category_and_link() {
        let (url, body) = plan(&hook(HOOK, DiscordScope::All), &[], &card("7", Some("Just Chatting")), None).unwrap();
        assert_eq!(url, HOOK);
        let e = &body["embeds"][0];
        assert_eq!(e["title"], "SomeBody is live");
        assert_eq!(e["url"], "https://www.twitch.tv/somebody");
        assert_eq!(e["description"], "Ranked  @everyone");
        assert_eq!(e["fields"][0]["value"], "Just Chatting");
        assert_eq!(e["thumbnail"]["url"], "https://static-cdn.jtvnw.net/a.png");
        // Nobody gets pinged by what a streamer wrote.
        assert_eq!(body["allowed_mentions"]["parse"], json!([]));
        // The streamer's own go-live message beats the title; no category, no field.
        let (_, body) = plan(&hook(HOOK, DiscordScope::All), &[], &card("7", None), Some(" Come hang out ")).unwrap();
        assert_eq!(body["embeds"][0]["description"], "Come hang out");
        assert!(body["embeds"][0].get("fields").is_none());
    }

    #[test]
    fn long_text_is_cut_to_discords_limits() {
        let mut c = card("7", None);
        c.name = "n".repeat(300);
        c.stream.as_mut().unwrap().title = "t".repeat(3000);
        let (_, body) = plan(&hook(HOOK, DiscordScope::All), &[], &c, None).unwrap();
        assert!(body["embeds"][0]["title"].as_str().unwrap().chars().count() <= TITLE_MAX);
        assert!(body["embeds"][0]["description"].as_str().unwrap().chars().count() <= TEXT_MAX);
    }

    #[test]
    fn nothing_without_a_valid_webhook_or_outside_the_scope() {
        let c = card("7", None);
        for bad in ["", "https://example.com/hook", "http://discord.com/api/webhooks/1/x"] {
            assert!(plan(&hook(bad, DiscordScope::All), &[], &c, None).is_none(), "{bad}");
        }
        let favs = hook(HOOK, DiscordScope::Favorites);
        assert!(plan(&favs, &["9".to_owned()], &c, None).is_none());
        assert!(plan(&favs, &["7".to_owned()], &c, None).is_some());
        let mut offline = card("7", None);
        offline.stream = None;
        assert!(plan(&hook(HOOK, DiscordScope::All), &[], &offline, None).is_none());
    }

    /// A local server taking one POST: its reply goes back, and the request text comes out.
    fn mock(reply: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}/api/webhooks/1/x", listener.local_addr().unwrap());
        let task = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = sock.read(&mut buf).unwrap();
                got.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&got).into_owned();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let want = head
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()))
                        .unwrap_or(0);
                    if body.len() >= want {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let _ = sock.write_all(reply.as_bytes());
            String::from_utf8_lossy(&got).into_owned()
        });
        (addr, task)
    }

    #[tokio::test]
    async fn deliver_posts_the_json_to_a_local_mock_and_hides_the_address() {
        let client = reqwest::Client::new();
        let (url, task) = mock("HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
        let (_, body) = plan(&hook(HOOK, DiscordScope::All), &[], &card("7", Some("Chess")), None).unwrap();
        assert_eq!(deliver(&client, &url, &body).await, Ok(()));
        let got = task.join().unwrap();
        assert!(got.starts_with("POST /api/webhooks/1/x "));
        assert!(got.to_ascii_lowercase().contains("content-type: application/json"));
        assert!(got.contains("\"SomeBody is live\"") && got.contains("Chess"));
        // A refusal reports the status only; so does a dead address.
        let (url, _t) = mock("HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        assert_eq!(deliver(&client, &url, &body).await, Err("status 429".into()));
        let err = deliver(&client, "http://127.0.0.1:1/api/webhooks/1/secret", &body).await.unwrap_err();
        assert!(!err.contains("secret") && !err.contains("127.0.0.1"), "{err}");
    }
}
