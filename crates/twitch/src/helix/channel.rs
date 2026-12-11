//! 1.35 The broadcaster's own channel: the current title, category, language and tags
//! (`GET /channels`), editing them (`PATCH /channels`, `channel:manage:broadcast`) and
//! searching categories to pick one (`GET /search/categories`).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

use super::{Auth, Data, get, request};
use crate::http::{empty, json};
use crate::{Http, Result};

/// What the channel shows now.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all(serialize = "camelCase"))]
#[ts(rename_all = "camelCase", export, rename = "BroadcastInfo")]
pub struct ChannelInfo {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub game_id: String,
    #[serde(default)]
    pub game_name: String,
    /// Two-letter language code, e.g. `en`.
    #[serde(default)]
    pub broadcaster_language: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Reads the channel's title, category, language and tags.
pub async fn info(http: &Http, auth: Auth<'_>, broadcaster_id: &str) -> Result<ChannelInfo> {
    let req = get(http, auth, "/channels").query(&[("broadcaster_id", broadcaster_id)]);
    let d: Data<ChannelInfo> = json(req).await?;
    Ok(d.data.into_iter().next().unwrap_or_default())
}

/// V114-16 What only Helix tells and sets (`GET`/`PATCH /channels`): the content
/// classification labels switched on and whether the stream is branded content.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all(serialize = "camelCase"))]
#[ts(rename_all = "camelCase", export, rename = "BroadcastExtras")]
pub struct Extras {
    /// Label ids that are on, e.g. `MatureGame`.
    #[serde(default)]
    pub content_classification_labels: Vec<String>,
    #[serde(default)]
    pub is_branded_content: bool,
}

/// V114-16 Reads the labels and the branded-content flag (`channel:manage:broadcast`).
pub async fn extras(http: &Http, auth: Auth<'_>, broadcaster_id: &str) -> Result<Extras> {
    let req = get(http, auth, "/channels").query(&[("broadcaster_id", broadcaster_id)]);
    let d: Data<Extras> = json(req).await?;
    Ok(d.data.into_iter().next().unwrap_or_default())
}

/// V114-16 The label ids Twitch knows (Get Content Classification Labels).
pub const LABELS: [&str; 7] = [
    "DebatedSocialIssuesAndPolitics",
    "DrugsIntoxication",
    "Gambling",
    "MatureGame",
    "ProfanityVulgarity",
    "SexualThemes",
    "ViolentGraphic",
];

/// V114-16 One label turned on or off.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LabelChange")]
pub struct LabelChange {
    pub id: String,
    pub is_enabled: bool,
}

/// V114-16 Twitch's tag rules: at most 10, 25 characters each, letters and digits only.
/// Duplicates (any case) and empty ones drop; a leading `#` is ignored.
pub fn clean_tags(tags: &[String]) -> std::result::Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t = t.trim().trim_start_matches('#');
        if t.is_empty() {
            continue;
        }
        if !t.chars().all(char::is_alphanumeric) {
            return Err(format!("“{t}” has a space or symbol. Tags are letters and digits only."));
        }
        if t.chars().count() > 25 {
            return Err(format!("“{t}” is over 25 characters."));
        }
        if !out.iter().any(|o| o.to_lowercase() == t.to_lowercase()) {
            out.push(t.to_owned());
        }
    }
    if out.len() > 10 {
        return Err("A stream can have 10 tags at most.".into());
    }
    Ok(out)
}

/// A change to the channel. Only the set fields are sent.
#[derive(Clone, Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ChannelEdit")]
pub struct Edit {
    pub title: Option<String>,
    /// `""` clears the category.
    pub game_id: Option<String>,
    /// The category's name. GQL sends it next to the id (D30); Helix ignores it.
    #[serde(default)]
    pub game_name: Option<String>,
    pub language: Option<String>,
    pub tags: Option<Vec<String>>,
    /// V114-16 Labels to turn on or off. Helix only.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub labels: Option<Vec<LabelChange>>,
    /// V114-16 Branded content on or off. Helix only.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub branded: Option<bool>,
}

impl Edit {
    /// V114-16 Splits off what only Helix can set: `(the rest, labels and branded)`.
    pub fn split_extras(self) -> (Edit, Edit) {
        let extra = Edit { labels: self.labels, branded: self.branded, ..Edit::default() };
        let rest = Edit { labels: None, branded: None, ..self };
        (rest, extra)
    }

    /// Nothing set.
    pub fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.game_id.is_none()
            && self.language.is_none()
            && self.tags.is_none()
            && self.labels.is_none()
            && self.branded.is_none()
    }

    fn body(&self) -> Map<String, Value> {
        let mut m = Map::new();
        if let Some(t) = &self.title {
            m.insert("title".into(), t.clone().into());
        }
        if let Some(g) = &self.game_id {
            m.insert("game_id".into(), g.clone().into());
        }
        if let Some(l) = &self.language {
            m.insert("broadcaster_language".into(), l.clone().into());
        }
        if let Some(tags) = &self.tags {
            m.insert("tags".into(), tags.clone().into());
        }
        if let Some(labels) = &self.labels {
            // MatureGame follows the category; Twitch rejects or ignores it here.
            let list = labels.iter().filter(|l| l.id != "MatureGame").map(|l| serde_json::json!({ "id": l.id, "is_enabled": l.is_enabled }));
            m.insert("content_classification_labels".into(), list.collect::<Vec<_>>().into());
        }
        if let Some(b) = self.branded {
            m.insert("is_branded_content".into(), b.into());
        }
        m
    }
}

