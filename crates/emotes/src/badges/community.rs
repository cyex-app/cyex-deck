//! Public JilChat and Moltorino lists. No user ids leave the client.
use super::{Asked, BadgeSet, Loaded, def, picture, tagged, title};
use cyex_twitch::{Http, Result};
use serde_json::Value;
use std::collections::HashMap;

pub async fn jil(http: &Http, asked: &mut Asked) -> Result<Option<Loaded>> {
    let url = "https://api.jil.chat/v1/badges";
    tagged::get(http, url, asked, |v: Value| parse(BadgeSet::JilChat, &v)).await
}

pub async fn moltorino(http: &Http, asked: &mut Asked) -> Result<Option<Loaded>> {
    let url = "https://api.moltorino.com/v2/badges";
    tagged::get(http, url, asked, |v: Value| parse(BadgeSet::Moltorino, &v)).await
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
                // V119-28 The largest there is: some have no 4x (144 px), only a 3x (72 px).
                [&["1x"][..], &["2x", "1x"], &["4x", "3x", "2x", "1x"]].map(|order| {
                    let sizes = order.iter().filter_map(|s| d["images"][*s].as_str());
                    sizes.into_iter().find(|u| !u.is_empty()).unwrap_or_default()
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
    fn v119_28_moltorino_takes_the_largest_picture_there_is() {
        let at = |s: &str| format!("https://api.moltorino.com/badges/assets/founder/{s}.webp?asset=1");
        let of = |images: Value| {
            let data = json!({"schemaVersion":2,"badges":[{"id":"founder","tooltip":"Founder","images":images}],"users":{}});
            let d = parse(BadgeSet::Moltorino, &data).unwrap().defs.remove(0);
            [d.image1x, d.image2x, d.image4x]
        };
        let (x1, x2, x3, x4) = (at("1x"), at("2x"), at("3x"), at("4x"));
        assert_eq!(of(json!({"1x":x1,"2x":x2,"3x":x3,"4x":""})), [x1.clone(), x2.clone(), x3.clone()], "as the founder's");
        assert_eq!(of(json!({"1x":x1,"2x":x2,"3x":x3,"4x":x4})), [x1.clone(), x2.clone(), x4]);
        assert_eq!(of(json!({"1x":x1,"2x":x2})), [x1.clone(), x2.clone(), x2]);
        assert_eq!(of(json!({"1x":x1})), [x1.clone(), x1.clone(), x1]);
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
