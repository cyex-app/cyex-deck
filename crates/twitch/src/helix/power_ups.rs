//! V114-22 Custom Power-ups: Bits rewards a channel makes (`/bits/custom_power_ups`).
//! Read with `bits:read` or `channel:manage:power_ups`; create, change and delete need
//! `channel:manage:power_ups` (open beta since 2026/12/10, so the shapes may still move).
//! Twitch lets only the app that made a Power-up change or delete it.

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use super::{Auth, Data, get, request};
use crate::http::{empty, json};
use crate::{Http, Result};

#[derive(Deserialize)]
struct Pair {
    #[serde(default)]
    is_enabled: bool,
    #[serde(default, alias = "max_per_stream", alias = "max_per_user_per_stream", alias = "global_cooldown_seconds")]
    value: u64,
}

#[derive(Deserialize)]
struct Image {
    #[serde(default)]
    url_2x: String,
}

#[derive(Deserialize)]
struct Raw {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    prompt: String,
    #[serde(default)]
    bits: u64,
    image: Option<Image>,
    default_image: Option<Image>,
    #[serde(default)]
    background_color: String,
    #[serde(default)]
    is_enabled: bool,
    #[serde(default)]
    is_user_input_required: bool,
    max_per_stream_setting: Option<Pair>,
    max_per_user_per_stream_setting: Option<Pair>,
    global_cooldown_setting: Option<Pair>,
    #[serde(default)]
    is_paused: bool,
    #[serde(default = "yes")]
    is_in_stock: bool,
    redemptions_redeemed_current_stream: Option<u64>,
}

fn yes() -> bool {
    true
}

/// A limit that is on, with its value.
fn on(p: Option<Pair>) -> Option<u64> {
    p.filter(|p| p.is_enabled).map(|p| p.value)
}

/// One Custom Power-up.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashPowerUp")]
pub struct PowerUp {
    pub id: String,
    pub title: String,
    pub prompt: String,
    #[ts(type = "number")]
    pub bits: u64,
    /// The picture, 2x size.
    pub image: Option<String>,
    pub color: String,
    pub enabled: bool,
    pub paused: bool,
    pub in_stock: bool,
    pub input_required: bool,
    #[ts(type = "number | null")]
    pub max_per_stream: Option<u64>,
    #[ts(type = "number | null")]
    pub max_per_user: Option<u64>,
    #[ts(type = "number | null")]
    pub cooldown_seconds: Option<u64>,
    #[ts(type = "number | null")]
    pub redeemed: Option<u64>,
}

impl From<Raw> for PowerUp {
    fn from(r: Raw) -> Self {
        let pic = |i: Option<Image>| i.map(|i| i.url_2x).filter(|u| !u.is_empty());
        Self {
            id: r.id,
            title: r.title,
            prompt: r.prompt,
            bits: r.bits,
            image: pic(r.image).or_else(|| pic(r.default_image)),
            color: r.background_color,
            enabled: r.is_enabled,
            paused: r.is_paused,
            in_stock: r.is_in_stock,
            input_required: r.is_user_input_required,
            max_per_stream: on(r.max_per_stream_setting),
            max_per_user: on(r.max_per_user_per_stream_setting),
            cooldown_seconds: on(r.global_cooldown_setting),
            redeemed: r.redemptions_redeemed_current_stream,
        }
    }
}

/// The fields of a Power-up, for a new one or a change.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashPowerUpEdit")]
pub struct Edit {
    pub title: String,
    pub prompt: String,
    #[ts(type = "number")]
    pub bits: u64,
    /// `#RRGGBB`; empty lets Twitch pick one (a new Power-up only).
    pub color: String,
    pub enabled: bool,
    pub input_required: bool,
    #[ts(type = "number | null")]
    pub max_per_stream: Option<u64>,
    #[ts(type = "number | null")]
    pub max_per_user: Option<u64>,
    #[ts(type = "number | null")]
    pub cooldown_seconds: Option<u64>,
}

pub const TITLE_MAX: usize = 45;
pub const PROMPT_MAX: usize = 200;
pub const BITS_MIN: u64 = 10;
pub const BITS_MAX: u64 = 10_000;
pub const COOLDOWN_MAX: u64 = 604_800;

