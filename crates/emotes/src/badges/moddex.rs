//! V118-05 moddex.tv badges: the public roster, every wearable badge with who wears it (one badge
//! each). No user ids leave the client. Format: <https://api.moddex.tv/docs>.

use std::collections::HashMap;

use serde::Deserialize;

use super::{BadgeSet, Loaded, def, picture, title};

pub const URL: &str = "https://api.moddex.tv/v1/chat-badges";
/// The only place its pictures come from.
const PICTURES: &str = "https://moddex.tv/badges/";
/// Most badges read (54 on 2026/12/22).
const MAX: usize = 1_000;

#[derive(Deserialize)]
pub struct Group {
    slug: String,
    name: String,
    /// On a moving badge: the slug of the same one standing still.
    #[serde(default, rename = "static")]
    still: Option<String>,
    images: Images,
    #[serde(default)]
    users: Vec<String>,
}

#[derive(Deserialize)]
struct Images {
    #[serde(rename = "1")]
    x1: String,
    #[serde(rename = "2")]
    x2: String,
    #[serde(rename = "4")]
    x4: String,
}

impl Images {
    fn sizes(&self) -> Option<[&str; 3]> {
        let all = [self.x1.as_str(), self.x2.as_str(), self.x4.as_str()];
        all.iter().all(|u| picture(u) && u.starts_with(PICTURES) && !u.contains("..")).then_some(all)
    }
}

fn key(slug: &str) -> bool {
    !slug.is_empty() && slug.len() <= 80 && slug.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

/// V118-22 The roster, entry by entry: one that doesn't read is left out, not the whole list.
pub fn read(raw: Vec<serde_json::Value>) -> Loaded {
    raw.into_iter().filter_map(|g| serde_json::from_value::<Group>(g).ok()).collect::<Vec<_>>().into()
}

impl From<Vec<Group>> for Loaded {
    fn from(raw: Vec<Group>) -> Self {
        let mut out = Loaded::default();
        let stills: HashMap<&str, &str> =
            raw.iter().take(MAX).filter_map(|g| Some((g.slug.as_str(), g.images.sizes()?[1]))).collect();
        for g in raw.iter().take(MAX) {
            let (Some(sizes), name) = (g.images.sizes(), title(&g.name)) else { continue };
            if !key(&g.slug) || name.is_empty() || out.defs.iter().any(|d| d.id.split_once(':').is_some_and(|x| x.1 == g.slug)) {
                continue;
            }
            let mut badge = def(BadgeSet::Moddex, &g.slug, &name, sizes);
            badge.still = g.still.as_deref().and_then(|s| stills.get(s)).map(|&u| u.to_owned());
            for user in &g.users {
                // One badge a person; the roster lists each once.
                if !out.users.contains_key(user) {
                    out.give(user, &badge.id);
                }
            }
            out.defs.push(badge);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::*;

    #[test]
    fn the_roster_reads() {
        let l: Loaded = fixture::<Vec<Group>>("moddex.json").into();
        assert_eq!(l.defs.len(), 5);
        assert_eq!(l.users["1001"], ["moddex:admin"]);
        assert_eq!(l.users["1002"], ["moddex:supporter"]);
        let d = |id: &str| l.defs.iter().find(|d| d.id == id).unwrap();
        assert_eq!(d("moddex:supporter").title, "moddex supporter");
        assert_eq!(d("moddex:supporter").image4x, "https://moddex.tv/badges/supporter/4x.webp");
        assert_eq!(d("moddex:supporter").still, None);
        // A moving badge stands still as its twin.
        assert_eq!(l.users["1003"], ["moddex:supporter-animated"]);
        assert_eq!(d("moddex:supporter-animated").still.as_deref(), Some("https://moddex.tv/badges/supporter/2x.webp"));
    }

    #[test]
    fn v118_22_a_broken_entry_leaves_the_others() {
        let image = |n: u8| format!("https://moddex.tv/badges/a/{n}x.webp");
        let good = serde_json::json!({ "slug": "a", "name": "A", "users": ["1"], "images": { "1": image(1), "2": image(2), "4": image(4) } });
        let l = read(vec![serde_json::json!({ "slug": 7 }), good, serde_json::json!(null)]);
        assert_eq!(l.users["1"], ["moddex:a"]);
        assert_eq!(l.defs.len(), 1);
    }

    #[test]
    fn odd_entries_are_left_out() {
        let group = |slug: &str, name: &str, base: &str, users: &[&str]| {
            serde_json::json!({ "slug": slug, "name": name, "animated": false, "static": "gone", "users": users,
                "images": { "1": format!("{base}/1x.webp"), "2": format!("{base}/2x.webp"), "4": format!("{base}/4x.webp") } })
        };
        let good = "https://moddex.tv/badges/a";
        let raw = serde_json::json!([
            group("a", "A", good, &["1", "1", "x", ""]),
            group("a", "Twice", good, &["2"]),
            group("b", "B", "https://elsewhere.invalid/b", &["3"]),
            group("c", "C", "https://moddex.tv/badges/../x", &["4"]),
            group("d:e", "D", good, &["5"]),
            group("f", " ", good, &["6"]),
            group("g", "G", good, &["1", "7"]),
        ]);
        let l: Loaded = serde_json::from_value::<Vec<Group>>(raw).unwrap().into();
        assert_eq!(l.defs.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["moddex:a", "moddex:g"]);
        assert_eq!(l.defs[0].still, None, "its twin isn't there");
        assert_eq!(l.users.len(), 2);
        assert_eq!(l.users["1"], ["moddex:a"], "one badge a person");
        assert_eq!(l.users["7"], ["moddex:g"]);
    }
}
