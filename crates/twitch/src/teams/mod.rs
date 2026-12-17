//! V116-T1..T8 Teams in the creator dashboard: one seam, two sources.
//!
//! - `Source::Twitch`: the real one. Reads over Helix only (`helix::teams`); Twitch has no
//!   public write for teams, so every write answers `TeamsError::NotYet` and `can()` is empty.
//!   When the real write requests are captured (plan: `.claude/runs/2026-12-17-teams/plan.md`
//!   section 4), only this source grows: add the action to `TWITCH_CAN` and its request here.
//! - `Source::Mock` (tests and mocks builds only, never in a release): every read and write,
//!   against `tools/mock/teams.mjs` behind `CYEX_GQL_DASHBOARD_MOCK`. Its wire shapes
//!   (`POST <mock>/_teams {op, account, ...}`) are OUR OWN invention, not Twitch's GQL and not a
//!   captured request: never copy them into the real source.
//!
//! The UI renders from `View::can`: an action that is not in it is not shown at all.

#[cfg(any(test, feature = "mocks"))]
mod mock;
mod real;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{Http, helix};

/// Something a user can do with teams. `View::can` lists the ones the source supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashTeamAction")]
pub enum Action {
    /// Join a team you were invited to.
    Accept,
    Decline,
    Leave,
    /// Make a team the one your channel shows.
    Primary,
    /// Share your stats and revenue with the team's owner.
    Stats,
    /// Owner: take a member off the team.
    Remove,
    /// Owner: invite a channel.
    Invite,
    /// Owner: take back an invite that is still open.
    Cancel,
    /// Owner: the team's display name and about text.
    Edit,
    /// Start a team.
    Create,
}

impl Action {
    pub const ALL: [Action; 10] = [
        Action::Accept,
        Action::Decline,
        Action::Leave,
        Action::Primary,
        Action::Stats,
        Action::Remove,
        Action::Invite,
        Action::Cancel,
        Action::Edit,
        Action::Create,
    ];
}

/// What the real source can do today: nothing but read.
pub const TWITCH_CAN: &[Action] = &[];

/// A channel, as the Names rule wants it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashTeamPerson")]
pub struct Person {
    pub id: String,
    pub login: String,
    pub display_name: String,
}

/// A team in a row.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashTeam")]
pub struct Team {
    pub id: String,
    /// The URL name (`loadedllc`): the in-app team page opens by it.
    pub name: String,
    pub display_name: String,
    /// Plain text; may be empty.
    pub about: String,
    pub logo: Option<String>,
    pub banner: Option<String>,
    /// RFC 3339.
    pub created_at: Option<String>,
    /// Members in all, when the source says.
    pub members: Option<u32>,
}

/// A team you are on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashMyTeam")]
pub struct Mine {
    pub team: Team,
    /// The team your channel shows.
    pub primary: bool,
    /// Your stats go to the owner; `None` when the source can't say.
    pub shares_stats: Option<bool>,
    pub owner: Option<Person>,
    /// You own it: the owner tools apply.
    pub owned: bool,
}

/// An invite to join a team.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashTeamInvite")]
pub struct Invite {
    pub id: String,
    pub team: Team,
    pub from: Option<Person>,
    pub sent_at: Option<String>,
    pub expires_at: Option<String>,
}

/// Everything the Teams section shows first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashTeams")]
pub struct View {
    /// What this source can do; the UI shows no other action.
    pub can: Vec<Action>,
    pub invites: Vec<Invite>,
    /// Primary first.
    pub teams: Vec<Mine>,
}

/// An invite an owner sent that is still open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashTeamPending")]
pub struct Pending {
    pub id: String,
    pub who: Person,
    pub sent_at: Option<String>,
}

/// A team's people.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashTeamRoster")]
pub struct Roster {
    pub members: Vec<Person>,
    /// Owner only; empty otherwise.
    pub pending: Vec<Pending>,
}

/// An owner's change to a team.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashTeamEdit")]
pub struct Edit {
    pub display_name: String,
    pub about: String,
}

/// A new team.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashTeamNew")]
pub struct NewTeam {
    /// The URL name: lower-case letters, digits and `_`.
    pub name: String,
    pub display_name: String,
    pub about: String,
}

/// Our own limits (Twitch's are not published; see DECISIONS V116-T6).
pub const DISPLAY_MAX: usize = 40;
pub const ABOUT_MAX: usize = 2_000;
pub const NAME_MIN: usize = 3;
pub const NAME_MAX: usize = 25;

impl Edit {
    /// The first thing wrong, in words; `None` when it can be saved.
    pub fn problem(&self) -> Option<String> {
        let n = self.display_name.trim().chars().count();
        if n == 0 {
            return Some("Give it a name.".into());
        }
        if n > DISPLAY_MAX {
            return Some(format!("The name can have up to {DISPLAY_MAX} characters."));
        }
        if self.about.chars().count() > ABOUT_MAX {
            return Some(format!("About can have up to {} characters.", dots(ABOUT_MAX)));
        }
        None
    }
}

impl NewTeam {
    pub fn problem(&self) -> Option<String> {
        let name = self.name.trim();
        let n = name.chars().count();
        if !(NAME_MIN..=NAME_MAX).contains(&n) {
            return Some(format!("The link name is {NAME_MIN} to {NAME_MAX} characters."));
        }
        if !name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
            return Some("The link name takes a to z, 0 to 9 and _.".into());
        }
        Edit { display_name: self.display_name.clone(), about: self.about.clone() }.problem()
    }
}

