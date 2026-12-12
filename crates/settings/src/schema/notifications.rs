use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::Schema;

/// 2.2, 1.26 The app's own alerts: followed channels going live, whispers, and Twitch's
/// bell. Twitch's email and push switches live on Twitch, not here.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Notifications {
    pub live: LiveAlerts,
    pub whispers: WhisperAlerts,
    pub bell: BellAlerts,
    /// V108-C37 Cards in the app's top right corner.
    pub cards: InAppCards,
    /// V114-38 Go-live posts to your own Discord webhook. Private: never in exports or share codes.
    pub discord: DiscordLive,
}

/// 2.2 Alerts when followed channels go live. Which channels: Twitch's bell for each one,
/// unless the user picked on or off here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct LiveAlerts {
    pub enabled: bool,
    /// Channel id → on or off, over Twitch's bell.
    pub channels: BTreeMap<String, bool>,
    /// A Windows pop-up.
    pub toast: bool,
    pub sound: bool,
    /// Skip channels already live when the app starts.
    pub skip_at_start: bool,
    /// V108-C39 Which channels alert: the followed ones, the ones with a tab, or both.
    pub scope: LiveScope,
}

/// V108-C39 Where live alerts come from. Per-channel choices (`channels`) apply to all three.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LiveScope {
    /// Channels with a tab, followed or not.
    Tabs,
    /// Followed channels and channels with a tab.
    Both,
    /// Followed channels, each by its Twitch bell. An unknown value reads as this.
    #[default]
    #[serde(other)]
    Followed,
}

impl LiveScope {
    pub fn followed(self) -> bool {
        self != Self::Tabs
    }

    pub fn tabs(self) -> bool {
        self != Self::Followed
    }
}

impl Default for LiveAlerts {
    fn default() -> Self {
        Self {
            enabled: true,
            channels: BTreeMap::new(),
            toast: true,
            sound: false,
            skip_at_start: true,
            scope: LiveScope::Followed,
        }
    }
}

impl LiveAlerts {
    /// Whether a live channel alerts, given its Twitch bell. A channel only in a tab has no
    /// bell (V108-C39): it alerts unless the user turned it off.
    pub fn wants(&self, channel_id: &str, bell: bool) -> bool {
        self.enabled && self.channels.get(channel_id).copied().unwrap_or(bell)
    }
}

/// 1.26 What a new whisper does while the app isn't in front.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct WhisperAlerts {
    pub toast: bool,
    pub sound: bool,
    /// Flash the taskbar button.
    pub flash: bool,
    /// Also show whispers as lines in the chats on screen, like Chatterino.
    pub inline: bool,
}

impl Default for WhisperAlerts {
    fn default() -> Self {
        Self {
            toast: true,
            sound: true,
            flash: true,
            inline: true,
        }
    }
}

/// 1.26 Twitch's bell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct BellAlerts {
    /// A Windows pop-up when Twitch marks a bell item as one.
    pub toast: bool,
}

impl Default for BellAlerts {
    fn default() -> Self {
        Self { toast: true }
    }
}

/// V108-C37 Which things show a small card in the app's top right corner, next to the Windows
/// pop-ups. Someone going live also follows the live alert switch and channel list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct InAppCards {
    pub live: bool,
    pub drops: bool,
    pub badges: bool,
}

impl Default for InAppCards {
    fn default() -> Self {
        Self { live: true, drops: true, badges: true }
    }
}

/// V114-38 Which live alerts also go to the webhook.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DiscordScope {
    /// Every channel that alerts.
    #[default]
    All,
    /// Only channels in your Discover favorites.
    Favorites,
}

/// V114-38 A post to a Discord webhook when a channel goes live. Empty `url` is off.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct DiscordLive {
    /// `https://discord.com/api/webhooks/<id>/<token>`. The link is the secret: it is never
    /// logged and never leaves in a share code or export (`store::without_private`).
    pub url: String,
    pub scope: DiscordScope,
}

/// V114-38 A Discord webhook address: `https://discord.com/api/webhooks/<id>/<token>` (or
/// `discordapp.com`), the id digits, the token letters, digits, `-` and `_`, and nothing after.
pub fn valid_webhook(url: &str) -> bool {
    let Some(path) = ["https://discord.com/api/webhooks/", "https://discordapp.com/api/webhooks/"]
        .iter()
        .find_map(|p| url.strip_prefix(p))
    else {
        return false;
    };
    let Some((id, token)) = path.split_once('/') else { return false };
    let word = |s: &str| !s.is_empty() && s.len() <= 120 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    !id.is_empty() && id.len() <= 25 && id.bytes().all(|b| b.is_ascii_digit()) && word(token)
}

impl Schema for Notifications {
    fn sanitize(&mut self) {
        self.discord.url = self.discord.url.trim().to_owned();
        // Anything that isn't a webhook address is no address (the settings row checks first).
        if !valid_webhook(&self.discord.url) {
            self.discord.url.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_choice_beats_the_bell() {
        let mut l = LiveAlerts::default();
        assert!(l.wants("1", true) && !l.wants("1", false));
        l.channels.insert("1".into(), false);
        l.channels.insert("2".into(), true);
        assert!(!l.wants("1", true) && l.wants("2", false));
        l.enabled = false;
        assert!(!l.wants("2", true));
    }

    #[test]
    fn scope_defaults_to_followed_and_reads_old_files() {
        let l: LiveAlerts = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert_eq!(l.scope, LiveScope::Followed);
        let l: LiveAlerts = serde_json::from_str(r#"{"scope":"both"}"#).unwrap();
        assert_eq!(l.scope, LiveScope::Both);
        let l: LiveAlerts = serde_json::from_str(r#"{"scope":"nonsense"}"#).unwrap();
        assert_eq!(l.scope, LiveScope::Followed);
        assert!(LiveScope::Both.followed() && LiveScope::Both.tabs());
        assert!(!LiveScope::Tabs.followed() && !LiveScope::Followed.tabs());
    }

    #[test]
    fn v114_38_only_discord_webhook_links_count() {
        assert!(valid_webhook("https://discord.com/api/webhooks/123456789/abc-DEF_9"));
        assert!(valid_webhook("https://discordapp.com/api/webhooks/1/x"));
        for bad in [
            "",
            "http://discord.com/api/webhooks/1/x",
            "https://discord.com.evil.test/api/webhooks/1/x",
            "https://evil.test/https://discord.com/api/webhooks/1/x",
            "https://discord.com/api/webhooks/abc/x",
            "https://discord.com/api/webhooks/1/",
            "https://discord.com/api/webhooks/1/x/y",
            "https://discord.com/api/webhooks/1/x?wait=true",
            "https://discord.com/api/webhooks/1/x y",
            "https://user@discord.com/api/webhooks/1/x",
            "https://ptb.discord.com/api/webhooks/1/x",
        ] {
            assert!(!valid_webhook(bad), "{bad}");
        }
        let mut n = Notifications::default();
        n.discord.url = "  https://discord.com/api/webhooks/1/x ".into();
        n.sanitize();
        assert_eq!(n.discord.url, "https://discord.com/api/webhooks/1/x");
        n.discord.url = "https://example.com/hook".into();
        n.sanitize();
        assert!(n.discord.url.is_empty());
        assert_eq!(Notifications::default().discord.scope, DiscordScope::All);
    }

    #[test]
    fn old_empty_file_reads() {
        let n: Notifications = serde_json::from_str("{}").unwrap();
        assert_eq!(n, Notifications::default());
        assert!(n.whispers.inline && n.bell.toast && n.live.skip_at_start);
        assert!(n.cards.live && n.cards.drops && n.cards.badges);
    }
}
