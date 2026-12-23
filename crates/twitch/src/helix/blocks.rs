//! F2, 1.45 The account's Twitch block list, and `/block` and `/unblock`
//! (`user:read:blocked_users`, `user:manage:blocked_users`).

use reqwest::Method;
use serde::Deserialize;

use super::{Auth, get, pages, request};
use crate::blocks::BlockedUser;
use crate::http::empty;
use crate::{Http, Result};

/// Twitch lets you block about 1.000 people; 20 pages is plenty.
const MAX_PAGES: usize = 20;

#[derive(Deserialize)]
struct Blocked {
    user_id: String,
    #[serde(default)]
    user_login: String,
    #[serde(default)]
    display_name: String,
}

/// Everyone the account blocked, the newest first (Twitch's order).
pub async fn blocked(http: &Http, auth: Auth<'_>, user_id: &str) -> Result<Vec<BlockedUser>> {
    let make = || get(http, auth, "/users/blocks").query(&[("broadcaster_id", user_id), ("first", "100")]);
    let (list, _) = pages::<Blocked>(MAX_PAGES, make).await?;
    Ok(list.into_iter().map(|b| BlockedUser { id: b.user_id, login: b.user_login, name: b.display_name }).collect())
}

pub async fn block(http: &Http, auth: Auth<'_>, target_id: &str) -> Result<()> {
    empty(request(http, auth, Method::PUT, "/users/blocks").query(&[("target_user_id", target_id), ("source_context", "chat")]))
        .await
}

pub async fn unblock(http: &Http, auth: Auth<'_>, target_id: &str) -> Result<()> {
    empty(request(http, auth, Method::DELETE, "/users/blocks").query(&[("target_user_id", target_id)])).await
}

#[cfg(test)]
mod tests {
    use super::super::Page;
    use super::*;

    #[test]
    fn page_parses() {
        let p: Page<Blocked> = serde_json::from_str(
            r#"{"data":[{"user_id":"135093069","user_login":"bluelava","display_name":"BlueLava"}],"pagination":{"cursor":"x"}}"#,
        )
        .unwrap();
        let b = &p.data[0];
        assert_eq!((b.user_id.as_str(), b.user_login.as_str(), b.display_name.as_str()), ("135093069", "bluelava", "BlueLava"));
        assert_eq!(p.pagination.cursor.as_deref(), Some("x"));
    }
}
