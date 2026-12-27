//! V119-27 cyex badges from cyex.tv's API (https://cyex.app/deck/docs/): the kinds and who wears
//! what, read into the same `Kinds` and `Snapshot` as the first API's answers. Pictures are taken
//! as given: a list of files, moving ones (WebP) and still ones (PNG), by size name.

use std::collections::HashMap;

use serde::Deserialize;

use super::{Held, Images, Kind, Kinds, Snapshot};

pub const BASE: &str = "https://api.cyex.tv";
pub const KINDS: &str = "/v1/deck/badges";
pub const USERS: &str = "/v1/deck/badges/users?platform=twitch";

#[derive(Deserialize)]
pub(super) struct Badges {
    badges: Vec<Badge>,
}

#[derive(Deserialize)]
struct Badge {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    tooltip: Option<String>,
    /// None for `custom`: the wearer's own picture comes with the wearer.
    #[serde(default)]
    image: Option<Image>,
}

#[derive(Deserialize)]
struct Image {
    #[serde(default)]
    files: Vec<File>,
}

#[derive(Deserialize)]
struct File {
    /// `1x.webp`, `1x.png`, … `large.png`.
    name: String,
    #[serde(default)]
    is_static: bool,
    url: String,
}

#[derive(Deserialize)]
pub(super) struct Users {
    users: Vec<User>,
}

#[derive(Deserialize)]
struct User {
    platform_user_id: String,
    #[serde(default)]
    badges: Vec<Worn>,
}

#[derive(Deserialize)]
struct Worn {
    badge_id: String,
    #[serde(default)]
    number: Option<u32>,
    #[serde(default)]
    image: Option<Image>,
}

impl Image {
    /// The moving or the still files as one set; `None` without the smallest one.
    fn set(&self, still: bool) -> Option<Images> {
        let pick = |size: &str| {
            let fits = |f: &&File| f.is_static == still && f.name.rsplit_once('.').is_some_and(|(n, _)| n == size);
            // PNG first, like the first API's still pictures.
            let mut found = self.files.iter().filter(fits);
            let first = found.next();
            let png = first.into_iter().chain(found).find(|f| f.name.ends_with(".png"));
            png.or(first).map(|f| f.url.clone())
        };
        Some(Images {
            x1: pick("1x")?,
            x2: pick("2x").unwrap_or_default(),
            x4: pick("4x").unwrap_or_default(),
            large: pick("large"),
        })
    }
}

impl From<Badges> for Kinds {
    fn from(b: Badges) -> Self {
        let badges = b
            .badges
            .into_iter()
            .map(|b| {
                let still = b.image.as_ref().and_then(|i| i.set(true));
                let moving = b.image.as_ref().and_then(|i| i.set(false));
                let title = [b.tooltip, b.name].into_iter().flatten().find(|t| !t.trim().is_empty());
                // Without still files the moving ones are all there is.
                let (images, animated) = match (still, moving) {
                    (Some(s), m) => (Some(s), m),
                    (None, m) => (m, None),
                };
                Kind { id: b.id, title: title.unwrap_or_default(), images, animated }
            })
            .collect();
        Kinds { badges }
    }
}

impl From<Users> for Snapshot {
    fn from(u: Users) -> Self {
        let held = |w: Worn| Held {
            // cyex Plus pictures never move: the still files first.
            images: w.image.and_then(|i| i.set(true).or_else(|| i.set(false))),
            id: w.badge_id,
            number: w.number,
        };
        let users: HashMap<String, Vec<Held>> = u
            .users
            .into_iter()
            .map(|u| (u.platform_user_id, u.badges.into_iter().map(held).collect()))
            .collect();
        Snapshot { users }
    }
}
