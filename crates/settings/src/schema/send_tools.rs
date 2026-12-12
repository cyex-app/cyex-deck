//! V114-39 / V114-40 What happens to your own messages on the way out: shortened links and a
//! name colour that changes after each message. Both off by default.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// V114-40 Which service shortens the links you send.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ShortenService {
    /// Links go out as typed.
    #[default]
    Off,
    IsGd,
    VGd,
    /// The address in `template`, with `{url}` where the link goes.
    Custom,
}

/// V114-40 Shorten links you send. Off by default; nothing is looked up while it is off.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct ShortenLinks {
    pub service: ShortenService,
    /// An `https://` address with `{url}` in it; answers with the short link as plain text.
    pub template: String,
    /// Links longer than this many characters are shortened.
    pub min_length: u16,
}

/// Link lengths the setting takes.
pub const SHORTEN_LENGTHS: std::ops::RangeInclusive<u16> = 20..=200;
pub const SHORTEN_DEFAULT: u16 = 40;
const MAX_TEMPLATE: usize = 300;

impl Default for ShortenLinks {
    fn default() -> Self {
        Self { service: ShortenService::Off, template: String::new(), min_length: SHORTEN_DEFAULT }
    }
}

impl ShortenLinks {
    pub(super) fn sanitize(&mut self) {
        self.min_length = self.min_length.clamp(*SHORTEN_LENGTHS.start(), *SHORTEN_LENGTHS.end());
        self.template = self.template.trim().chars().take(MAX_TEMPLATE).collect();
        // A custom service with nothing usable behind it is the same as off.
        if self.service == ShortenService::Custom && !valid_template(&self.template) {
            self.service = ShortenService::Off;
        }
    }
}

/// An `https://` address with `{url}` in it once, after the host (so the link can't pick the
/// server), and no spaces.
pub fn valid_template(t: &str) -> bool {
    let Some(rest) = t.strip_prefix("https://") else { return false };
    let host_end = rest.find(['/', '?']);
    let at = rest.find("{url}");
    !t.contains(char::is_whitespace)
        && t.matches("{url}").count() == 1
        && matches!((host_end, at), (Some(h), Some(a)) if h > 0 && h < a)
}

/// V114-39 Name colour cycle. Which accounts have it, and the colours they go through.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct ColorCycle {
    /// User ids of the accounts that cycle. Empty: off.
    pub accounts: Vec<String>,
    /// `#rrggbb` colours in order. Empty: the preset list. Hex colours need Prime or Turbo.
    pub colors: Vec<String>,
}

pub const MAX_CYCLE_COLORS: usize = 20;
pub const MAX_CYCLE_ACCOUNTS: usize = 20;

impl ColorCycle {
    pub(super) fn sanitize(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.accounts.retain(|a| !a.trim().is_empty() && seen.insert(a.clone()));
        self.accounts.truncate(MAX_CYCLE_ACCOUNTS);
        let mut colors = Vec::new();
        for c in &self.colors {
            if let Some(hex) = cyex_core::color::normalize_accent(c) && !colors.contains(&hex) {
                colors.push(hex);
            }
        }
        colors.truncate(MAX_CYCLE_COLORS);
        self.colors = colors;
    }

    pub fn on_for(&self, account: &str) -> bool {
        self.accounts.iter().any(|a| a == account)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shorten_defaults_off_and_clamps() {
        let mut s = ShortenLinks::default();
        assert_eq!((s.service, s.min_length), (ShortenService::Off, 40));
        s.min_length = 5;
        s.sanitize();
        assert_eq!(s.min_length, 20);
        s.min_length = 900;
        s.sanitize();
        assert_eq!(s.min_length, 200);
        let old: ShortenLinks = serde_json::from_str("{}").unwrap();
        assert_eq!(old, ShortenLinks::default());
    }

    #[test]
    fn a_custom_service_needs_a_good_template() {
        for bad in ["", "http://x.test/?u={url}", "https://x.test/", "https://x.test/{url}{url}", "https://x.test/ {url}", "https://{url}", "https://{url}/a", "https:///{url}"] {
            let mut s = ShortenLinks { service: ShortenService::Custom, template: bad.into(), ..Default::default() };
            s.sanitize();
            assert_eq!(s.service, ShortenService::Off, "{bad}");
        }
        let mut s = ShortenLinks { service: ShortenService::Custom, template: " https://x.test/s?u={url} ".into(), ..Default::default() };
        s.sanitize();
        assert_eq!((s.service, s.template.as_str()), (ShortenService::Custom, "https://x.test/s?u={url}"));
    }

    #[test]
    fn cycle_colors_are_cleaned() {
        let mut c = ColorCycle {
            accounts: vec!["1".into(), "".into(), "1".into(), "2".into()],
            colors: vec!["#FF0000".into(), "nope".into(), "ff0000".into(), "#00ff00".into()],
        };
        c.sanitize();
        assert_eq!(c.accounts, ["1", "2"]);
        assert_eq!(c.colors, ["#ff0000", "#00ff00"]);
        assert!(c.on_for("2") && !c.on_for("3"));
        assert_eq!(ColorCycle::default().accounts.len(), 0);
    }
}
