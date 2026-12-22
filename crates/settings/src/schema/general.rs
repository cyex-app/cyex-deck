use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{DiscordActivity, Schema, Sound};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct General {
    // captions-ui
    pub captions: super::Captions,
    /// 2.1 Chat font family: one of `FONTS`. Empty uses the app font (IBM Plex Sans).
    pub chat_font_family: String,
    /// 2.1 Chat font size in px.
    /// V113-28 15 px by default since 0.1.12 (was 13); saved values keep theirs.
    pub chat_font_size: u8,
    /// V105-03 How many px larger than chat text the pinned message is.
    pub pinned_size_step: u8,
    /// 2.1 Side the chat sits on, next to the player or a clip (1.19).
    pub chat_position: ChatPosition,
    /// 3.6, 2.7 Tooltips that explain the app.
    pub tooltips: bool,
    /// U2 Minimizing the main window hides it to the tray.
    pub minimize_to_tray: bool,
    /// V110-U50 Closing the main window hides it to the tray; Quit in the tray menu quits.
    pub close_to_tray: bool,
    /// V110-U50 The "still running in the tray" toast was shown once. Not a setting.
    pub close_to_tray_told: bool,
    /// V103-11 The mouse wheel glides in every scrollable area, as in Chatterino. The page
    /// does it, so a change applies at once.
    pub smooth_scroll: bool,
    /// U4
    pub streamer: StreamerMode,
    /// V105-20
    pub updates: Updates,
    /// V1051-01
    pub sound: Sound,
    /// V107-Mo The last settings searches, newest first. Local only (not in exports).
    pub recent_searches: Vec<String>,
    /// V111-60 The one-time Coming from Chatterino hint was shown and closed, or an import
    /// from Settings › Import ran. Not a setting.
    pub chatterino_offered: bool,
    /// V116-10 Discord activity while you watch. Off by default. The V108-N26 key
    /// `discordPresence` (never in a release) is ignored: sharing needs a fresh yes.
    pub discord: DiscordActivity,
    /// V116-42 Settings › About › Debug report: the app records its own activity into a local
    /// file for a report the user chooses to send. Off by default, also on existing installs.
    pub diagnostics: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            // captions-ui
            captions: super::Captions::default(),
            chat_font_family: String::new(),
            chat_font_size: 15,
            pinned_size_step: 1,
            chat_position: ChatPosition::Right,
            tooltips: true,
            minimize_to_tray: false,
            close_to_tray: false,
            close_to_tray_told: false,
            smooth_scroll: true,
            streamer: StreamerMode::default(),
            updates: Updates::default(),
            sound: Sound::default(),
            recent_searches: Vec::new(),
            chatterino_offered: false,
            discord: DiscordActivity::default(),
            diagnostics: false,
        }
    }
}

impl Schema for General {
    fn sanitize(&mut self) {
        // captions-ui
        self.captions.sanitize();
        self.chat_font_size = self.chat_font_size.clamp(9, 32);
        self.pinned_size_step = self.pinned_size_step.min(MAX_PINNED_STEP);
        self.chat_font_family = font_or_default(&self.chat_font_family);
        let apps = &mut self.streamer.apps;
        for a in apps.iter_mut() {
            *a = a.trim().chars().take(MAX_APP_CHARS).collect();
        }
        let mut seen: Vec<String> = Vec::new();
        apps.retain(|a| {
            let key = a.to_lowercase();
            let keep = !a.is_empty() && !seen.contains(&key);
            seen.push(key);
            keep
        });
        apps.truncate(MAX_APPS);
        self.updates.skip = self.updates.skip.trim().to_owned();
        if cyex_core::version::parse(&self.updates.skip).is_none() {
            self.updates.skip.clear();
        }
        self.sound.sanitize();
        sanitize_recent(&mut self.recent_searches);
        self.discord.sanitize();
    }
}

/// V105-20 Update checks against the GitHub releases.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Updates {
    /// At startup and every 8 hours.
    pub check: bool,
    pub prereleases: bool,
    /// A version the user skipped; not offered again by the timed check.
    pub skip: String,
}

impl Default for Updates {
    fn default() -> Self {
        Self {
            check: true,
            prereleases: true,
            skip: String::new(),
        }
    }
}

/// V105-03 Most the pinned message can be larger than chat text, in px.
const MAX_PINNED_STEP: u8 = 8;
const MAX_RECENT: usize = 5;
const MAX_RECENT_CHARS: usize = 80;
const MAX_APPS: usize = 30;
const MAX_APP_CHARS: usize = 80;

/// Fonts-fixed (user, 2026/10/16) The only fonts there are, in list order. The first six
/// come with the app (`ui/src/design/fonts.css`), the last two are always on Windows.
pub const FONTS: [&str; 8] = [
    "Inter",
    "Roboto",
    "Open Sans",
    "Lato",
    "JetBrains Mono",
    "IBM Plex Sans",
    "Segoe UI",
    "Arial",
];

/// A saved font name as the list spells it. Anything not in the list, including a font
/// from an older version, is the app font (empty), silently. IBM Plex Sans is the app
/// font, so it is stored as empty too.
pub fn font_or_default(name: &str) -> String {
    FONTS
        .iter()
        .find(|f| f.eq_ignore_ascii_case(name.trim()))
        .filter(|f| **f != "IBM Plex Sans")
        .map(|f| (*f).to_owned())
        .unwrap_or_default()
}

