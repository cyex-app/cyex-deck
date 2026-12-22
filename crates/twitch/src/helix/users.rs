use serde::Deserialize;

use super::{Auth, Data, get};
use crate::http::json;
use crate::{Http, Result};

#[derive(Clone, Debug, Deserialize)]
pub struct User {
    pub id: String,
    pub login: String,
    pub display_name: String,
    #[serde(default)]
    pub profile_image_url: String,
}

/// Up to 100 ids per call.
pub async fn users_by_id(http: &Http, auth: Auth<'_>, ids: &[&str]) -> Result<Vec<User>> {
    users(http, auth, "id", ids).await
}

/// V1041-02 Up to 100 logins per call. Logins nobody has (renamed, banned, deleted) are
/// left out of the answer.
pub async fn users_by_login(http: &Http, auth: Auth<'_>, logins: &[&str]) -> Result<Vec<User>> {
    users(http, auth, "login", logins).await
}

async fn users(http: &Http, auth: Auth<'_>, key: &str, values: &[&str]) -> Result<Vec<User>> {
    let mut out = Vec::new();
    for batch in batches(values) {
        let query: Vec<(&str, &str)> = batch.iter().map(|v| (key, *v)).collect();
        let data: Data<User> = json(get(http, auth, "/users").query(&query)).await?;
        out.extend(data.data);
    }
    Ok(out)
}

/// V117-03 Twitch takes 100 per call: every value once (the first spelling), in calls of 100.
/// Past 100 the rest used to be dropped.
fn batches<'a>(values: &[&'a str]) -> Vec<Vec<&'a str>> {
    let mut seen = std::collections::HashSet::new();
    let unique: Vec<&str> = values
        .iter()
        .copied()
        .filter(|v| !v.is_empty() && seen.insert(v.to_ascii_lowercase()))
        .collect();
    unique.chunks(100).map(<[&str]>::to_vec).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn users_parse() {
        let d: Data<User> = serde_json::from_str(
            r#"{"data":[{"id":"1","login":"a","display_name":"A","type":"","broadcaster_type":"",
            "description":"","profile_image_url":"https://x/a-profile_image-300x300.png","offline_image_url":"",
            "view_count":0,"created_at":"2016-12-14T20:32:28Z"}]}"#,
        )
        .unwrap();
        assert_eq!(d.data[0].display_name, "A");
    }

    #[test]
    fn v117_03_users_go_in_calls_of_100_without_repeats() {
        let ids: Vec<String> = (0..250).map(|i| i.to_string()).collect();
        let mut refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        refs.extend(["7", "", "Bob", "bob"]);
        let b = batches(&refs);
        assert_eq!(b.iter().map(Vec::len).collect::<Vec<_>>(), [100, 100, 51]);
        assert_eq!(b[2].last(), Some(&"Bob"));
        assert!(batches(&[]).is_empty());
    }
}