/// `2000` as `2.000`, the house format.
fn dots(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Why a teams call failed.
#[derive(Debug, thiserror::Error)]
pub enum TeamsError {
    /// The source can't do this yet (the real one, for every write).
    #[error("That isn’t available yet.")]
    NotYet(Action),
    /// The wrong fields; nothing was sent.
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Twitch(#[from] crate::Error),
}

pub type Result<T> = std::result::Result<T, TeamsError>;

/// Where teams come from, for the channel `id`.
pub enum Source<'a> {
    Twitch { http: &'a Http, auth: helix::Auth<'a>, id: &'a str },
    /// `base`: the mock server (`http://127.0.0.1:<port>`).
    #[cfg(any(test, feature = "mocks"))]
    Mock { http: &'a Http, base: &'a str, id: &'a str },
}

impl Source<'_> {
    /// What this source can do besides reading.
    pub fn can(&self) -> &'static [Action] {
        match self {
            Self::Twitch { .. } => TWITCH_CAN,
            #[cfg(any(test, feature = "mocks"))]
            Self::Mock { .. } => &Action::ALL,
        }
    }

    fn allow(&self, a: Action) -> Result<()> {
        if self.can().contains(&a) { Ok(()) } else { Err(TeamsError::NotYet(a)) }
    }

    pub async fn view(&self) -> Result<View> {
        let mut v = match self {
            Self::Twitch { http, auth, id } => real::view(http, *auth, id).await?,
            #[cfg(any(test, feature = "mocks"))]
            Self::Mock { http, base, id } => mock::call(http, base, id, "view", serde_json::json!({})).await?,
        };
        v.can = self.can().to_vec();
        v.teams.sort_by_key(|t| !t.primary);
        Ok(v)
    }

    /// The members of `team` (and its open invites when you own it).
    pub async fn roster(&self, team: &str) -> Result<Roster> {
        match self {
            Self::Twitch { http, auth, .. } => Ok(real::roster(http, *auth, team).await?),
            #[cfg(any(test, feature = "mocks"))]
            Self::Mock { http, base, id } => mock::call(http, base, id, "roster", serde_json::json!({ "team": team })).await,
        }
    }

    /// One write. Checked against `can()` and the fields first; nothing goes out otherwise.
    pub async fn act(&self, w: &Write) -> Result<()> {
        self.allow(w.action())?;
        if let Some(p) = w.problem() {
            return Err(TeamsError::Invalid(p));
        }
        match self {
            // `allow` already turned every write away; kept so a new real write lands here.
            Self::Twitch { .. } => Err(TeamsError::NotYet(w.action())),
            #[cfg(any(test, feature = "mocks"))]
            Self::Mock { http, base, id } => {
                let _: serde_json::Value = mock::call(http, base, id, w.op(), w.args()).await?;
                Ok(())
            }
        }
    }
}

/// A write, with what it needs.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename = "DashTeamWrite")]
pub enum Write {
    Accept { invite: String },
    Decline { invite: String },
    Leave { team: String },
    Primary { team: String },
    Stats { team: String, on: bool },
    Remove { team: String, user: String },
    /// `login`: the channel to invite.
    Invite { team: String, login: String },
    Cancel { team: String, invite: String },
    Edit { team: String, edit: Edit },
    Create { team: NewTeam },
}

impl Write {
    pub fn action(&self) -> Action {
        match self {
            Self::Accept { .. } => Action::Accept,
            Self::Decline { .. } => Action::Decline,
            Self::Leave { .. } => Action::Leave,
            Self::Primary { .. } => Action::Primary,
            Self::Stats { .. } => Action::Stats,
            Self::Remove { .. } => Action::Remove,
            Self::Invite { .. } => Action::Invite,
            Self::Cancel { .. } => Action::Cancel,
            Self::Edit { .. } => Action::Edit,
            Self::Create { .. } => Action::Create,
        }
    }

    pub fn problem(&self) -> Option<String> {
        match self {
            Self::Edit { edit, .. } => edit.problem(),
            Self::Create { team } => team.problem(),
            Self::Invite { login, .. } if login.trim().is_empty() => Some("Pick a channel.".into()),
            _ => None,
        }
    }

    #[cfg(any(test, feature = "mocks"))]
    fn op(&self) -> &'static str {
        match self {
            Self::Accept { .. } => "accept",
            Self::Decline { .. } => "decline",
            Self::Leave { .. } => "leave",
            Self::Primary { .. } => "primary",
            Self::Stats { .. } => "stats",
            Self::Remove { .. } => "remove",
            Self::Invite { .. } => "invite",
            Self::Cancel { .. } => "cancel",
            Self::Edit { .. } => "edit",
            Self::Create { .. } => "create",
        }
    }

    /// The mock's arguments (our own shape).
    #[cfg(any(test, feature = "mocks"))]
    fn args(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            Self::Accept { invite } | Self::Decline { invite } => json!({ "invite": invite }),
            Self::Leave { team } | Self::Primary { team } => json!({ "team": team }),
            Self::Stats { team, on } => json!({ "team": team, "on": on }),
            Self::Remove { team, user } => json!({ "team": team, "user": user }),
            Self::Invite { team, login } => json!({ "team": team, "login": login.trim() }),
            Self::Cancel { team, invite } => json!({ "team": team, "invite": invite }),
            Self::Edit { team, edit } => json!({ "team": team, "displayName": edit.display_name.trim(), "about": edit.about.trim() }),
            Self::Create { team } => {
                json!({ "name": team.name.trim(), "displayName": team.display_name.trim(), "about": team.about.trim() })
            }
        }
    }
}

#[cfg(test)]
mod tests;
