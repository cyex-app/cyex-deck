use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::Schema;

/// Playback (1.1, 1.2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Player {
    /// 1.2
    pub block_ads: bool,
    /// Twitch's low latency mode: a few seconds behind the stream instead of ~10.
    pub low_latency: bool,
    /// What a player starts in. A player's own menu only changes that player.
    pub quality: Quality,
    /// P4, V101-25 Where the small stream sits while the channel's pages show.
    pub mini_corner: Corner,
    /// V1061-03 Rewind live streams where Twitch allows it ("Live VODs").
    pub live_rewind: bool,
    /// V1061-04 How far Left/Right and J/L jump, in seconds: 5, 10, 15 or 30 (Q24 a).
    pub seek_step: u8,
    /// V108-N24 Replay what played here, in minutes (0 off, at most 30), where Twitch's own
    /// rewind isn't there.
    pub replay_minutes: u8,
    /// V108-N22 (V103-03, P16) What a player out of sight does: nothing, the lowest video
    /// quality (the old behaviour), or audio only.
    pub away_mode: AwayMode,
    /// V108-N22 Seconds out of sight before that (5 to 3600).
    pub away_secs: u16,
    /// V108-N22 Animated emotes and line effects rest while the app is hidden or minimized.
    pub pause_hidden: bool,
    /// V118-34 A channel's own clip or picture from cyex.tv while it's offline.
    pub offline_screens: OfflineScreens,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            block_ads: true,
            low_latency: true,
            quality: Quality::Auto,
            mini_corner: Corner::BottomRight,
            live_rewind: true,
            seek_step: 10,
            replay_minutes: 5,
            away_mode: AwayMode::Lowest,
            away_secs: 60,
            pause_hidden: true,
            offline_screens: OfflineScreens::Animated,
        }
    }
}

impl Schema for Player {
    fn sanitize(&mut self) {
        self.replay_minutes = self.replay_minutes.min(30);
        self.away_secs = self.away_secs.clamp(5, 3600);
    }
}

/// V108-N22 What a tab out of sight does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AwayMode {
    Off,
    #[default]
    Lowest,
    Audio,
}

/// V118-34 What an offline channel's screen from cyex.tv does. Off: not looked up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum OfflineScreens {
    #[default]
    Animated,
    Still,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Quality {
    /// The best that fits the player on screen.
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "source")]
    Source,
    #[serde(rename = "1080")]
    P1080,
    #[serde(rename = "720")]
    P720,
    #[serde(rename = "480")]
    P480,
    #[serde(rename = "360")]
    P360,
    #[serde(rename = "160")]
    P160,
}

/// A corner of the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualities_read_as_plain_names() {
        let p: Player = serde_json::from_str(r#"{"quality":"720","blockAds":false}"#).unwrap();
        assert_eq!((p.quality, p.block_ads, p.low_latency), (Quality::P720, false, true));
        assert_eq!(serde_json::to_value(Quality::Auto).unwrap(), "auto");
        assert_eq!(p.mini_corner, Corner::BottomRight);
        let p: Player = serde_json::from_str(r#"{"miniCorner":"topLeft"}"#).unwrap();
        assert_eq!(p.mini_corner, Corner::TopLeft);
    }

    #[test]
    fn live_rewind_defaults() {
        let p = Player::default();
        assert_eq!((p.live_rewind, p.seek_step), (true, 10));
        let p: Player = serde_json::from_str("{}").unwrap();
        assert_eq!((p.live_rewind, p.seek_step), (true, 10));
    }

    #[test]
    fn replay_defaults_to_five_minutes_and_stops_at_thirty() {
        assert_eq!(Player::default().replay_minutes, 5);
        let mut p: Player = serde_json::from_str(r#"{"replayMinutes":200}"#).unwrap();
        p.sanitize();
        assert_eq!(p.replay_minutes, 30);
        let mut p: Player = serde_json::from_str(r#"{"replayMinutes":0}"#).unwrap();
        p.sanitize();
        assert_eq!(p.replay_minutes, 0);
    }

    #[test]
    fn v118_34_offline_screens_move_by_default() {
        let p: Player = serde_json::from_str(r#"{"quality":"720"}"#).unwrap();
        assert_eq!(p.offline_screens, OfflineScreens::Animated);
        let p: Player = serde_json::from_str(r#"{"offlineScreens":"still"}"#).unwrap();
        assert_eq!(p.offline_screens, OfflineScreens::Still);
        assert_eq!(serde_json::to_value(OfflineScreens::Off).unwrap(), "off");
    }

    #[test]
    fn save_resources_keeps_old_behaviour_for_old_files() {
        // A file from before V108-N22 has none of the fields: lowest after a minute, emotes rest.
        let mut p: Player = serde_json::from_str(r#"{"quality":"720"}"#).unwrap();
        p.sanitize();
        assert_eq!((p.away_mode, p.away_secs, p.pause_hidden), (AwayMode::Lowest, 60, true));
        let mut p: Player = serde_json::from_str(r#"{"awayMode":"audio","awaySecs":2}"#).unwrap();
        p.sanitize();
        assert_eq!((p.away_mode, p.away_secs), (AwayMode::Audio, 5));
        assert_eq!(serde_json::to_value(AwayMode::Off).unwrap(), "off");
    }
}
