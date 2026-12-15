//! V116-10 The SET_ACTIVITY body for what [`super::decide`] picked.
//!
//! The Discord application's name (Developer Portal) is the card's title and can't be set from
//! here; it should be "cyex deck". `status_display_type` 2 makes the member list read
//! "Watching <details>": "Watching Twitch" (generic) or "Watching <channel>". Older Discord
//! clients that refuse it get the same activity without it, then Playing instead of Watching.

use serde_json::{Value, json};

use super::decide::{Channel, Shown};

/// Art asset key of the cyex deck logo in the Discord application.
pub const LOGO_KEY: &str = "deck";
const APP_NAME: &str = "cyex deck";
const GENERIC: &str = "Twitch";
const BUTTON: &str = "Get cyex deck";
/// The deck's page on the website, where a new user downloads it.
pub const BUTTON_URL: &str = "https://cyex.app/deck";
/// Discord's limit for details, state and image texts.
const MAX_TEXT: usize = 128;
const MAX_URL: usize = 256;
/// Show `details` in the member list (Discord's `status_display_type`).
const DISPLAY_DETAILS: u8 = 2;

/// How the activity is worded, newest first; a rejected one steps down to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Watching, the member list shows the details.
    Watching,
    /// Watching without `status_display_type` (a client that doesn't know it).
    WatchingPlain,
    /// Playing: a client that refuses Watching over IPC.
    Playing,
}

impl Style {
    pub fn fallback(self) -> Option<Self> {
        match self {
            Self::Watching => Some(Self::WatchingPlain),
            Self::WatchingPlain => Some(Self::Playing),
            Self::Playing => None,
        }
    }
}

fn cut(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect()
}

/// Whether Discord can get this picture: https, a sane length.
fn valid_picture(url: &str) -> bool {
    url.starts_with("https://") && url.len() <= MAX_URL && !url.contains(char::is_whitespace)
}

/// The name to show: Discord drops texts under two characters, so a one-letter display name
/// gives way to the login (Twitch logins have at least 3).
fn name_of(c: &Channel) -> String {
    let name = cut(&c.name, MAX_TEXT);
    if name.chars().count() >= 2 {
        name
    } else {
        cut(&c.login, MAX_TEXT)
    }
}

/// The `activity` object. `since_ms` is milliseconds since the epoch.
pub fn activity(shown: &Shown, since_ms: u64, style: Style) -> Value {
    let (details, assets) = match shown {
        Shown::Generic => (
            GENERIC.to_owned(),
            json!({ "large_image": LOGO_KEY, "large_text": APP_NAME }),
        ),
        Shown::Channel(c) => {
            let name = name_of(c);
            let assets = match c.picture.as_deref().filter(|u| valid_picture(u)) {
                Some(url) => {
                    json!({ "large_image": url, "large_text": name, "small_image": LOGO_KEY, "small_text": APP_NAME })
                }
                None => json!({ "large_image": LOGO_KEY, "large_text": APP_NAME }),
            };
            (name, assets)
        }
    };
    let mut a = json!({
        "type": if style == Style::Playing { 0 } else { 3 },
        "details": details,
        "assets": assets,
        "timestamps": { "start": since_ms },
        "buttons": [{ "label": BUTTON, "url": BUTTON_URL }],
    });
    if style == Style::Watching {
        a["status_display_type"] = json!(DISPLAY_DETAILS);
    }
    a
}

/// The whole command frame body; `None` clears the activity.
pub fn set_activity(pid: u32, nonce: &str, activity: Option<Value>) -> Vec<u8> {
    json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": pid, "activity": activity },
        "nonce": nonce,
    })
    .to_string()
    .into_bytes()
}

pub fn handshake(client_id: &str) -> Vec<u8> {
    json!({ "v": 1, "client_id": client_id }).to_string().into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chan(picture: Option<&str>) -> Shown {
        Shown::Channel(Channel {
            id: "1".into(),
            login: "somebody".into(),
            name: "SomeBody".into(),
            picture: picture.map(str::to_owned),
        })
    }

    #[test]
    fn generic_says_twitch_and_nothing_else() {
        let a = activity(&Shown::Generic, 1_700_000_000_000, Style::Watching);
        assert_eq!(a["type"], 3);
        assert_eq!(a["details"], "Twitch");
        assert_eq!(a["status_display_type"], 2);
        assert_eq!(
            a["assets"],
            json!({ "large_image": "deck", "large_text": "cyex deck" })
        );
        assert_eq!(a["timestamps"]["start"], 1_700_000_000_000u64);
        assert_eq!(
            a["buttons"],
            json!([{ "label": "Get cyex deck", "url": "https://cyex.app/deck" }])
        );
        assert!(a.get("state").is_none());
        assert!(!a.to_string().contains("somebody"));
    }

    #[test]
    fn channel_has_its_name_and_picture_only() {
        let a = activity(
            &chan(Some("https://static-cdn.jtvnw.net/p.png")),
            5,
            Style::Watching,
        );
        assert_eq!(a["details"], "SomeBody");
        assert_eq!(a["assets"]["large_image"], "https://static-cdn.jtvnw.net/p.png");
        assert_eq!(a["assets"]["large_text"], "SomeBody");
        assert_eq!(a["assets"]["small_image"], "deck");
        assert!(a.get("state").is_none());
        assert_eq!(a["buttons"][0]["url"], BUTTON_URL);
        assert_eq!(a.as_object().unwrap().len(), 6);
    }

    #[test]
    fn a_bad_or_missing_picture_uses_the_logo() {
        for p in [None, Some("http://x/p.png"), Some(""), Some("https://x/a b.png")] {
            let a = activity(&chan(p), 1, Style::Watching);
            assert_eq!(
                a["assets"],
                json!({ "large_image": "deck", "large_text": "cyex deck" })
            );
        }
    }

    #[test]
    fn names_are_cut_and_never_too_short() {
        let mut c = Channel {
            id: "1".into(),
            login: "abc".into(),
            name: "\u{3042}".repeat(300),
            picture: None,
        };
        assert_eq!(
            activity(&Shown::Channel(c.clone()), 1, Style::Watching)["details"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            MAX_TEXT
        );
        c.name = " x ".into();
        assert_eq!(activity(&Shown::Channel(c), 1, Style::Watching)["details"], "abc");
    }

    #[test]
    fn styles_step_down() {
        let a = activity(&Shown::Generic, 1, Style::WatchingPlain);
        assert_eq!(a["type"], 3);
        assert!(a.get("status_display_type").is_none());
        let p = activity(&Shown::Generic, 1, Style::Playing);
        assert_eq!(p["type"], 0);
        assert!(p.get("status_display_type").is_none());
        assert_eq!(Style::Watching.fallback(), Some(Style::WatchingPlain));
        assert_eq!(Style::Playing.fallback(), None);
    }

    #[test]
    fn frames() {
        let v: Value = serde_json::from_slice(&set_activity(7, "n1", None)).unwrap();
        assert_eq!(v["cmd"], "SET_ACTIVITY");
        assert_eq!(v["args"]["pid"], 7);
        assert!(v["args"]["activity"].is_null());
        assert_eq!(v["nonce"], "n1");
        let h: Value = serde_json::from_slice(&handshake("123")).unwrap();
        assert_eq!(h, json!({ "v": 1, "client_id": "123" }));
    }
}
