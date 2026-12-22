//! Public JilChat and Moltorino lists. No user ids leave the client.
use super::{BadgeSet, Loaded, def, picture, title};
use cyex_twitch::{Http, Result};
use serde_json::Value;
use std::collections::HashMap;

pub async fn fetch(http: &Http, set: BadgeSet) -> Result<Loaded> {
    let url = match set {
        BadgeSet::JilChat => "https://api.jil.chat/v1/badges",
        BadgeSet::Moltorino => "https://api.moltorino.com/v2/badges",
        _ => unreachable!(),
    };
    let json = http
        .get_text(url, &[("Accept".into(), "application/json".into())], 4 << 20)
        .await?;
    parse(
        set,
        &serde_json::from_str(&json).map_err(cyex_twitch::Error::Decode)?,
    )
}

fn parse(set: BadgeSet, root: &Value) -> Result<Loaded> {
    let invalid = || cyex_twitch::Error::Refused("invalid badge list".into());
    let jil = set == BadgeSet::JilChat;
    let defs = if jil {
        root
    } else {
        if root["schemaVersion"] != 2 {
            return Err(invalid());
        }
        &root["badges"]
    };
    let mut out = Loaded::default();
    let mut keys = HashMap::new();
    for d in defs.as_array().ok_or_else(invalid)?.iter().take(512) {
        let key = d[if jil { "slug" } else { "id" }].as_str().unwrap_or_default();
        let name = title(
            d[if jil { "name" } else { "tooltip" }]
                .as_str()
                .unwrap_or_default(),
        );
        if key.is_empty()
            || key.len() > 80
            || !key
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            || name.is_empty()
            || keys.contains_key(key)
        {
            continue;
        }
        let (base, sizes) = if jil {
            (
                "https://api.jil.chat/uploads/",
                [d["image_url"].as_str().unwrap_or_default(); 3],
            )
        } else {
            (
                "https://api.moltorino.com/badges/assets/",
                ["1x", "2x", "4x"].map(|s| {
                    d["images"][s]
                        .as_str()
                        .filter(|u| !u.is_empty())
                        .or_else(|| d["images"]["1x"].as_str())
                        .unwrap_or_default()
                }),
            )
        };
        if !sizes
            .iter()
            .all(|url| picture(url) && url.starts_with(base) && !url.contains(".."))
        {
            continue;
        }
        let badge = def(set, key, &name, sizes);
        if jil {
            for u in d["users"].as_array().into_iter().flatten() {
                if let Some(id) = u["twitch_id"].as_str() {
                    out.give(id, &badge.id);
                }
            }
        }
        keys.insert(key, badge.id.clone());
        out.defs.push(badge);
    }
    if !jil {
        for (user, value) in root["users"].as_object().ok_or_else(invalid)? {
            if value["hidden"]
                .as_array()
                .is_some_and(|h| h.iter().any(|v| v == "m"))
            {
                continue;
            }
            let Some(list) = value["badges"].as_array() else {
                continue;
            };
            // An explicit empty choice means the wearer opted out.
            if value
                .get("activeBadge")
                .is_some_and(|v| v.as_str().is_none_or(|s| s.trim().is_empty()))
            {
                continue;
            }
            let mut worn = list.iter().filter_map(Value::as_str).filter_map(|k| keys.get(k));
            let chosen = value["activeBadge"].as_str().and_then(|k| keys.get(k));
            if let Some(id) = chosen
                .filter(|id| worn.clone().any(|v| v == *id))
                .or_else(|| worn.next())
            {
                out.give(user, id);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn jil_uses_twitch_ids_and_only_its_own_assets() {
        let data = json!([
            {"slug":"first","name":"First","image_url":"https://api.jil.chat/uploads/badges/a.png","users":[{"twitch_id":"23"},{"twitch_id":"bad"}]},
            {"slug":"second","name":"Second","image_url":"https://elsewhere.invalid/a.png","users":[{"twitch_id":"23"}]}
        ]);
        let badges = parse(BadgeSet::JilChat, &data).unwrap();
        assert_eq!(badges.users.len(), 1);
        assert_eq!(badges.users["23"], ["jilchat:first"]);
        assert_eq!(badges.defs.len(), 1);
    }

    #[test]
    fn moltorino_respects_active_owned_and_hidden() {
        let image = "https://api.moltorino.com/badges/assets/one/1x.webp";
        let badge =
            |id: &str| json!({"id":id,"tooltip":"Supporter","images":{"1x":image,"2x":image,"4x":image}});
        let data = json!({"schemaVersion":2,"badges":[badge("one"),badge("two")],"users":{
            "1":{"badges":["one","two"],"activeBadge":"two"},
            "2":{"badges":["one"],"activeBadge":"two"},
            "3":{"badges":["two"],"hidden":["m"]},
            "4":{"badges":["two"],"activeBadge":""}
        }});
        let badges = parse(BadgeSet::Moltorino, &data).unwrap();
        assert_eq!(badges.users["1"], ["moltorino:two"]);
        assert_eq!(badges.users["2"], ["moltorino:one"]);
        assert!(!badges.users.contains_key("3"));
        assert!(!badges.users.contains_key("4"));
        assert!(parse(BadgeSet::Moltorino, &json!({})).is_err());
    }
}
