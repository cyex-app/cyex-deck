//! V115-ST1 The small side files next to the watch months: names, streams, clips, chat,
//! milestones and meta. Each carries `"v"`; all are written whole and atomically.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::FORMAT;

fn v1() -> u32 {
    FORMAT
}

/// Anything with a format version.
pub trait Versioned {
    fn version(&self) -> u32;
}

macro_rules! versioned {
    ($($t:ty),*) => {$(
        impl Versioned for $t {
            fn version(&self) -> u32 {
                self.v
            }
        }
    )*};
}

versioned!(Meta, Names, Milestones, Streams, Clips, ChatMonth);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    #[serde(default = "v1")]
    pub v: u32,
    /// First day kept, local.
    #[serde(default)]
    pub since: Option<String>,
    /// The UTC month written last; a new one closes it (compaction).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
}

impl Default for Meta {
    fn default() -> Self {
        Self { v: FORMAT, since: None, last: None }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Name {
    pub login: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    /// Last watched, UTC ms.
    #[serde(default)]
    pub seen: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Names {
    #[serde(default = "v1")]
    pub v: u32,
    #[serde(default)]
    pub channels: BTreeMap<String, Name>,
}

impl Default for Names {
    fn default() -> Self {
        Self { v: FORMAT, channels: BTreeMap::new() }
    }
}

impl Names {
    /// The id key a login belongs to, when one is known.
    pub fn id_of_login(&self, login: &str) -> Option<&str> {
        self.channels
            .iter()
            .find(|(k, n)| !k.starts_with('@') && n.login.eq_ignore_ascii_case(login))
            .map(|(k, _)| k.as_str())
    }

    /// `@login` keys become their id once known.
    pub fn resolve<'a>(&'a self, key: &'a str) -> &'a str {
        match crate::keys::login_of_key(key) {
            Some(login) => self.id_of_login(login).unwrap_or(key),
            None => key,
        }
    }

    pub fn login(&self, key: &str) -> String {
        self.channels
            .get(key)
            .map(|n| n.login.clone())
            .or_else(|| crate::keys::login_of_key(key).map(str::to_owned))
            .unwrap_or_else(|| key.to_owned())
    }

    pub fn name(&self, key: &str) -> String {
        self.channels.get(key).map(|n| n.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| self.login(key))
    }

    /// V115-ST20 The login when known (an `@login` key knows it), else empty: never the id.
    pub fn known_login(&self, key: &str) -> String {
        self.channels
            .get(key)
            .map(|n| n.login.clone())
            .filter(|l| !l.is_empty())
            .or_else(|| crate::keys::login_of_key(key).map(str::to_owned))
            .unwrap_or_default()
    }

    /// V115-ST20 The display name when known, else the login, else empty: never the id.
    pub fn known_name(&self, key: &str) -> String {
        self.channels.get(key).map(|n| n.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| self.known_login(key))
    }

    /// V115-ST21 How the channel shows (`show_name`), `None` when nothing is known.
    pub fn shown(&self, key: &str) -> Option<String> {
        Some(show_name(&self.known_login(key), &self.known_name(key))).filter(|s| !s.is_empty())
    }

    /// V115-ST20 A name the room or a report knows now: latest wins, the id keeps its data.
    pub fn learn(&mut self, key: &str, login: &str, name: &str) -> bool {
        if key.is_empty() || key.starts_with('@') || (login.is_empty() && name.is_empty()) {
            return false;
        }
        let n = self.channels.entry(key.to_owned()).or_default();
        let before = (n.login.clone(), n.name.clone());
        if !login.is_empty() {
            n.login = login.to_ascii_lowercase();
        }
        if !name.is_empty() {
            name.clone_into(&mut n.name);
        }
        before != (n.login.clone(), n.name.clone())
    }

    /// V115-ST27 The channel's picture as the app has it now (latest wins). Only for a
    /// channel with a name record (`learn` first); empty or unchanged: false.
    pub fn learn_avatar(&mut self, key: &str, avatar: &str) -> bool {
        let avatar = avatar.trim();
        let Some(n) = self.channels.get_mut(key).filter(|_| !avatar.is_empty()) else { return false };
        if n.avatar.as_deref() == Some(avatar) {
            return false;
        }
        n.avatar = Some(avatar.to_owned());
        true
    }
}

/// V115-ST21 The login, with the display name in brackets when it is more than a casing
/// change: `xiaoyou (小有)`, `xQc`. Same rule as the page's `showName`.
pub fn show_name(login: &str, name: &str) -> String {
    let (l, d) = (login.trim(), name.trim());
    if l.is_empty() {
        return d.to_owned();
    }
    if d.is_empty() || d.to_lowercase() == l.to_lowercase() {
        return if d.is_empty() { l } else { d }.to_owned();
    }
    format!("{l} ({d})")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Milestones {
    #[serde(default = "v1")]
    pub v: u32,
    /// Id -> when, UTC ms.
    #[serde(default)]
    pub reached: BTreeMap<String, i64>,
}

impl Default for Milestones {
    fn default() -> Self {
        Self { v: FORMAT, reached: BTreeMap::new() }
    }
}

/// Where a stream was left, by wall time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Resume {
    /// The piece's end, UTC ms.
    pub e: i64,
    /// Media second there.
    pub at: f64,
}

/// A stream (or a VOD that matches none, or a clip-free VOD key) and what was seen of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StreamRec {
    /// Channel key.
    pub c: String,
    /// Start (live) or publish time (VOD), unix s.
    pub st: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ti: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vod: Option<String>,
    /// Longest uptime seen, s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<f64>,
    /// VOD length, s.
    #[serde(default)]
    pub len: Option<f64>,
    /// Last category seen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub g: Option<String>,
    /// A VOD-only key's type: `archive`, `highlight` or `upload`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vk: Option<String>,
    /// Watched, ms (overlap between windows taken out).
    #[serde(default)]
    pub w: i64,
    /// Watched parts in media seconds: live, VOD.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pl: Vec<(f64, f64)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pv: Vec<(f64, f64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r: Option<Resume>,
}

impl StreamRec {
    /// Takes in what another record of the same stream saw (a VOD watched before its link was known).
    pub fn absorb(&mut self, other: StreamRec) {
        self.w += other.w;
        for (a, b) in other.pl {
            crate::range::insert(&mut self.pl, a, b, PART_TOL);
        }
        for (a, b) in other.pv {
            crate::range::insert(&mut self.pv, a, b, PART_TOL);
        }
        if other.r.is_some_and(|o| self.r.is_none_or(|r| o.e > r.e)) {
            self.r = other.r;
        }
        self.len = match (self.len, other.len) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        if self.vod.is_none() {
            self.vod = other.vod;
        }
    }
}

/// Watched parts closer than this are one.
pub const PART_TOL: f64 = 1.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Streams {
    #[serde(default = "v1")]
    pub v: u32,
    #[serde(default)]
    pub streams: BTreeMap<String, StreamRec>,
    /// VOD id -> stream key.
    #[serde(default)]
    pub vods: BTreeMap<String, String>,
}

impl Default for Streams {
    fn default() -> Self {
        Self { v: FORMAT, streams: BTreeMap::new(), vods: BTreeMap::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClipRec {
    /// Channel login.
    pub c: String,
    #[serde(default)]
    pub cn: String,
    #[serde(default)]
    pub ti: String,
    #[serde(default)]
    pub g: Option<String>,
    #[serde(default)]
    pub len: f64,
    #[serde(default)]
    pub plays: u32,
    /// Seconds watched.
    #[serde(default)]
    pub secs: f64,
    #[serde(default)]
    pub last: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clips {
    #[serde(default = "v1")]
    pub v: u32,
    #[serde(default)]
    pub clips: BTreeMap<String, ClipRec>,
}

impl Default for Clips {
    fn default() -> Self {
        Self { v: FORMAT, clips: BTreeMap::new() }
    }
}

/// One local day of one account's chat: messages per channel key, emote uses per
/// `provider:id`. Never the text.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChatDay {
    #[serde(default)]
    pub ch: BTreeMap<String, u32>,
    #[serde(default)]
    pub em: BTreeMap<String, u32>,
    /// V115-ST25 Messages per channel key and local hour (0..24) at send time, only the hours
    /// with any. Messages counted before 0.1.15 have none (`ch` minus these is unplaced).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hr: BTreeMap<String, BTreeMap<u8, u32>>,
}

impl ChatDay {
    pub fn messages(&self) -> u32 {
        self.ch.values().sum()
    }

    /// V115-ST25 Messages of the day per local hour.
    pub fn hours(&self) -> [u32; 24] {
        let mut out = [0; 24];
        for (h, n) in self.hr.values().flatten() {
            if let Some(x) = out.get_mut(usize::from(*h)) {
                *x += n;
            }
        }
        out
    }

    /// V115-ST25 Messages with an hour (counted since hours were kept).
    pub fn placed(&self) -> u32 {
        self.hr.values().flat_map(BTreeMap::values).sum()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatMonth {
    #[serde(default = "v1")]
    pub v: u32,
    #[serde(default)]
    pub days: BTreeMap<String, ChatDay>,
    /// `provider:id` -> emote name.
    #[serde(default)]
    pub names: BTreeMap<String, String>,
    /// V115-ST24 `provider:id` -> whether it moves, as chat drew it (7TV, BTTV, FFZ, cyex.tv;
    /// Twitch picks its own file). Missing for emotes counted before 0.1.15.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub an: BTreeMap<String, bool>,
}

impl Default for ChatMonth {
    fn default() -> Self {
        Self { v: FORMAT, days: BTreeMap::new(), names: BTreeMap::new(), an: BTreeMap::new() }
    }
}

impl ChatMonth {
    pub fn add(&mut self, other: &ChatMonth) {
        for (day, d) in &other.days {
            let mine = self.days.entry(day.clone()).or_default();
            for (c, n) in &d.ch {
                *mine.ch.entry(c.clone()).or_default() += n;
            }
            for (e, n) in &d.em {
                *mine.em.entry(e.clone()).or_default() += n;
            }
            for (c, hours) in &d.hr {
                let to = mine.hr.entry(c.clone()).or_default();
                for (h, n) in hours {
                    *to.entry(*h).or_default() += n;
                }
            }
        }
        for (k, v) in &other.names {
            self.names.insert(k.clone(), v.clone());
        }
        for (k, v) in &other.an {
            self.an.insert(k.clone(), *v);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.days.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v115_st21_show_name() {
        assert_eq!(show_name("forsen", "Forsen"), "Forsen");
        assert_eq!(show_name("xiaoyou", "小有僅此一家絕無分號"), "xiaoyou (小有僅此一家絕無分號)");
        assert_eq!(show_name("forsen", ""), "forsen");
        assert_eq!(show_name("", "Forsen"), "Forsen");
        assert_eq!(show_name("", ""), "");
    }

    #[test]
    fn v115_st20_names_never_show_the_id_and_latest_wins() {
        let mut n = Names::default();
        assert_eq!((n.known_login("123"), n.known_name("123"), n.shown("123")), (String::new(), String::new(), None));
        assert_eq!(n.known_login("@xqc"), "xqc");
        assert!(n.learn("123", "Old", "Old"));
        assert_eq!(n.shown("123").as_deref(), Some("Old"));
        assert!(n.learn("123", "new", "小有"));
        assert!(!n.learn("123", "new", ""));
        assert_eq!(n.shown("123").as_deref(), Some("new (小有)"));
        assert!(!n.learn("@x", "x", "X"));
        assert!(!n.learn("1", "", ""));
    }

    #[test]
    fn v115_st27_a_chat_channel_keeps_its_latest_picture() {
        let mut n = Names::default();
        assert!(!n.learn_avatar("123", "https://a/1.png"), "no record yet");
        n.learn("123", "satxris", "satxris");
        assert!(n.learn_avatar("123", "https://a/1.png"));
        assert!(!n.learn_avatar("123", "https://a/1.png"));
        assert!(!n.learn_avatar("123", " "));
        assert!(n.learn_avatar("123", "https://a/2.png"));
        assert_eq!(n.channels["123"].avatar.as_deref(), Some("https://a/2.png"));
    }

    #[test]
    fn shapes_match_the_spec() {
        let m: Meta = serde_json::from_str(r#"{"v":1,"since":"2026-12-13"}"#).unwrap();
        assert_eq!(m.since.as_deref(), Some("2026-12-13"));
        let s: Streams = serde_json::from_str(
            r#"{"v":1,"streams":{"71092938:1765612000":{"c":"71092938","st":1765612000,"ti":"x","vod":"2345","up":21600,"len":null}},"vods":{"2345":"71092938:1765612000"}}"#,
        )
        .unwrap();
        assert_eq!(s.streams["71092938:1765612000"].up, Some(21600.0));
        let c: ChatMonth =
            serde_json::from_str(r#"{"v":1,"days":{"2026-12-13":{"ch":{"71092938":12},"em":{"seventv:01F":4}}},"names":{"seventv:01F":"KEKW"}}"#)
                .unwrap();
        assert_eq!(c.days["2026-12-13"].messages(), 12);
        let n: Names = serde_json::from_str(r#"{"v":1,"channels":{"1":{"login":"xqc","name":"xQc","seen":5}}}"#).unwrap();
        assert_eq!(n.resolve("@xqc"), "1");
        assert_eq!(n.resolve("@nobody"), "@nobody");
        assert_eq!(n.name("@other"), "other");
    }
}