impl Edit {
    /// The first thing Twitch would refuse, in words; `None` when it looks fine.
    pub fn problem(&self) -> Option<String> {
        let title = self.title.trim().chars().count();
        if title == 0 {
            return Some("Give it a name.".into());
        }
        if title > TITLE_MAX {
            return Some(format!("The name can have up to {TITLE_MAX} characters."));
        }
        if !(BITS_MIN..=BITS_MAX).contains(&self.bits) {
            return Some(format!("Bits: {BITS_MIN} to {BITS_MAX}."));
        }
        if self.prompt.chars().count() > PROMPT_MAX {
            return Some(format!("The description can have up to {PROMPT_MAX} characters."));
        }
        if !self.color.is_empty() && !is_hex(&self.color) {
            return Some("The colour is #RRGGBB.".into());
        }
        if self.max_per_stream == Some(0) || self.max_per_user == Some(0) {
            return Some("A limit is 1 or more.".into());
        }
        if self.cooldown_seconds.is_some_and(|c| c == 0 || c > COOLDOWN_MAX) {
            return Some("The cooldown is 1 second to 7 days.".into());
        }
        None
    }

    fn body(&self) -> Value {
        let mut b = json!({
            "title": self.title.trim(),
            "bits": self.bits,
            "prompt": self.prompt.trim(),
            "is_enabled": self.enabled,
            "is_user_input_required": self.input_required,
            "is_max_per_stream_enabled": self.max_per_stream.is_some(),
            "is_max_per_user_per_stream_enabled": self.max_per_user.is_some(),
            "is_global_cooldown_enabled": self.cooldown_seconds.is_some(),
        });
        let m = b.as_object_mut().expect("an object");
        if !self.color.is_empty() {
            m.insert("background_color".into(), json!(self.color));
        }
        // A value goes with its switch only; Twitch wants it when the switch is on.
        for (key, v) in [
            ("max_per_stream", self.max_per_stream),
            ("max_per_user_per_stream", self.max_per_user),
            ("global_cooldown_seconds", self.cooldown_seconds),
        ] {
            if let Some(v) = v {
                m.insert(key.into(), json!(v));
            }
        }
        b
    }
}

