//! V114-24 Clips of a category, and Twitch's trending clips. Public GQL, no sign-in
//! (checked 2026/12/11): `game(slug).clips(criteria)` takes the same period and order as a
//! channel's, `topClips` takes only a count. Signed out a list stops at 100.

use serde::Deserialize;
use serde_json::json;

use super::clips::{Clip, ClipPeriod, ClipSort, Connection, FIELDS};
use super::{Auth, query};
use crate::{Error, Http, Result};

/// Up to 100 of a category's clips. Empty if there's no such category.
pub async fn category_clips(http: &Http, slug: &str, period: ClipPeriod, sort: ClipSort) -> Result<Vec<Clip>> {
    let (period, sort) = (period.gql(), sort.gql());
    let q = format!(
        "query($slug: String) {{ game(slug: $slug) {{ clips(first: 100, criteria: {{period: {period}, \
         sort: {sort}}}) {{ edges {{ node {{ ...C }} }} }} }} }} {FIELDS}"
    );
    let data: GameData = query(http, Auth::PUBLIC, &q, json!({ "slug": slug })).await?;
    match data.game {
        None => Ok(Vec::new()),
        Some(g) => clips_of(g.clips),
    }
}

/// The clips Twitch calls top right now, across categories.
pub async fn trending_clips(http: &Http) -> Result<Vec<Clip>> {
    let q = format!("query {{ topClips(first: 100) {{ edges {{ node {{ ...C }} }} }} }} {FIELDS}");
    let data: TopData = query(http, Auth::PUBLIC, &q, json!({})).await?;
    clips_of(data.top_clips)
}

/// A list without `edges` is an answer of the wrong shape (an error with Retry), not no clips.
fn clips_of(conn: Option<Connection>) -> Result<Vec<Clip>> {
    let edges = conn.and_then(|c| c.edges).ok_or_else(|| Error::shape("clips"))?;
    Ok(edges.into_iter().filter_map(|e| e.node).map(Clip::from).collect())
}

#[derive(Deserialize)]
struct GameData {
    game: Option<Game>,
}

#[derive(Deserialize)]
struct Game {
    clips: Option<Connection>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TopData {
    top_clips: Option<Connection>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const NODE: &str = r#"{"node":{"slug":"A-1","title":"t","viewCount":9,"createdAt":"2026-12-01T10:00:00Z",
        "durationSeconds":30,"thumbnailURL":"https://s/t.jpg","broadcaster":{"login":"bob","displayName":"Bob"},
        "curator":{"displayName":"Cy"},"game":{"displayName":"Chess"}}}"#;

    #[test]
    fn a_category_list_parses() {
        let d: GameData =
            serde_json::from_str(&format!(r#"{{"game":{{"clips":{{"edges":[{NODE},{{"node":null}}]}}}}}}"#)).unwrap();
        let list = clips_of(d.game.unwrap().clips).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].slug.as_str(), list[0].channel_name.as_str()), ("A-1", "Bob"));
        assert_eq!(list[0].game.as_deref(), Some("Chess"));
    }

    #[test]
    fn trending_parses_and_a_missing_list_is_an_error() {
        let d: TopData = serde_json::from_str(&format!(r#"{{"topClips":{{"edges":[{NODE}]}}}}"#)).unwrap();
        assert_eq!(clips_of(d.top_clips).unwrap().len(), 1);
        let none: TopData = serde_json::from_str(r#"{"topClips":null}"#).unwrap();
        assert!(clips_of(none.top_clips).is_err());
        let gone: GameData = serde_json::from_str(r#"{"game":null}"#).unwrap();
        assert!(gone.game.is_none());
    }

    #[test]
    fn periods_and_orders_use_twitchs_names() {
        assert_eq!((ClipPeriod::Day.gql(), ClipPeriod::All.gql()), ("LAST_DAY", "ALL_TIME"));
        assert_eq!(ClipSort::Trending.gql(), "TRENDING");
    }
}
