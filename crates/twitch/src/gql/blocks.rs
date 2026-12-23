//! F2, 1.45 Block list and `/block` for accounts with only a GQL sign-in. Shapes checked
//! against Twitch's schema without running the mutations (2026/10/10).

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Auth, query};
use crate::blocks::BlockedUser;
use crate::{Http, Result};

const LIST: &str = "query { currentUser { blockedUsers { id login displayName } } }";
const BLOCK: &str =
    "mutation($id: ID!) { blockUser(input: {targetUserID: $id, sourceContext: CHAT}) { targetUser { id } } }";
const UNBLOCK: &str = "mutation($id: ID!) { unblockUser(input: {targetUserID: $id}) { targetUser { id } } }";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Data {
    current_user: Option<Me>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Me {
    #[serde(default)]
    blocked_users: Vec<Option<User>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    id: String,
    #[serde(default)]
    login: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
}

impl Data {
    fn people(self) -> Vec<BlockedUser> {
        let list = self.current_user.map(|m| m.blocked_users).unwrap_or_default();
        list.into_iter()
            .flatten()
            .map(|u| BlockedUser { id: u.id, login: u.login.unwrap_or_default(), name: u.display_name.unwrap_or_default() })
            .collect()
    }
}

/// Everyone the account blocked, in Twitch's order.
pub async fn blocked(http: &Http, auth: Auth<'_>) -> Result<Vec<BlockedUser>> {
    let data: Data = query(http, auth, LIST, json!({})).await?;
    Ok(data.people())
}

pub async fn block(http: &Http, auth: Auth<'_>, target_id: &str) -> Result<()> {
    query::<Value>(http, auth, BLOCK, json!({ "id": target_id }))
        .await
        .map(drop)
}

pub async fn unblock(http: &Http, auth: Auth<'_>, target_id: &str) -> Result<()> {
    query::<Value>(http, auth, UNBLOCK, json!({ "id": target_id }))
        .await
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_parses() {
        let d: Data = serde_json::from_str(
            r#"{"currentUser":{"blockedUsers":[{"id":"1","login":"bob","displayName":"Bob"},null,{"id":"2","login":null}]}}"#,
        )
        .unwrap();
        let got: Vec<(String, String, String)> = d.people().into_iter().map(|u| (u.id, u.login, u.name)).collect();
        assert_eq!(got, [("1".into(), "bob".into(), "Bob".into()), ("2".into(), String::new(), String::new())]);
    }
}