fn is_hex(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// A quick switch on one Power-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename = "DashPowerUpSwitch")]
pub enum Switch {
    Enabled { on: bool },
    Paused { on: bool },
}

impl Switch {
    fn body(self) -> Value {
        match self {
            Self::Enabled { on } => json!({ "is_enabled": on }),
            Self::Paused { on } => json!({ "is_paused": on }),
        }
    }
}

/// All the channel's Custom Power-ups (up to 50), oldest id first.
pub async fn list(http: &Http, auth: Auth<'_>, broadcaster_id: &str) -> Result<Vec<PowerUp>> {
    let req = get(http, auth, "/bits/custom_power_ups").query(&[("broadcaster_id", broadcaster_id)]);
    let d: Data<Raw> = match json(req).await {
        Ok(d) => d,
        // "None found" is a 404 here.
        Err(crate::Error::Api { status: 404, .. }) => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    Ok(d.data.into_iter().map(PowerUp::from).collect())
}

/// Makes one; the answer is the Power-up as Twitch kept it.
pub async fn create(http: &Http, auth: Auth<'_>, broadcaster_id: &str, edit: &Edit) -> Result<Option<PowerUp>> {
    let req = request(http, auth, Method::POST, "/bits/custom_power_ups")
        .query(&[("broadcaster_id", broadcaster_id)])
        .json(&edit.body());
    let d: Data<Raw> = json(req).await?;
    Ok(d.data.into_iter().next().map(PowerUp::from))
}

pub async fn update(http: &Http, auth: Auth<'_>, broadcaster_id: &str, id: &str, edit: &Edit) -> Result<Option<PowerUp>> {
    patch(http, auth, broadcaster_id, id, edit.body()).await
}

pub async fn switch(http: &Http, auth: Auth<'_>, broadcaster_id: &str, id: &str, s: Switch) -> Result<Option<PowerUp>> {
    patch(http, auth, broadcaster_id, id, s.body()).await
}

async fn patch(http: &Http, auth: Auth<'_>, broadcaster_id: &str, id: &str, body: Value) -> Result<Option<PowerUp>> {
    let req = request(http, auth, Method::PATCH, "/bits/custom_power_ups")
        .query(&[("broadcaster_id", broadcaster_id), ("id", id)])
        .json(&body);
    let d: Data<Raw> = json(req).await?;
    Ok(d.data.into_iter().next().map(PowerUp::from))
}

pub async fn delete(http: &Http, auth: Auth<'_>, broadcaster_id: &str, id: &str) -> Result<()> {
    let req = request(http, auth, Method::DELETE, "/bits/custom_power_ups")
        .query(&[("broadcaster_id", broadcaster_id), ("id", id)]);
    empty(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit() -> Edit {
        Edit {
            title: " Sound ".into(),
            prompt: String::new(),
            bits: 100,
            color: String::new(),
            enabled: true,
            input_required: false,
            max_per_stream: None,
            max_per_user: None,
            cooldown_seconds: None,
        }
    }

    #[test]
    fn v114_22_reads_a_power_up_with_limits() {
        let d: Data<Raw> = serde_json::from_str(
            r##"{"data":[{"broadcaster_id":"1","id":"p1","title":"Confetti","prompt":"Say it","bits":250,
              "image":null,"default_image":{"url_1x":"a","url_2x":"b","url_4x":"c"},"background_color":"#9147FF",
              "is_enabled":true,"is_user_input_required":true,
              "max_per_stream_setting":{"is_enabled":true,"max_per_stream":5},
              "max_per_user_per_stream_setting":{"is_enabled":false,"max_per_user_per_stream":0},
              "global_cooldown_setting":{"is_enabled":true,"global_cooldown_seconds":60},
              "is_paused":false,"is_in_stock":true,"redemptions_redeemed_current_stream":null,"cooldown_expires_at":null}]}"##,
        )
        .unwrap();
        let p = PowerUp::from(d.data.into_iter().next().unwrap());
        assert_eq!((p.bits, p.max_per_stream, p.max_per_user, p.cooldown_seconds), (250, Some(5), None, Some(60)));
        assert_eq!(p.image.as_deref(), Some("b"));
        assert!(p.input_required && p.redeemed.is_none());
    }

    #[test]
    fn v114_22_a_body_carries_a_value_only_with_its_switch() {
        let b = edit().body();
        assert_eq!(b["title"], "Sound");
        assert_eq!(b["is_max_per_stream_enabled"], false);
        assert!(b.get("max_per_stream").is_none() && b.get("background_color").is_none());
        let e = Edit { max_per_user: Some(2), cooldown_seconds: Some(30), color: "#145AFF".into(), ..edit() };
        let b = e.body();
        assert_eq!((b["max_per_user_per_stream"].clone(), b["global_cooldown_seconds"].clone()), (json!(2), json!(30)));
        assert_eq!(b["background_color"], "#145AFF");
    }

    #[test]
    fn v114_22_problems_are_found_before_asking_twitch() {
        assert!(edit().problem().is_none());
        assert!(Edit { title: "  ".into(), ..edit() }.problem().is_some());
        assert!(Edit { title: "x".repeat(46), ..edit() }.problem().is_some());
        assert!(Edit { bits: 9, ..edit() }.problem().is_some());
        assert!(Edit { bits: 10_001, ..edit() }.problem().is_some());
        assert!(Edit { color: "blue".into(), ..edit() }.problem().is_some());
        assert!(Edit { max_per_stream: Some(0), ..edit() }.problem().is_some());
        assert!(Edit { cooldown_seconds: Some(604_801), ..edit() }.problem().is_some());
    }

    #[test]
    fn v114_22_switches_send_one_field() {
        assert_eq!(Switch::Paused { on: true }.body(), json!({ "is_paused": true }));
        assert_eq!(Switch::Enabled { on: false }.body(), json!({ "is_enabled": false }));
    }
}
