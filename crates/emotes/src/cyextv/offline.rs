//! V118-34 Offline screens (cyex.tv ADR 0093): the short clip or picture a channel shows while
//! it's offline. Asked for one channel, when it's opened and offline; no sign-in goes along.
//! Files come only from `https://media.cyex.tv`. Whatever isn't clearly a screen is none.

use std::time::Duration;

use cyex_twitch::Http;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::api::base;

const MEDIA: &str = "https://media.cyex.tv/";
const TIMEOUT: Duration = Duration::from_secs(5);
/// An answer is under 2 KB.
const MAX_ANSWER: usize = 32 << 10;
/// The longest side a screen may have, and the tallest file.
const MAX_SIDE: u32 = 3840;
const MAX_TIER: u32 = 2160;
/// More than 15 s at the contract's highest rate (16 Mbit/s).
const MAX_FILE: u64 = 64 << 20;
const MAX_FILES: usize = 8;

/// A channel's offline screen. `files` is empty for a still.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct OfflineScreen {
    pub id: String,
    pub width: u32,
    pub height: u32,
    /// It may flash strongly: plays only when asked.
    pub flashing: bool,
    pub poster: Option<String>,
    /// MP4 without sound, smallest first.
    pub files: Vec<OfflineFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct OfflineFile {
    /// 720, 1080 or 2160: the picture is fitted inside that 16:9 box.
    pub height: u32,
    pub url: String,
}

/// The channel's screen, or none: it has none, or the lookup failed.
pub async fn channel(twitch_id: &str) -> Option<OfflineScreen> {
    if !valid_id(twitch_id) {
        return None;
    }
    let url = format!("{}/offline-screens/twitch/{twitch_id}", base());
    parse(&Http::get_small_here(&url, MAX_ANSWER, TIMEOUT).await.ok()??)
}

/// A Twitch user id.
pub fn valid_id(id: &str) -> bool {
    (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Deserialize)]
struct RawAnswer {
    screen: Option<RawScreen>,
}

#[derive(Deserialize)]
struct RawScreen {
    id: String,
    animated: bool,
    width: u32,
    height: u32,
    /// Anything but a clear "no" counts as flashing.
    #[serde(default = "yes")]
    flashing: bool,
    poster_url: Option<String>,
    #[serde(default)]
    files: Vec<RawFile>,
}

#[derive(Deserialize)]
struct RawFile {
    height: u32,
    url: String,
    #[serde(default)]
    bytes: u64,
}

fn yes() -> bool {
    true
}

fn parse(body: &[u8]) -> Option<OfflineScreen> {
    let s = serde_json::from_slice::<RawAnswer>(body).ok()?.screen?;
    let id: String = s
        .id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(64)
        .collect();
    let side = 1..=MAX_SIDE;
    if id.is_empty() || !side.contains(&s.width) || !side.contains(&s.height) {
        return None;
    }
    let poster = s.poster_url.as_deref().and_then(media_url);
    let mut files: Vec<OfflineFile> = s
        .files
        .into_iter()
        .filter(|f| s.animated && (1..=MAX_TIER).contains(&f.height) && f.bytes <= MAX_FILE)
        .filter_map(|f| Some(OfflineFile { height: f.height, url: media_url(&f.url)? }))
        .take(MAX_FILES)
        .collect();
    files.sort_by_key(|f| f.height);
    if poster.is_none() && files.is_empty() {
        return None;
    }
    Some(OfflineScreen { id, width: s.width, height: s.height, flashing: s.flashing, poster, files })
}

