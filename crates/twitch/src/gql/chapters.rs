//! V114-25 A VOD's chapters: where the category changed during the broadcast, and any named
//! moment Twitch lists with them. Public, no sign-in. Checked 2026/12/11: `moments` takes
//! `momentRequestType: VIDEO_CHAPTER_MARKERS` (GAME_CHANGE is not in the enum); a video
//! without chapters answers an empty list.
//! V117-06 The same call brings the muted (DMCA) parts: `muteInfo { mutedSegmentConnection
//! { nodes { offset duration } } }`, whole seconds, public. Checked 2026/12/19: a video with
//! none answers `mutedSegmentConnection: null`; Twitch mutes in 180 s steps, so neighbours touch.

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
    /// V117-15 A game change (the details carry a game); false for a named moment like "Boss fight".
    pub game: bool,
}

/// V117-06 A stretch of a VOD whose sound Twitch muted.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MutedPart {
    /// Seconds from the video's start.
    pub start: f32,
    /// Seconds.
    pub length: f32,
}

/// What the seek bar marks on a VOD: its chapters (V114-25) and its muted parts (V117-06).
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VodMarks {
    pub chapters: Vec<Chapter>,
    /// In time order, touching parts joined.
    pub muted: Vec<MutedPart>,
}

/// A video's chapters and muted parts. Empty when it has none or was deleted.
pub async fn marks(http: &Http, id: &str) -> Result<VodMarks> {
    let q = "query($id: ID!) { video(id: $id) { moments(momentRequestType: VIDEO_CHAPTER_MARKERS) { edges { node { \
             id description subDescription positionMilliseconds durationMilliseconds \
             details { __typename ... on GameChangeMomentDetails { game { displayName boxArtURL(width: 40, height: 53) } } } } } } \
             muteInfo { mutedSegmentConnection { nodes { offset duration } } } } }";
    let data: Data = query(http, Auth::PUBLIC, q, json!({ "id": id })).await?;
    Ok(parse(data))
}

fn parse(data: Data) -> VodMarks {
    let Some(video) = data.video else { return VodMarks::default() };
    let muted = video.mute_info.and_then(|m| m.muted_segment_connection).map(|c| c.nodes).unwrap_or_default();
    VodMarks { chapters: parse_chapters(video.moments), muted: join_muted(muted) }
}

/// V117-06 In time order, empty and broken ones dropped, touching or overlapping ones joined.
fn join_muted(nodes: Vec<Option<RawMuted>>) -> Vec<MutedPart> {
    let mut parts: Vec<(i64, i64)> = nodes
        .into_iter()
        .flatten()
        .filter_map(|n| {
            let (offset, len) = (n.offset?, n.duration?);
            let (a, b) = (offset.max(0), offset.saturating_add(len));
            (b > a).then_some((a, b))
        })
        .collect();
    parts.sort_unstable();
    let mut out: Vec<(i64, i64)> = Vec::with_capacity(parts.len());
    for (a, b) in parts {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out.into_iter().map(|(a, b)| MutedPart { start: a as f32, length: (b - a) as f32 }).collect()
}

fn parse_chapters(moments: Option<Moments>) -> Vec<Chapter> {
    let edges = moments.map(|m| m.edges).unwrap_or_default();
    let mut out: Vec<Chapter> = edges
        .into_iter()
        .filter_map(|e| e.node)
        .filter_map(|n| {
            let game = n.details.and_then(|d| d.game);
            let is_game = game.is_some();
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
                game: is_game,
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
#[serde(rename_all = "camelCase")]
struct RawVideo {
    moments: Option<Moments>,
    #[serde(default)]
    mute_info: Option<MuteInfo>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MuteInfo {
    muted_segment_connection: Option<MutedConnection>,
}

#[derive(Deserialize)]
struct MutedConnection {
    #[serde(default)]
    nodes: Vec<Option<RawMuted>>,
}

#[derive(Deserialize)]
struct RawMuted {
    offset: Option<i64>,
    duration: Option<i64>,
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
        parse(serde_json::from_str(json).unwrap()).chapters
    }

    fn muted(json: &str) -> Vec<(f32, f32)> {
        parse(serde_json::from_str(json).unwrap()).muted.into_iter().map(|m| (m.start, m.length)).collect()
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
        // V117-15 A game change without box art is still a game; a named moment is not.
        assert_eq!((c[0].game, c[1].game), (true, false));
    }

    #[test]
    fn none_or_deleted_is_empty() {
        assert!(parsed(r#"{"video":{"moments":{"edges":[]}}}"#).is_empty());
        assert!(parsed(r#"{"video":null}"#).is_empty());
    }

    // V117-06 Shaped like Twitch's answer for a real VOD (2026/12/19), out of order on purpose.
    #[test]
    fn muted_parts_come_sorted_and_joined() {
        let m = muted(
            r#"{"video":{"moments":{"edges":[]},"muteInfo":{"mutedSegmentConnection":{"nodes":[
              {"duration":180,"offset":14403},{"duration":180,"offset":1980},{"duration":180,"offset":14223},
              {"duration":180,"offset":14583},{"duration":184,"offset":18187},{"duration":100,"offset":18200}
            ]}}}}"#,
        );
        assert_eq!(m, [(1980.0, 180.0), (14223.0, 540.0), (18187.0, 184.0)]);
    }

    #[test]
    fn muted_parts_skip_broken_nodes_and_none_is_empty() {
        let m = muted(
            r#"{"video":{"muteInfo":{"mutedSegmentConnection":{"nodes":[
              {"duration":0,"offset":10},{"duration":null,"offset":20},{"duration":30,"offset":-5},null
            ]}}}}"#,
        );
        assert_eq!(m, [(0.0, 25.0)], "a part from before the start is cut there");
        assert!(muted(r#"{"video":{"moments":null,"muteInfo":{"mutedSegmentConnection":null}}}"#).is_empty());
        assert!(muted(r#"{"video":{"moments":null}}"#).is_empty());
        assert!(muted(r#"{"video":null}"#).is_empty());
    }
}
