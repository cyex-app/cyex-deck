//! V114-15 Check AutoMod Status (`moderation:read`): would AutoMod hold this message, with
//! the channel's current AutoMod settings. The broadcaster's own token only.

use serde::Deserialize;
use serde_json::json;

use super::{Auth, Data, post};
use crate::Http;
use crate::Result;
use crate::http::json;

#[derive(Deserialize)]
struct Verdict {
    is_permitted: bool,
}

/// `true`: AutoMod lets the text through; `false`: it would hold it. `None` when Twitch
/// answered with no verdict.
pub async fn check(http: &Http, auth: Auth<'_>, broadcaster_id: &str, text: &str) -> Result<Option<bool>> {
    let req = post(http, auth, "/moderation/enforcements/status")
        .query(&[("broadcaster_id", broadcaster_id)])
        .json(&json!({ "data": [{ "msg_id": "1", "msg_text": text }] }));
    let d: Data<Verdict> = json(req).await?;
    Ok(d.data.first().map(|v| v.is_permitted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_verdict() {
        let held: Data<Verdict> = serde_json::from_str(r#"{"data":[{"msg_id":"1","is_permitted":false}]}"#).unwrap();
        assert_eq!(held.data.first().map(|v| v.is_permitted), Some(false));
        let ok: Data<Verdict> = serde_json::from_str(r#"{"data":[{"msg_id":"1","is_permitted":true}]}"#).unwrap();
        assert_eq!(ok.data.first().map(|v| v.is_permitted), Some(true));
    }
}
