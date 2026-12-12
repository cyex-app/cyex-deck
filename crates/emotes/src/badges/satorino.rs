//! V114-04 Satorino: `GET satorino.satos.cc/api/badges/v2` is the catalogue keyed by artwork id
//! and the artwork ids each Twitch id wears, in display order. Every size points at one animated
//! WebP (72 px), so that file is also the hover preview.

use std::collections::HashMap;

use serde::Deserialize;

use super::{BadgeSet, Loaded, def, picture, slug, title};

pub const URL: &str = "https://satorino.satos.cc/api/badges/v2";

#[derive(Deserialize)]
pub struct Raw {
    #[serde(default)]
    badges: HashMap<String, Badge>,
    #[serde(default)]
    users: HashMap<String, Vec<String>>,
}

#[derive(Deserialize)]
struct Badge {
    #[serde(default)]
    name: String,
    /// "Owner · Black full": the title, then the variant.
    #[serde(default, rename = "pickerName")]
    picker_name: String,
    #[serde(default)]
    image1x: String,
    #[serde(default)]
    image2x: String,
    #[serde(default)]
    image3x: String,
}

impl Badge {
    /// The title without the variant; the lowercase `name` when there is no picker name.
    fn title(&self) -> String {
        let head = self.picker_name.split(" · ").next().unwrap_or_default();
        let t = title(head);
        if !t.is_empty() {
            return t;
        }
        let mut t = title(&self.name);
        if let Some(c) = t.get(..1) {
            t = c.to_uppercase() + &t[1..];
        }
        t
    }

    /// 1x, 2x and the largest, each falling back to the next smaller one there is.
    fn sizes(&self) -> Option<[&str; 3]> {
        fn ok(u: &str) -> Option<&str> {
            picture(u).then_some(u)
        }
        let small = ok(&self.image1x).or(ok(&self.image2x)).or(ok(&self.image3x))?;
        let mid = ok(&self.image2x).unwrap_or(small);
        let big = ok(&self.image3x).unwrap_or(mid);
        Some([small, mid, big])
    }
}

impl From<Raw> for Loaded {
    fn from(raw: Raw) -> Self {
        let mut out = Loaded::default();
        let mut ids = HashMap::new();
        for (key, b) in &raw.badges {
            let name = slug(key);
            let t = b.title();
            let Some(sizes) = b.sizes() else { continue };
            if name.is_empty() || t.is_empty() {
                continue;
            }
            let mut badge = def(BadgeSet::Satorino, &name, &t, sizes);
            // The largest file is the preview (no bigger one exists).
            badge.image_large = Some(sizes[2].to_owned());
            ids.insert(key.clone(), badge.id.clone());
            out.defs.push(badge);
        }
        // Same order every load.
        out.defs.sort_by(|a, b| a.id.cmp(&b.id));
        for (user, worn) in &raw.users {
            for key in worn {
                if let Some(id) = ids.get(key) {
                    out.give(user, id);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::*;

    #[test]
    fn the_feed_becomes_badges_in_display_order() {
        let l: Loaded = fixture::<Raw>("satorino.json").into();
        assert_eq!(l.defs.len(), 3, "the one without an https picture is skipped");
        let owner = l.defs.iter().find(|d| d.id == "satorino:owner-v2").unwrap();
        assert_eq!(owner.title, "Owner");
        assert_eq!(owner.image1x, "https://satorino.satos.cc/badges/owner-v2.webp");
        assert_eq!(owner.image_large.as_deref(), Some("https://satorino.satos.cc/badges/owner-v2.webp"));
        let dev = l.defs.iter().find(|d| d.id == "satorino:dev").unwrap();
        assert_eq!(dev.title, "Dev", "no picker name: the name, capitalised");
        assert_eq!(dev.image4x, "https://satorino.satos.cc/badges/dev-big.webp");
        assert_eq!(l.users["61021189"], ["satorino:tester", "satorino:owner-v2", "satorino:dev"]);
        assert!(!l.users.contains_key("35694586"), "only unknown or skipped badges");
        assert!(!l.users.contains_key("abc"));
    }
}
