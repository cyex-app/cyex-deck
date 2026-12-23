//! F2, V118-32 The Twitch block list of one signed-in account: read with names (Settings →
//! Ignores), blocked and unblocked from anywhere in the app. Helix first; GQL when there is no
//! Helix sign-in or Helix refused the token (`needs::use_gql`), not on any other Helix error.

use cyex_twitch::blocks::BlockedUser;
use cyex_twitch::{Error, gql, helix};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use ts_rs::TS;

use crate::needs;

const EVENT: &str = "blocks:changed";

/// Someone was blocked or unblocked in the app, for an open list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BlockChange {
    /// The account whose list it is.
    pub account: String,
    pub user: BlockedUser,
    pub blocked: bool,
}

/// Why a list couldn't be read or changed.
#[derive(Debug)]
pub enum Refused {
    /// The account has no sign-in that may.
    NoSignIn,
    Twitch(Error),
}

impl Refused {
    /// For the UI: a missing or refused sign-in in the words that get an Add button (V111-47).
    fn text(&self, what: &str) -> String {
        match self {
            Self::NoSignIn => needs::NEEDS_HELIX.into(),
            Self::Twitch(e) if e.status().is_some_and(needs::helix_refused) => needs::NEEDS_HELIX.into(),
            Self::Twitch(e) if e.is_network() => "Couldn’t reach Twitch.".into(),
            Self::Twitch(e) => {
                eprintln!("blocks: {e}");
                what.to_owned()
            }
        }
    }
}

/// Everyone `account` blocked, the newest first.
pub async fn read(app: &AppHandle, account: &str) -> Result<Vec<BlockedUser>, Refused> {
    let http = super::usercard::http(app);
    let mut refused = None;
    if let Some((token, client_id)) = crate::auth::helix_scoped(app, account, "user:read:blocked_users") {
        match helix::blocks::blocked(&http, crate::auth::helix_auth(&token, &client_id), account).await {
            Ok(list) => return Ok(list),
            Err(e) => refused = Some(e),
        }
    }
    let gql = crate::auth::gql_token(app, account).filter(|_| needs::use_gql(refused.as_ref().map(Error::status)));
    match (gql, refused) {
        // Both failed: Helix's refusal says what to fix.
        (Some((token, client_id)), refused) => gql::blocks::blocked(&http, crate::auth::gql_auth(&token, &client_id))
            .await
            .map_err(|e| Refused::Twitch(refused.unwrap_or(e))),
        (None, Some(e)) => Err(Refused::Twitch(e)),
        (None, None) => Err(Refused::NoSignIn),
    }
}

/// The list for Settings; the chat rules take what it says too.
pub async fn list(app: &AppHandle, account: &str) -> Result<Vec<BlockedUser>, String> {
    let list = read(app, account).await.map_err(|e| e.text("Twitch didn’t send the list. Try again in a bit."))?;
    super::rules::note_list(app, account, &list);
    Ok(list)
}

/// Blocks or unblocks `user` on Twitch for `account`, then tells the chat rules and every window.
pub async fn set(app: &AppHandle, account: &str, user: &BlockedUser, on: bool) -> Result<(), String> {
    let http = super::usercard::http(app);
    let mut refused = None;
    let mut done = false;
    if let Some((token, client_id)) = crate::auth::helix_scoped(app, account, "user:manage:blocked_users") {
        let auth = crate::auth::helix_auth(&token, &client_id);
        let res = if on {
            helix::blocks::block(&http, auth, &user.id).await
        } else {
            helix::blocks::unblock(&http, auth, &user.id).await
        };
        match res {
            Ok(()) => done = true,
            Err(e) => refused = Some(e),
        }
    }
    if !done {
        let gql = crate::auth::gql_token(app, account).filter(|_| needs::use_gql(refused.as_ref().map(Error::status)));
        match (gql, refused) {
            (Some((token, client_id)), _) => {
                let auth = crate::auth::gql_auth(&token, &client_id);
                if on {
                    gql::blocks::block(&http, auth, &user.id).await
                } else {
                    gql::blocks::unblock(&http, auth, &user.id).await
                }
                .map_err(|e| e.to_string())?;
            }
            (None, Some(e)) => return Err(e.to_string()),
            (None, None) => return Err("This account can’t block people. Sign in again in Settings → Accounts.".into()),
        }
    }
    super::rules::note_block(app, account, &user.id, on);
    let _ = app.emit(EVENT, BlockChange { account: account.to_owned(), user: user.clone(), blocked: on });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A missing or ran-out sign-in gets the Add button; anything else says what to do.
    #[test]
    fn v118_32_errors_read_right() {
        let api = |status| Refused::Twitch(Error::Api { status, message: "x".into() });
        assert_eq!(Refused::NoSignIn.text("y"), needs::NEEDS_HELIX);
        assert_eq!(api(401).text("y"), needs::NEEDS_HELIX);
        assert_eq!(api(403).text("y"), needs::NEEDS_HELIX, "a sign-in without the scope");
        assert_eq!(api(500).text("Try again."), "Try again.");
    }
}
