//! V116-T1..T8 Teams in the creator dashboard. The source is picked here: the mock one when the
//! dashboard mock is on (mocks builds only), else Twitch (Helix reads, no writes yet). The seam
//! and what each source can do live in `cyex_twitch::teams`.

use cyex_twitch::teams::{Roster, Source, TeamsError, View, Write};
use tauri::AppHandle;

use super::{Own, fail, own};

/// A refusal in words.
fn said(e: TeamsError) -> String {
    match e {
        TeamsError::NotYet(_) => "That isn’t available yet.".into(),
        TeamsError::Invalid(why) => why,
        TeamsError::Twitch(e) => fail(&e),
    }
}

/// The source for the account. Any Helix token reads teams (no scope).
fn source(o: &Own) -> Source<'_> {
    #[cfg(feature = "mocks")]
    if let Some(base) = o.http.mock_base() {
        return Source::Mock { http: &o.http, base, id: &o.id };
    }
    Source::Twitch { http: &o.http, auth: o.auth(), id: &o.id }
}

pub async fn view(app: &AppHandle, account: Option<&str>) -> Result<View, String> {
    let o = own(app, account, None)?;
    source(&o).view().await.map_err(said)
}

pub async fn roster(app: &AppHandle, account: Option<&str>, team: &str) -> Result<Roster, String> {
    let o = own(app, account, None)?;
    source(&o).roster(team).await.map_err(said)
}

pub async fn act(app: &AppHandle, account: Option<&str>, w: &Write) -> Result<(), String> {
    let o = own(app, account, None)?;
    source(&o).act(w).await.map_err(said)
}

#[cfg(test)]
mod tests {
    use cyex_twitch::teams::Action;

    use super::*;

    #[test]
    fn v116_t8_refusals_read_as_lines() {
        assert_eq!(said(TeamsError::NotYet(Action::Leave)), "That isn’t available yet.");
        assert_eq!(said(TeamsError::Invalid("Pick a channel.".into())), "Pick a channel.");
        let e = cyex_twitch::Error::Api { status: 400, message: "That invite has expired.".into() };
        assert_eq!(said(TeamsError::Twitch(e)), "That invite has expired.");
    }
}