/// U4 Streamer mode hides what viewers of your stream shouldn't see.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct StreamerMode {
    pub when: StreamerWhen,
    /// Exe names that count as streaming for `Auto`.
    pub apps: Vec<String>,
    /// Link previews, thumbnails and cards.
    pub hide_link_previews: bool,
    /// Profile pictures on usercards, blurred until clicked (V108-C09).
    pub hide_avatars: bool,
    /// Timeouts, bans and deleted-message lines.
    pub hide_mod_actions: bool,
    /// Whispers in chat and their pop-ups.
    pub hide_whispers: bool,
    /// Windows notifications.
    pub no_notifications: bool,
    /// Mention, highlight and whisper sounds.
    pub mute_sounds: bool,
    /// V115-ST15 The Stats page and milestone cards.
    pub hide_stats: bool,
}

impl Default for StreamerMode {
    fn default() -> Self {
        Self {
            when: StreamerWhen::Auto,
            apps: DEFAULT_APPS.iter().map(|a| (*a).to_owned()).collect(),
            hide_link_previews: true,
            hide_avatars: true,
            hide_mod_actions: true,
            hide_whispers: true,
            no_notifications: true,
            mute_sounds: false,
            hide_stats: true,
        }
    }
}

/// Streaming and recording apps Chatterino also looks for, plus Streamlabs.
const DEFAULT_APPS: [&str; 8] = [
    "obs64.exe",
    "obs32.exe",
    "obs.exe",
    "Streamlabs OBS.exe",
    "PRISMLiveStudio.exe",
    "XSplit.Core.exe",
    "TwitchStudio.exe",
    "vMix64.exe",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum StreamerWhen {
    Off,
    On,
    /// While one of the apps runs.
    #[default]
    Auto,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ChatPosition {
    Left,
    #[default]
    Right,
    Top,
    Bottom,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_font_outside_the_list_becomes_the_app_font() {
        let load = |f: &str| {
            let mut g: General = serde_json::from_str(&format!(r#"{{"chatFontFamily":"{f}"}}"#)).unwrap();
            g.sanitize();
            g.chat_font_family
        };
        assert_eq!(load("Lato"), "Lato");
        assert_eq!(load(" segoe ui "), "Segoe UI");
        assert_eq!(load("Comic Sans MS"), "");
        assert_eq!(load("My Font"), "");
        assert_eq!(load("IBM Plex Sans"), "");
        assert_eq!(load(""), "");
    }

    #[test]
    fn old_settings_with_font_files_still_load() {
        let json = r#"{"chatFontFamily":"My Font","fonts":[{"name":"My Font","file":"abc123.ttf"}],"chatFontSize":15}"#;
        let mut g: General = serde_json::from_str(json).unwrap();
        g.sanitize();
        assert_eq!(g.chat_font_family, "");
        assert_eq!(g.chat_font_size, 15);
    }

    #[test]
    fn every_font_in_the_list_is_bundled_or_on_windows() {
        const CSS: &str = include_str!("../../../../ui/src/design/fonts.css");
        const TS: &str = include_str!("../../../../ui/src/design/fonts.ts");
        for name in FONTS {
            assert!(TS.contains(&format!("'{name}'")), "{name} missing in fonts.ts");
            if !matches!(name, "Segoe UI" | "Arial") {
                assert!(CSS.contains(&format!("font-family: '{name}'")), "{name} missing in fonts.css");
            }
        }
    }

    #[test]
    fn v113_28_chat_text_is_15_px_by_default_and_saved_sizes_stay() {
        assert_eq!(General::default().chat_font_size, 15);
        let g: General = serde_json::from_str(r#"{"chatFontSize":13}"#).unwrap();
        assert_eq!(g.chat_font_size, 13);
    }

    #[test]
    fn updates_default_on_and_a_junk_skip_is_cleared() {
        let u = General::default().updates;
        assert!(u.check && u.prereleases && u.skip.is_empty());
        let mut g = General::default();
        g.updates.skip = " 0.1.6 ".into();
        g.sanitize();
        assert_eq!(g.updates.skip, "0.1.6");
        g.updates.skip = "latest".into();
        g.sanitize();
        assert_eq!(g.updates.skip, "");
    }

    #[test]
    fn pinned_step_defaults_to_one_and_stops_at_eight() {
        assert_eq!(General::default().pinned_size_step, 1);
        assert_eq!(serde_json::from_str::<General>("{}").unwrap().pinned_size_step, 1);
        let mut g = General { pinned_size_step: 20, ..General::default() };
        g.sanitize();
        assert_eq!(g.pinned_size_step, 8);
        g.pinned_size_step = 0;
        g.sanitize();
        assert_eq!(g.pinned_size_step, 0);
    }
}

/// V107-Mo Trimmed, no empties, no repeats (any case), the newest 5.
fn sanitize_recent(list: &mut Vec<String>) {
    let mut seen: Vec<String> = Vec::new();
    list.retain_mut(|s| {
        *s = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_RECENT_CHARS).collect();
        let key = s.to_lowercase();
        let keep = !s.is_empty() && !seen.contains(&key);
        seen.push(key);
        keep
    });
    list.truncate(MAX_RECENT);
}

#[cfg(test)]
mod recent_tests {
    use super::*;

    #[test]
    fn recent_searches_are_clean() {
        let mut g = General {
            recent_searches: ["  Font ", "font", "", "a", "b", "c", "d", "e"].map(String::from).to_vec(),
            ..General::default()
        };
        g.sanitize();
        assert_eq!(g.recent_searches, ["Font", "a", "b", "c", "d"]);
    }

    #[test]
    fn removed_discord_presence_key_in_old_files_is_ignored() {
        let g: General = serde_json::from_str(r#"{"discordPresence":true,"chatFontSize":15}"#).unwrap();
        assert_eq!(g.chat_font_size, 15);
        // V116-10 The old switch doesn't turn the new sharing on.
        assert!(!g.discord.share);
    }
}
