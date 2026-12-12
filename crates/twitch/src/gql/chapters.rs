//! V114-25 A VOD's chapters: where the category changed during the broadcast, and any named
//! moment Twitch lists with them. Public, no sign-in. Checked 2026/12/11: `moments` takes
//! `momentRequestType: VIDEO_CHAPTER_MARKERS` (GAME_CHANGE is not in the enum); a video
//! without chapters answers an empty list.

use serde::{Deserialize, Serialize};
use serde_json::json;
use ts_rs::TS;

use super::{Auth, query};
use crate::{Http, Result};

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Chapter {
    pub id: String,
    /// Seconds from the video's start.
    pub start: f32,
    /// Seconds.
    pub length: f32,
    /// The category's name, or the moment's own name.
    pub title: String,
    /// A second line Twitch gives some moments; empty mostly.
    pub detail: String,
    /// The category's box art.
    pub art: Option<String>,
}

/// The chapters of a video, in time order. Empty when it has none or was deleted.
pub async fn chapters(http: &Http, id: &str) -> Result<Vec<Chapter>> {
    let q = "query($id: ID!) { video(id: $id) { moments(momentRequestType: VIDEO_CHAPTER_MARKERS) { edges { node { \
             id description subDescription positionMilliseconds durationMilliseconds \
             details { __typename ... on GameChangeMomentDetails { game { displayName boxArtURL(width: 40, height: 53) } } } } } } } }";
    let data: Data = query(http, Auth::PUBLIC, q, json!({ "id": id })).await?;
    Ok(parse(data))
}

fn parse(data: Data) -> Vec<Chapter> {
    let edges = data.video.and_then(|v| v.moments).map(|m| m.edges).unwrap_or_default();
    let mut out: Vec<Chapter> = edges
        .into_iter()
        .filter_map(|e| e.node)
        .filter_map(|n| {
            let game = n.details.and_then(|d| d.game);
            let title = Some(n.description.unwrap_or_default().trim().to_owned())
                .filter(|t| !t.is_empty())
                .or_else(|| game.as_ref().map(|g| g.display_name.clone()))
                .filter(|t| !t.is_empty())?;
            Some(Chapter {
                id: n.id,
                start: n.position_milliseconds.unwrap_or(0).max(0) as f32 / 1000.0,
                length: n.duration_milliseconds.unwrap_or(0).max(0) as f32 / 1000.0,
                title,
                detail: n.sub_description.unwrap_or_default().trim().to_owned(),
                art: game.and_then(|g| g.box_art_url).filter(|u| u.starts_with("https://")),
            })
        })
        .collect();
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

#[derive(Deserialize)]
struct Data {
    video: Option<RawVideo>,
}

#[derive(Deserialize)]
struct RawVideo {
    moments: Option<Moments>,
}

#[derive(Deserialize)]
struct Moments {
    #[serde(default)]
    edges: Vec<Edge>,
}

#[derive(Deserialize)]
struct Edge {
    node: Option<Node>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    id: String,
    description: Option<String>,
    sub_description: Option<String>,
    position_milliseconds: Option<i64>,
    duration_milliseconds: Option<i64>,
    details: Option<Details>,
}

#[derive(Deserialize)]
struct Details {
    game: Option<Game>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Game {
    display_name: String,
    #[serde(rename = "boxArtURL")]
    box_art_url: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(json: &str) -> Vec<Chapter> {
        parse(serde_json::from_str(json).unwrap())
    }

    #[test]
    fn chapters_come_in_time_order_with_art() {
        let c = parsed(
            r#"{"video":{"moments":{"edges":[
              {"node":{"id":"b","description":"Half Sword","subDescription":"","positionMilliseconds":15265000,"durationMilliseconds":426000,
               "details":{"__typename":"GameChangeMomentDetails","game":{"displayName":"Half Sword","boxArtURL":"https://cdn.example/b-40x53.jpg"}}}},
              {"node":{"id":"a","description":"Just Chatting","subDescription":"","positionMilliseconds":0,"durationMilliseconds":15265000,
               "details":{"__typename":"GameChangeMomentDetails","game":{"displayName":"Just Chatting","boxArtURL":"https://cdn.example/a-40x53.jpg"}}}}
            ]}}}"#,
        );
        assert_eq!(c.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!((c[1].start, c[1].length), (15265.0, 426.0));
        assert_eq!(c[0].art.as_deref(), Some("https://cdn.example/a-40x53.jpg"));
    }

    #[test]
    fn gaps_and_other_moments_still_parse() {
        let c = parsed(
            r#"{"video":{"moments":{"edges":[
              {"node":{"id":"1","description":null,"positionMilliseconds":5000,"durationMilliseconds":null,
               "details":{"__typename":"GameChangeMomentDetails","game":{"displayName":"Fortnite","boxArtURL":null}}}},
              {"node":{"id":"2","description":" Boss fight ","subDescription":" round 2 ","positionMilliseconds":9000,"durationMilliseconds":1000,"details":null}},
              {"node":{"id":"3","description":"","positionMilliseconds":1,"details":null}},
              {"node":null}
            ]}}}"#,
        );
        assert_eq!(c.len(), 2, "a moment with no name is left out");
        assert_eq!((c[0].title.as_str(), c[0].art.clone(), c[0].length), ("Fortnite", None, 0.0));
        assert_eq!((c[1].title.as_str(), c[1].detail.as_str()), ("Boss fight", "round 2"));
    }

    #[test]
    fn none_or_deleted_is_empty() {
        assert!(parsed(r#"{"video":{"moments":{"edges":[]}}}"#).is_empty());
        assert!(parsed(r#"{"video":null}"#).is_empty());
    }
}
