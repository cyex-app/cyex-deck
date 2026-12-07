//! V113-21 cyex.tv profile pictures (ADR 0051): a subscriber's own picture, still or animated,
//! looked up by Twitch user id. Only the custom picture is read: `platform_url` is the Twitch
//! picture the deck already has. Pictures come only from cyex.tv's own hosts.

use cyex_twitch::pace::{Lane, Opts, Service};
use cyex_twitch::{Http, Result};
use serde::Deserialize;
use serde_json::Value;

use super::api::{MAX_LOOKUP, base, image_url};
use crate::seventv::api::Avatar;

/// The size asked for: 128 px squares (`4x`), sharp on the usercard's 60 px at 200 %.
const SIZE: u32 = 128;

/// V113-21 The pictures of up to [`MAX_LOOKUP`] Twitch users, as cyex.tv sent them. Users
/// without a cyex.tv account are not listed.
pub async fn users_raw(http: &Http, user_ids: &[String], lane: Lane) -> Result<Value> {
    let ids = user_ids[..user_ids.len().min(MAX_LOOKUP)].join(",");
    let opts = Opts { lane, quick: true, ..Opts::default() };
    http.get_json_paced_with(
        Service::Cyextv,
        opts,
        &format!("{}/avatars/users?platform=twitch&ids={ids}", base()),
    )
    .await
}

/// Each listed user with a custom picture that shows now. The animated one when the owner
/// prefers it, with its first frame as the still (E2); else the still for both.
pub fn parse_users(v: &Value) -> serde_json::Result<Vec<(String, Avatar)>> {
    let list = RawUsers::deserialize(v)?;
    Ok(list
        .users
        .into_iter()
        .filter_map(|u| Some((u.platform_user_id, u.custom?.pick()?)))
        .collect())
}

/// `url` when it is a plain file on cyex.tv's own hosts.
fn own(url: Option<&str>) -> Option<String> {
    let (host, name) = url?.rsplit_once('/')?;
    image_url(host, name)
}

#[derive(Deserialize)]
struct RawUsers {
    #[serde(default)]
    users: Vec<RawUser>,
}

#[derive(Deserialize)]
struct RawUser {
    platform_user_id: String,
    custom: Option<RawCustom>,
}

#[derive(Deserialize)]
struct RawCustom {
    #[serde(default)]
    animated: bool,
    #[serde(default = "yes")]
    animated_preferred: bool,
    static_url: Option<String>,
    animated_url: Option<String>,
    #[serde(default)]
    sizes: Vec<RawSize>,
}

#[derive(Deserialize)]
struct RawSize {
    size: u32,
    static_url: Option<String>,
    animated_url: Option<String>,
}

fn yes() -> bool {
    true
}

impl RawCustom {
    fn pick(self) -> Option<Avatar> {
        // The 128 px one, else the smallest bigger one, else the biggest; else the plain URLs.
        let size = self
            .sizes
            .iter()
            .filter(|s| s.size >= SIZE)
            .min_by_key(|s| s.size)
            .or_else(|| self.sizes.iter().max_by_key(|s| s.size));
        let (still, moving) = match size {
            Some(s) => (s.static_url.as_deref(), s.animated_url.as_deref()),
            None => (self.static_url.as_deref(), self.animated_url.as_deref()),
        };
        let still = own(still)?;
        let moving = (self.animated && self.animated_preferred)
            .then(|| own(moving))
            .flatten();
        Some(Avatar { url: moving.unwrap_or_else(|| still.clone()), still })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const H: &str = "https://cdn.cyex.tv/avatars/ab12";

    fn custom(animated: bool, preferred: bool) -> Value {
        json!({
            "animated": animated,
            "animated_preferred": preferred,
            "static_url": format!("{H}/4x_static.webp"),
            "animated_url": format!("{H}/4x.webp"),
            "sizes": [
                { "size": 32, "static_url": format!("{H}/1x_static.webp"), "animated_url": format!("{H}/1x.webp") },
                { "size": 128, "static_url": format!("{H}/4x_static.webp"), "animated_url": format!("{H}/4x.webp") },
                { "size": 256, "static_url": format!("{H}/8x_static.webp"), "animated_url": format!("{H}/8x.webp") }
            ]
        })
    }

    #[test]
    fn v113_21_the_128_px_picture_moves_when_its_owner_wants() {
        let v = json!({ "users": [
            { "platform_user_id": "1", "platform_url": "https://static-cdn.jtvnw.net/a.png", "custom": custom(true, true) },
            { "platform_user_id": "2", "custom": custom(true, false) },
            { "platform_user_id": "3", "platform_url": "https://static-cdn.jtvnw.net/b.png", "custom": null },
        ]});
        let got = parse_users(&v).unwrap();
        assert_eq!(got.len(), 2, "no custom picture, nothing to show over Twitch's");
        assert_eq!(got[0].0, "1");
        assert_eq!(got[0].1.url, format!("{H}/4x.webp"));
        assert_eq!(got[0].1.still, format!("{H}/4x_static.webp"));
        assert_eq!(got[1].1.url, format!("{H}/4x_static.webp"), "its owner picked the still");
    }

    #[test]
    fn v113_21_a_still_picture_and_odd_sizes() {
        let v = json!({ "users": [
            { "platform_user_id": "1", "custom": {
                "animated": false, "static_url": format!("{H}/4x.webp"),
                "sizes": [{ "size": 64, "static_url": format!("{H}/2x.webp") }] } },
            { "platform_user_id": "2", "custom": { "animated": false, "static_url": format!("{H}/4x.webp") } },
        ]});
        let got = parse_users(&v).unwrap();
        assert_eq!(got[0].1.url, format!("{H}/2x.webp"), "the biggest there is");
        assert_eq!(got[0].1.url, got[0].1.still);
        assert_eq!(got[1].1.url, format!("{H}/4x.webp"), "no sizes: the plain URL");
    }

    #[test]
    fn v113_21_only_cyex_tv_hosts() {
        let v = json!({ "users": [
            { "platform_user_id": "1", "custom": { "animated": false, "static_url": "https://evil.test/a.webp" } },
            { "platform_user_id": "2", "custom": { "animated": true, "static_url": format!("{H}/s.webp"),
                "animated_url": "http://cdn.cyex.tv/avatars/ab12/a.webp" } },
        ]});
        let got = parse_users(&v).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].1.url, format!("{H}/s.webp"), "a plain-http moving one falls back to the still");
        assert!(parse_users(&json!({})).unwrap().is_empty());
        assert!(parse_users(&json!([1])).is_err());
    }
}
