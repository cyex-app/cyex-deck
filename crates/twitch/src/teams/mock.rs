//! V116-T8 The mock source's wire (tests and mocks builds only). OUR OWN shape, not Twitch's:
//! `POST <base>/_teams` with `{ op, account, ...args }`; the answer is `{ data }`, an error is
//! a 4xx/5xx with `{ message }`. Served by `tools/mock/teams.mjs` through `content.mjs`.

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::Http;
use crate::http::json;

#[derive(serde::Deserialize)]
struct Answer<T> {
    data: T,
}

pub(super) async fn call<T: DeserializeOwned>(http: &Http, base: &str, account: &str, op: &str, args: Value) -> super::Result<T> {
    let mut body = match args {
        Value::Object(m) => m,
        _ => serde_json::Map::new(),
    };
    body.insert("op".into(), op.into());
    body.insert("account".into(), account.into());
    let req = http.0.post(format!("{}/_teams", base.trim_end_matches('/'))).json(&body);
    let a: Answer<T> = json(req).await?;
    Ok(a.data)
}
