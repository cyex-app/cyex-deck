//! Channel-specific JilTV badge lookups. No Twitch credentials, no global user mapping.
use cyex_settings::{Partition, schema::Emotes};
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;

type Catalog = HashMap<String, (String, String)>;
#[derive(Default)]
pub struct Cache(Mutex<Option<(Instant, Catalog)>>);

fn login(s: &str) -> bool {
    (1..=25).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

fn catalog(data: &Value) -> Catalog {
    let mut out = Catalog::new();
    for row in data["badges"].as_array().into_iter().flatten().take(2048) {
        let (Some(id), Some(name), Some(file)) = (
            row["id"].as_str(),
            row["name"].as_str(),
            row["data"]["image"].as_str(),
        ) else {
            continue;
        };
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(80).collect();
        let Some((stem, ext)) = file.rsplit_once('.') else {
            continue;
        };
        if name.is_empty()
            || stem.is_empty()
            || stem.len() > 128
            || !matches!(ext, "png" | "webp" | "avif")
            || !stem
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            continue;
        }
        out.insert(
            id.to_owned(),
            (name, format!("https://cdn.jiltv.app/badges/{file}")),
        );
    }
    out
}

fn select(data: &Value, users: &[String], items: &Catalog) -> Catalog {
    users
        .iter()
        .filter_map(|u| {
            let key = data["users"][u.as_str()]["b"].as_str()?;
            Some((u.clone(), items.get(key)?.clone()))
        })
        .collect()
}

async fn json(http: &cyex_twitch::Http, url: &str, limit: usize) -> Option<Value> {
    let body = http.get_text(url, &[], limit).await.ok()?;
    serde_json::from_str(&body).ok()
}

pub async fn lookup(app: &AppHandle, channel: String, users: Vec<String>) -> Option<Catalog> {
    let on = || {
        app.state::<crate::settings::Settings>()
            .read::<Emotes>(Partition::Emotes)
            .badge_sets
            .jiltv
    };
    if !login(&channel) || users.is_empty() || users.len() > 100 || !users.iter().all(|s| login(s)) || !on() {
        return None;
    }
    let http = app.state::<crate::auth::Auth>().http.clone();
    let state = app.state::<Cache>();
    let mut cache = state.0.lock().await;
    if cache.as_ref().is_none_or(|(until, _)| Instant::now() >= *until) {
        let items = json(&http, "https://api.jiltv.app/v1/cosmetics/catalog", 4 << 20)
            .await
            .map(|d| catalog(&d))
            .unwrap_or_default();
        let wait = if items.is_empty() { 60 } else { 900 };
        *cache = Some((Instant::now() + Duration::from_secs(wait), items));
    }
    if cache.as_ref()?.1.is_empty() {
        return None;
    }
    drop(cache);
    if !on() {
        return None;
    }
    let url = format!(
        "https://api.jiltv.app/v1/cosmetics/twitch?logins={}&channel={channel}",
        users.join(",")
    );
    let data = json(&http, &url, 256 << 10).await?;
    data["users"].as_object()?;
    let cache = state.0.lock().await;
    Some(select(&data, &users, &cache.as_ref()?.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn restrict_lookups_and_assets() {
        assert!(login("abc_12"));
        for bad in ["", "abc&channel=x", "a,b", "a/b", "abc?", "é"] {
            assert!(!login(bad));
        }
        let defs = catalog(&json!({"badges":[
            {"id":"one","name":"First","data":{"image":"abc-128.webp"}},
            {"id":"two","name":"Bad","data":{"image":"../secret.webp"}}
        ]}));
        assert_eq!(defs.len(), 1);
        let data = json!({"users":{"a":{"b":"one"},"b":{"b":"two"},"c":{"b":"one"}}});
        let result = select(&data, &["a".into(), "b".into()], &defs);
        assert_eq!(result.len(), 1);
        assert_eq!(result["a"].1, "https://cdn.jiltv.app/badges/abc-128.webp");
    }
}