/// `url` when it is a plain file on cyex.tv's media host: no user, port, query or odd path.
fn media_url(url: &str) -> Option<String> {
    let path = url.strip_prefix(MEDIA)?;
    let plain = url.len() <= 300
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'))
        && !path.split('/').any(|p| p.is_empty() || p == "." || p == "..");
    plain.then(|| url.to_owned())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const H: &str = "https://media.cyex.tv/offline-screens/ab12";

    fn screen() -> Value {
        json!({ "screen": {
            "id": "0199-ab_c", "animated": true, "width": 3840, "height": 2160, "duration_ms": 6000, "flashing": false,
            "poster_url": format!("{H}/poster.webp"),
            "files": [
                { "height": 2160, "url": format!("{H}/2160.mp4"), "bytes": 9_000_000 },
                { "height": 1080, "url": format!("{H}/1080.mp4"), "bytes": 3_000_000 },
                { "height": 720, "url": format!("{H}/720.mp4"), "bytes": 1_000_000 }
            ]
        }})
    }

    fn read(v: &Value) -> Option<OfflineScreen> {
        parse(v.to_string().as_bytes())
    }

    /// The screen with one field changed.
    fn with(field: &str, value: Value) -> Option<OfflineScreen> {
        let mut v = screen();
        v["screen"][field] = value;
        read(&v)
    }

    #[test]
    fn v118_34_a_clip_smallest_file_first() {
        let s = read(&screen()).unwrap();
        assert_eq!(s.files.iter().map(|f| f.height).collect::<Vec<_>>(), [720, 1080, 2160]);
        assert_eq!(s.files[0].url, format!("{H}/720.mp4"));
        assert_eq!((s.id.as_str(), s.width, s.flashing), ("0199-ab_c", 3840, false));
        assert_eq!(s.poster.unwrap(), format!("{H}/poster.webp"));
    }

    #[test]
    fn v118_34_a_still_has_no_files() {
        assert!(with("animated", json!(false)).unwrap().files.is_empty());
        let s = with("files", json!([])).unwrap();
        assert!(s.files.is_empty() && s.poster.is_some());
    }

    #[test]
    fn v118_34_not_clearly_calm_is_flashing() {
        assert!(with("flashing", json!(true)).unwrap().flashing);
        let mut v = screen();
        v["screen"].as_object_mut().unwrap().remove("flashing");
        assert!(read(&v).unwrap().flashing);
    }

    #[test]
    fn v118_34_only_the_media_host() {
        for bad in [
            "http://media.cyex.tv/a.mp4",
            "https://media.cyex.tv.evil.test/a.mp4",
            "https://media.cyex.tv@evil.test/a.mp4",
            "https://media.cyex.tv:8443/a.mp4",
            "https://cdn.cyex.tv/a.mp4",
            "https://media.cyex.tv/",
            "https://media.cyex.tv/a/../b.mp4",
            "https://media.cyex.tv//evil.test/b.mp4",
            "https://media.cyex.tv/a.mp4?x=1",
            "https://media.cyex.tv/a\\b.mp4",
            "HTTPS://media.cyex.tv/a.mp4",
            "",
        ] {
            assert_eq!(media_url(bad), None, "{bad}");
        }
        // One bad file goes, the rest stay; nothing left is no screen.
        let mut v = screen();
        v["screen"]["files"][2]["url"] = json!("https://evil.test/720.mp4");
        assert_eq!(read(&v).unwrap().files.len(), 2);
        v["screen"]["files"] = json!([{ "height": 720, "url": "https://evil.test/720.mp4", "bytes": 1 }]);
        v["screen"]["poster_url"] = json!("https://evil.test/p.webp");
        assert_eq!(read(&v), None);
    }

    #[test]
    fn v118_34_sizes_must_make_sense() {
        assert_eq!(with("width", json!(0)), None);
        assert_eq!(with("height", json!(90_000)), None);
        assert_eq!(with("width", json!(-5)), None);
        let mut v = screen();
        v["screen"]["files"][0]["height"] = json!(4320);
        v["screen"]["files"][1]["bytes"] = json!(5_000_000_000_u64);
        assert_eq!(read(&v).unwrap().files.iter().map(|f| f.height).collect::<Vec<_>>(), [720]);
    }

    #[test]
    fn v118_34_ids_are_cut_to_plain_characters() {
        assert_eq!(with("id", json!("a\"><b/ü1")).unwrap().id, "ab1");
        assert_eq!(with("id", json!("ü")), None);
        assert_eq!(with("id", json!("x".repeat(500))).unwrap().id.len(), 64);
        assert!(valid_id("12345"));
        for bad in ["", "12a", "1/2", "123456789012345678901"] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn v118_34_anything_else_is_no_screen() {
        for body in ["", "{}", "null", "[]", r#"{"screen":null}"#, r#"{"screen":[]}"#, r#"{"screen":{"id":1}}"#, "<html>", r#"{"error":"x"}"#] {
            assert_eq!(parse(body.as_bytes()), None, "{body}");
        }
    }
}
