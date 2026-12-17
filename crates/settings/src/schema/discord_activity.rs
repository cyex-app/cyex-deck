//! V116-10 Discord activity: what your Discord profile may say while you watch (off by default).
//! Kept on this PC: never in exports or share codes, and an import can't turn it on
//! (`store::keep_local`, `store::without_private`).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Most channels on the never-share list.
pub const MAX_NEVER: usize = 200;
const MAX_ID: usize = 20;
const MAX_LOGIN: usize = 25;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct DiscordActivity {
    /// Share anything at all.
    pub share: bool,
    pub detail: DiscordDetail,
    /// Channels never named: watching one shows the generic level.
    pub never: Vec<NeverShare>,
}

/// How much the activity says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DiscordDetail {
    /// Only that you watch Twitch.
    #[default]
    Generic,
    /// The channel's name and picture.
    Channel,
}

/// A channel on the never-share list: matched by id, the login is for display.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct NeverShare {
    pub id: String,
    pub login: String,
}

impl DiscordActivity {
    /// Ids digits only, logins Twitch-shaped (lower case), no repeats, at most `MAX_NEVER`.
    pub fn sanitize(&mut self) {
        let mut seen: Vec<String> = Vec::new();
        self.never.retain_mut(|c| {
            c.id = c.id.trim().to_owned();
            c.login = c.login.trim().to_ascii_lowercase();
            let ok_id = !c.id.is_empty() && c.id.len() <= MAX_ID && c.id.bytes().all(|b| b.is_ascii_digit());
            let ok_login =
                c.login.len() <= MAX_LOGIN && c.login.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
            if !ok_login {
                c.login.clear();
            }
            let keep = ok_id && !seen.contains(&c.id);
            if keep {
                seen.push(c.id.clone());
            }
            keep
        });
        self.never.truncate(MAX_NEVER);
    }

    pub fn never_shares(&self, channel_id: &str) -> bool {
        self.never.iter().any(|c| c.id == channel_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(id: &str, login: &str) -> NeverShare {
        NeverShare {
            id: id.into(),
            login: login.into(),
        }
    }

    #[test]
    fn off_and_generic_by_default() {
        let d = DiscordActivity::default();
        assert!(!d.share);
        assert_eq!(d.detail, DiscordDetail::Generic);
        assert!(d.never.is_empty());
        let j: DiscordActivity = serde_json::from_str("{}").unwrap();
        assert_eq!(j, d);
    }

    #[test]
    fn never_list_is_cleaned_and_capped() {
        let mut d = DiscordActivity {
            never: vec![
                n(" 123 ", " XQC "),
                n("123", "dup"),
                n("", "x"),
                n("12a", "x"),
                n("9", "bad login!"),
                n("123456789012345678901", "long"),
            ],
            ..DiscordActivity::default()
        };
        d.sanitize();
        assert_eq!(d.never, [n("123", "xqc"), n("9", "")]);
        d.never = (0..300).map(|i| n(&i.to_string(), "a")).collect();
        d.sanitize();
        assert_eq!(d.never.len(), MAX_NEVER);
        assert!(d.never_shares("0") && !d.never_shares("250"));
    }

    #[test]
    fn an_unknown_detail_is_refused() {
        assert!(serde_json::from_str::<DiscordActivity>(r#"{"detail":"title"}"#).is_err());
        let d: DiscordActivity = serde_json::from_str(r#"{"share":true,"detail":"channel"}"#).unwrap();
        assert!(d.share);
        assert_eq!(d.detail, DiscordDetail::Channel);
    }
}