/// 1.35 Edits the title, category, language or tags. Needs `channel:manage:broadcast`.
pub async fn set_info(http: &Http, auth: Auth<'_>, broadcaster_id: &str, edit: &Edit) -> Result<()> {
    let req = request(http, auth, reqwest::Method::PATCH, "/channels")
        .query(&[("broadcaster_id", broadcaster_id)])
        .json(&Value::Object(edit.body()));
    empty(req).await
}

/// A category (game) to set as the channel's.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all(serialize = "camelCase"))]
#[ts(rename_all = "camelCase", export, rename = "CategoryHit")]
pub struct Category {
    pub id: String,
    pub name: String,
    /// Box art, with `{width}x{height}` placeholders.
    #[serde(default)]
    pub box_art_url: String,
}

/// 1.35 Categories whose name matches `query`, to change the channel's category.
pub async fn search_categories(http: &Http, auth: Auth<'_>, query: &str) -> Result<Vec<Category>> {
    let req = get(http, auth, "/search/categories").query(&[("query", query), ("first", "20")]);
    let d: Data<Category> = json(req).await?;
    Ok(d.data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_parses() {
        let d: Data<ChannelInfo> = serde_json::from_str(
            r#"{"data":[{"broadcaster_id":"1","broadcaster_login":"b","broadcaster_name":"B",
            "broadcaster_language":"en","game_id":"509658","game_name":"Just Chatting","title":"hello",
            "delay":0,"tags":["English","VTuber"],"content_classification_labels":[],"is_branded_content":false}]}"#,
        )
        .unwrap();
        let c = d.data.into_iter().next().unwrap();
        assert_eq!(
            (c.title.as_str(), c.game_name.as_str()),
            ("hello", "Just Chatting")
        );
        assert_eq!(c.tags, ["English", "VTuber"]);
    }

    #[test]
    fn edit_sends_only_set_fields() {
        let b = Edit {
            title: Some("new".into()),
            game_id: Some(String::new()),
            ..Edit::default()
        }
        .body();
        assert_eq!(b["title"], "new");
        assert_eq!(b["game_id"], "");
        assert!(!b.contains_key("tags") && !b.contains_key("broadcaster_language"));
    }

    #[test]
    fn v114_16_extras_parse_and_send() {
        let d: Data<Extras> = serde_json::from_str(
            r#"{"data":[{"title":"x","content_classification_labels":["MatureGame","Gambling"],"is_branded_content":true}]}"#,
        )
        .unwrap();
        assert_eq!(d.data[0].content_classification_labels, ["MatureGame", "Gambling"]);
        assert!(d.data[0].is_branded_content);
        let edit = Edit {
            labels: Some(vec![LabelChange { id: "Gambling".into(), is_enabled: false }]),
            branded: Some(false),
            ..Edit::default()
        };
        let (rest, extra) = edit.split_extras();
        assert!(rest.is_empty() && !extra.is_empty());
        let b = extra.body();
        assert_eq!(b["content_classification_labels"][0]["id"], "Gambling");
        assert_eq!(b["content_classification_labels"][0]["is_enabled"], false);
        assert_eq!(b["is_branded_content"], false);
        assert!(!b.contains_key("title"));
        let mature = Edit {
            labels: Some(vec![
                LabelChange { id: "MatureGame".into(), is_enabled: true },
                LabelChange { id: "Gambling".into(), is_enabled: true },
            ]),
            ..Edit::default()
        };
        let l = &mature.body()["content_classification_labels"];
        assert_eq!(l.as_array().unwrap().len(), 1);
        assert_eq!(l[0]["id"], "Gambling");
    }

    #[test]
    fn v114_16_tags_follow_twitchs_rules() {
        let t = |v: &[&str]| clean_tags(&v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert_eq!(t(&[" #English ", "", "english", "RPG"]).unwrap(), ["English", "RPG"]);
        assert!(t(&["two words"]).is_err());
        assert!(t(&["abcdefghijklmnopqrstuvwxyz"]).is_err());
        assert!(t(&["a1", "b2", "c3", "d4", "e5", "f6", "g7", "h8", "i9", "j0", "k1"]).is_err());
        assert!(t(&["ひらがな"]).is_ok());
    }

    #[test]
    fn categories_parse() {
        let d: Data<Category> = serde_json::from_str(
            r#"{"data":[{"id":"33214","name":"Fortnite","box_art_url":"https://x/{width}x{height}.jpg"}]}"#,
        )
        .unwrap();
        assert_eq!(
            (d.data[0].id.as_str(), d.data[0].name.as_str()),
            ("33214", "Fortnite")
        );
    }
}
