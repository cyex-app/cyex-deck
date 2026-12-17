//! V116-T1 The real source: Helix reads only. Helix says nothing about invites, ownership,
//! stats sharing or open invites, so those stay empty or unknown here.

use super::{Mine, Person, Roster, Team, View};
use crate::helix::{self, teams::RawTeam};
use crate::{Http, Result};

pub(super) async fn view(http: &Http, auth: helix::Auth<'_>, id: &str) -> Result<View> {
    let list = helix::teams::channel_teams(http, auth, id).await?;
    Ok(View { can: Vec::new(), invites: Vec::new(), teams: mine(list) })
}

pub(super) async fn roster(http: &Http, auth: helix::Auth<'_>, team: &str) -> Result<Roster> {
    let users = helix::teams::team(http, auth, team).await?.and_then(|t| t.users).unwrap_or_default();
    let members = users
        .into_iter()
        .filter(|u| !u.user_id.is_empty() || !u.user_login.is_empty())
        .map(|u| Person { id: u.user_id, login: u.user_login, display_name: u.user_name })
        .collect();
    Ok(Roster { members, pending: Vec::new() })
}

/// Helix lists the team a channel shows first (seen on 2026/12/11, V114-27), so the first is
/// the primary one. Rows without an id or a name are dropped.
fn mine(list: Vec<RawTeam>) -> Vec<Mine> {
    list.into_iter()
        .filter_map(team)
        .enumerate()
        .map(|(i, team)| Mine { team, primary: i == 0, shares_stats: None, owner: None, owned: false })
        .collect()
}

fn team(r: RawTeam) -> Option<Team> {
    if r.id.is_empty() || r.team_name.is_empty() {
        return None;
    }
    let some = |s: Option<String>| s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let display_name = if r.team_display_name.trim().is_empty() { r.team_name.clone() } else { r.team_display_name };
    Some(Team {
        id: r.id,
        name: r.team_name,
        display_name,
        about: some(r.info).map(|s| plain(&s)).unwrap_or_default(),
        logo: some(r.thumbnail_url),
        banner: some(r.banner),
        created_at: some(r.created_at),
        members: r.users.map(|u| u32::try_from(u.len()).unwrap_or(u32::MAX)),
    })
}

/// Helix's about text is HTML: tags out, the common entities back, blank runs folded.
pub(super) fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut tag = String::new();
    for c in html.chars() {
        match (in_tag, c) {
            (false, '<') => {
                in_tag = true;
                tag.clear();
            }
            (true, '>') => {
                in_tag = false;
                let t = tag.trim_start_matches('/').split_whitespace().next().unwrap_or("").to_ascii_lowercase();
                if matches!(t.as_str(), "p" | "br" | "br/" | "div" | "li" | "h1" | "h2" | "h3") {
                    out.push('\n');
                }
            }
            (true, c) => tag.push(c),
            (false, c) => out.push(c),
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    let lines: Vec<&str> = out.lines().map(str::trim).collect();
    let mut kept: Vec<&str> = Vec::new();
    for l in lines {
        if l.is_empty() && kept.last().is_none_or(|p| p.is_empty()) {
            continue;
        }
        kept.push(l);
    }
    while kept.last().is_some_and(|l| l.is_empty()) {
        kept.pop();
    }
    kept.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(id: &str, name: &str, display: &str) -> RawTeam {
        RawTeam { id: id.into(), team_name: name.into(), team_display_name: display.into(), ..RawTeam::default() }
    }

    #[test]
    fn v116_t1_first_is_primary_and_broken_rows_drop() {
        let got = mine(vec![raw("1", "a", "A"), raw("", "b", "B"), raw("3", "", "C"), raw("4", "d", " ")]);
        assert_eq!(got.len(), 2);
        assert!(got[0].primary && !got[1].primary);
        assert_eq!(got[1].team.display_name, "d", "no display name falls back to the URL name");
        assert!(got.iter().all(|m| !m.owned && m.shares_stats.is_none() && m.owner.is_none()));
    }

    #[test]
    fn v116_t1_about_html_becomes_text() {
        assert_eq!(plain("<p>Hi &amp; welcome</p><p></p><p>Line <b>two</b></p>"), "Hi & welcome\n\nLine two");
        assert_eq!(plain(""), "");
        assert_eq!(plain("plain"), "plain");
    }
}
