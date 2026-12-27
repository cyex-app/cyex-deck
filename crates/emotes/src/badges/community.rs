//! Public JilChat and Moltorino lists. No user ids leave the client.
use super::{BadgeSet, Loaded, def, picture, title};
use cyex_twitch::{Call, Error, Http, Reply, Result, Verb};
use serde_json::Value;
use std::collections::HashMap;

pub async fn jil(http: &Http) -> Result<Loaded> {
    let json = http
        .get_text("https://api.jil.chat/v1/badges", &[("Accept".into(), "application/json".into())], 4 << 20)
        .await?;
    parse(BadgeSet::JilChat, &serde_json::from_str(&json).map_err(Error::Decode)?)
}

/// V119-28 `Ok(None)`: nothing changed since the answer `tag` came with.
pub async fn moltorino(http: &Http, tag: &mut Option<String>) -> Result<Option<Loaded>> {
    let call = Call { if_none_match: tag.as_deref(), max: 4 << 20, ..Call::default() };
    let reply = http.call(Verb::Get, "https://api.moltorino.com/v2/badges", call).await?;
    read(reply, tag)
}

/// The tag is only kept from an answer that parsed.
fn read(reply: Reply, tag: &mut Option<String>) -> Result<Option<Loaded>> {
    match reply.status {
        304 if tag.is_some() => Ok(None),
        200..=299 => {
            let loaded = parse(BadgeSet::Moltorino, &serde_json::from_slice(&reply.body).map_err(Error::Decode)?)?;
            *tag = reply.etag.filter(|t| t.len() <= 200 && t.is_ascii());
            Ok(Some(loaded))
        }
        status => Err(Error::Api { status, message: "moltorino badges".into() }),
    }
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
    fn v119_28_an_unchanged_list_is_kept() {
        let reply = |status, etag: Option<&str>, body: &str| Reply { status, etag: etag.map(str::to_owned), body: body.into(), retry_after: None };
        let list = r#"{"schemaVersion":2,"badges":[],"users":{}}"#;
        let mut tag = None;
        assert!(read(reply(304, None, ""), &mut tag).is_err(), "nothing asked for that");
        assert!(read(reply(200, Some("\"g1\""), list), &mut tag).unwrap().is_some());
        assert_eq!(tag.as_deref(), Some("\"g1\""));
        assert!(read(reply(304, None, ""), &mut tag).unwrap().is_none());
        assert!(read(reply(200, Some("\"g2\""), "{}"), &mut tag).is_err() && read(reply(503, None, ""), &mut tag).is_err());
        assert_eq!(tag.as_deref(), Some("\"g1\""), "a broken answer is asked for again");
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
