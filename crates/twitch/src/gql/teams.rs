//! V114-27 Teams: the team a channel shows (`user.primaryTeam`) and a team's page (banner,
//! about, members). Public GQL, no sign-in (checked 2026/12/11); Helix's Get Channel Teams
//! needs a token and lists the same team first. Members come as home's cards, 100 at most
//! (signed out, a list stops there).

use serde::{Deserialize, Serialize};
use serde_json::json;
use ts_rs::TS;

use super::cards::{CARD, ChannelCard, RawCard};
use super::{Auth, query};
use crate::{Http, Result};

/// A team in a line: enough to link to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TeamRef {
    /// The URL name, `loadedllc`.
    pub name: String,
    pub display_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Team {
    pub name: String,
    pub display_name: String,
    /// Plain text; may be empty.
    pub about: String,
    pub banner: Option<String>,
    pub logo: Option<String>,
    /// The owner's display name.
    pub owner: Option<String>,
    /// Everyone on the team; `members` holds the first 100 of them.
    pub total: u32,
    /// Live ones first (most viewers on top), then the rest by name.
    pub members: Vec<ChannelCard>,
}

/// The team the channel shows, `None` for a channel without one (or no such channel).
pub async fn channel_team(http: &Http, login: &str) -> Result<Option<TeamRef>> {
    let q = "query($login: String!) { user(login: $login) { primaryTeam { name displayName } } }";
    let data: ChannelData = query(http, Auth::PUBLIC, q, json!({ "login": login })).await?;
    let Some(RawRef { name: Some(name), display_name }) = data.user.and_then(|u| u.primary_team) else {
        return Ok(None);
    };
    let display_name = display_name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| name.clone());
    Ok(Some(TeamRef { name, display_name }))
}

/// One team by its URL name, `None` if there is none.
pub async fn team(http: &Http, name: &str) -> Result<Option<Team>> {
    let q = format!(
        "query($name: String!) {{ team(name: $name) {{ name displayName description bannerURL logoURL \
         owner {{ displayName login }} members(first: 100) {{ totalCount edges {{ node {{ ...Card }} }} }} }} }} {CARD}"
    );
    let data: TeamData = query(http, Auth::PUBLIC, &q, json!({ "name": name })).await?;
    Ok(data.team.and_then(RawTeam::into_team))
}

/// Live first, most viewers on top; the rest by name, any case.
fn sort_members(list: &mut [ChannelCard]) {
    list.sort_by_cached_key(|c| {
        let viewers = c.stream.as_ref().map(|s| s.viewers);
        (viewers.is_none(), std::cmp::Reverse(viewers), c.name.to_lowercase())
    });
}

#[derive(Deserialize)]
struct ChannelData {
    user: Option<ChannelUser>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChannelUser {
    primary_team: Option<RawRef>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRef {
    name: Option<String>,
    display_name: Option<String>,
}

#[derive(Deserialize)]
struct TeamData {
    team: Option<RawTeam>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTeam {
    name: Option<String>,
    display_name: Option<String>,
    description: Option<String>,
    #[serde(rename = "bannerURL")]
    banner_url: Option<String>,
    #[serde(rename = "logoURL")]
    logo_url: Option<String>,
    owner: Option<RawOwner>,
    members: Option<RawMembers>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOwner {
    display_name: Option<String>,
    login: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMembers {
    total_count: Option<u32>,
    #[serde(default)]
    edges: Vec<RawEdge>,
}

#[derive(Deserialize)]
struct RawEdge {
    node: Option<RawCard>,
}

impl RawTeam {
    fn into_team(self) -> Option<Team> {
        let name = self.name.filter(|n| !n.is_empty())?;
        let total = self.members.as_ref().and_then(|m| m.total_count);
        let mut members: Vec<ChannelCard> = self
            .members
            .map(|m| m.edges.into_iter().filter_map(|e| e.node).filter_map(RawCard::into_card).collect())
            .unwrap_or_default();
        sort_members(&mut members);
        Some(Team {
            display_name: self.display_name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| name.clone()),
            about: self.description.unwrap_or_default().trim().to_owned(),
            banner: self.banner_url.filter(|u| !u.is_empty()),
            logo: self.logo_url.filter(|u| !u.is_empty()),
            owner: self
                .owner
                .and_then(|o| o.display_name.filter(|n| !n.trim().is_empty()).or(o.login)),
            total: total.unwrap_or(members.len() as u32).max(members.len() as u32),
            members,
            name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channels_team_parses_or_is_none() {
        let d: ChannelData = serde_json::from_str(r#"{"user":{"primaryTeam":{"name":"loadedllc","displayName":"Loaded"}}}"#).unwrap();
        assert_eq!(d.user.unwrap().primary_team.unwrap().name.as_deref(), Some("loadedllc"));
        let none: ChannelData = serde_json::from_str(r#"{"user":{"primaryTeam":null}}"#).unwrap();
        assert!(none.user.unwrap().primary_team.is_none());
    }

    #[test]
    fn a_team_lists_live_members_first() {
        let d: TeamData = serde_json::from_str(
            r#"{"team":{"name":"t","displayName":"","description":" Hi \n","bannerURL":"","logoURL":"https://l",
              "owner":{"displayName":null,"login":"boss"},
              "members":{"totalCount":250,"edges":[
                {"node":{"id":"1","login":"zed","displayName":"Zed","profileImageURL":null,"stream":null}},
                {"node":{"id":"2","login":"amy","displayName":"Amy","profileImageURL":null,"stream":null}},
                {"node":{"id":"3","login":"low","displayName":"Low","profileImageURL":null,
                  "stream":{"type":"live","title":"x","viewersCount":5,"createdAt":"c","game":null,"freeformTags":[]}}},
                {"node":{"id":"4","login":"big","displayName":"Big","profileImageURL":null,
                  "stream":{"type":"live","title":"x","viewersCount":900,"createdAt":"c","game":null,"freeformTags":[]}}},
                {"node":null},
                {"node":{"displayName":"no id"}}]}}}"#,
        )
        .unwrap();
        let t = d.team.unwrap().into_team().unwrap();
        let order: Vec<&str> = t.members.iter().map(|m| m.login.as_str()).collect();
        assert_eq!(order, ["big", "low", "amy", "zed"]);
        assert_eq!((t.display_name.as_str(), t.about.as_str()), ("t", "Hi"));
        assert_eq!((t.banner, t.logo.as_deref(), t.owner.as_deref()), (None, Some("https://l"), Some("boss")));
        assert_eq!(t.total, 250, "the team's own count, not the page's");
    }

    #[test]
    fn no_team_is_none() {
        let d: TeamData = serde_json::from_str(r#"{"team":null}"#).unwrap();
        assert!(d.team.is_none());
    }
}
