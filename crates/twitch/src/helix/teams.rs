//! V116-T1 Teams over Helix, read-only: the teams a channel is on (`GET /teams/channel`) and one
//! team with its members (`GET /teams?id=`). Any user or app token, no scope. Twitch has no
//! write endpoint for teams (no create, invite, accept, leave or edit), checked 2026/12/17.

use serde::Deserialize;

use super::{Auth, Data, get};
use crate::http::json;
use crate::{Http, Result};

/// One team as Helix sends it. Every field may be missing or null.
#[derive(Debug, Default, Deserialize)]
pub struct RawTeam {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub team_name: String,
    #[serde(default)]
    pub team_display_name: String,
    /// The about text, HTML or markdown.
    #[serde(default)]
    pub info: Option<String>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub banner: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    /// Only on `GET /teams`.
    #[serde(default)]
    pub users: Option<Vec<RawUser>>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RawUser {
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub user_login: String,
    #[serde(default)]
    pub user_name: String,
}

/// The teams `broadcaster_id` is on; none is an empty list (Twitch sends `data: null` then).
pub async fn channel_teams(http: &Http, auth: Auth<'_>, broadcaster_id: &str) -> Result<Vec<RawTeam>> {
    let req = get(http, auth, "/teams/channel").query(&[("broadcaster_id", broadcaster_id)]);
    let d: Maybe = json(req).await?;
    Ok(d.data.unwrap_or_default())
}

/// One team by id, with its members; `None` when there is no such team.
pub async fn team(http: &Http, auth: Auth<'_>, id: &str) -> Result<Option<RawTeam>> {
    let req = get(http, auth, "/teams").query(&[("id", id)]);
    let d: Data<RawTeam> = match json(req).await {
        Ok(d) => d,
        Err(crate::Error::Api { status: 404, .. }) => return Ok(None),
        Err(e) => return Err(e),
    };
    Ok(d.data.into_iter().next())
}

/// `data` that may be null.
#[derive(Deserialize)]
struct Maybe {
    #[serde(default)]
    data: Option<Vec<RawTeam>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v116_t1_reads_channel_teams_with_null_and_missing_fields() {
        let d: Maybe = serde_json::from_str(
            r#"{"data":[{"broadcaster_id":"1","broadcaster_login":"a","broadcaster_name":"A","background_image_url":null,
               "banner":null,"created_at":"2019-02-11T12:09:22Z","updated_at":"2020-11-18T15:56:41Z",
               "info":"<p>About</p>","thumbnail_url":"https://x/logo.png","team_name":"loadedllc",
               "team_display_name":"Loaded","id":"6358"},{"id":"7"}]}"#,
        )
        .unwrap();
        let list = d.data.unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].team_name.as_str(), list[0].id.as_str()), ("loadedllc", "6358"));
        assert!(list[0].banner.is_none() && list[0].users.is_none());
        assert!(list[1].team_name.is_empty() && list[1].info.is_none());
    }

    #[test]
    fn v116_t1_no_team_is_null_or_empty() {
        for body in [r#"{"data":null}"#, r#"{"data":[]}"#, "{}"] {
            let d: Maybe = serde_json::from_str(body).unwrap();
            assert!(d.data.unwrap_or_default().is_empty(), "{body}");
        }
    }

    #[test]
    fn v116_t1_reads_a_team_with_members() {
        let d: Data<RawTeam> = serde_json::from_str(
            r#"{"data":[{"users":[{"user_id":"1","user_name":"Ab","user_login":"ab"},{"user_id":"2"}],
               "id":"6358","team_name":"loadedllc","team_display_name":"Loaded"}]}"#,
        )
        .unwrap();
        let users = d.data.into_iter().next().unwrap().users.unwrap();
        assert_eq!(users.len(), 2);
        assert_eq!(users[0].user_login, "ab");
        assert!(users[1].user_login.is_empty());
    }
}
