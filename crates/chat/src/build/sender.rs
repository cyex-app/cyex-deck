//! Sender, badges and name colors from IRC tags.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use cyex_core::color::{Rgb, Theme, readable_name};
use cyex_core::pool::Pool;

use crate::irc::{Line, unescape};
use crate::model::{Badge, NameColor, Sender};

/// Twitch's colors for users who never picked one.
const DEFAULT_COLORS: [&str; 15] = [
    "#ff0000", "#0000ff", "#00ff00", "#b22222", "#ff7f50", "#9acd32", "#ff4500", "#2e8b57",
    "#daa520", "#d2691e", "#5f9ea0", "#1e90ff", "#ff69b4", "#8a2be2", "#00ff7f",
];

/// C8 Readable variants per raw color (both themes are stored, so a theme switch needs no
/// recompute). A cheap handle: `shared()` hands every room the same map (V107-M2), `default()`
/// makes a private one. Past `MAX` entries the map is cleared (cheap, refills in a blink).
#[derive(Default, Clone)]
pub struct Colors(Arc<Mutex<HashMap<String, NameColor>>>);

impl Colors {
    const MAX: usize = 16_384;

    /// The process-wide cache all chat rooms use.
    pub fn shared() -> Self {
        static SHARED: OnceLock<Colors> = OnceLock::new();
        SHARED.get_or_init(Colors::default).clone()
    }

    pub fn get(&mut self, raw: &str) -> NameColor {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = map.get(raw) {
            return c.clone();
        }
        let rgb = Rgb::parse(raw).unwrap_or(Rgb::new(0x80, 0x80, 0x80));
        let color = NameColor {
            dark: readable_name(rgb, Theme::Dark).to_hex().into(),
            light: readable_name(rgb, Theme::Light).to_hex().into(),
        };
        if map.len() >= Self::MAX {
            map.clear();
        }
        map.insert(raw.to_owned(), color.clone());
        color
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

/// The color Twitch shows for a user without one, stable per user.
pub fn default_color(user_id: &str, login: &str) -> &'static str {
    let seed = user_id
        .parse::<u64>()
        .unwrap_or_else(|_| login.bytes().map(u64::from).sum());
    DEFAULT_COLORS[(seed % DEFAULT_COLORS.len() as u64) as usize]
}

/// V114-M22 Distinct senders kept by lines anywhere, past this the rest go unshared.
const SENDERS_CAP: usize = 200_000;
/// V114-M22 Badge sets and versions (`subscriber`, `12`): few distinct ones.
const BADGE_WORDS_CAP: usize = 20_000;

/// V114-M22 The shared copy of a sender: a chatter's lines all point at one while their name,
/// colour and badges stay the same.
pub fn share(s: Sender) -> Arc<Sender> {
    static SENDERS: OnceLock<Pool<Sender>> = OnceLock::new();
    SENDERS.get_or_init(|| Pool::new(SENDERS_CAP)).value(s)
}

pub fn badge_word(w: &str) -> Arc<str> {
    static WORDS: OnceLock<Pool<str>> = OnceLock::new();
    WORDS.get_or_init(|| Pool::new(BADGE_WORDS_CAP)).str(w)
}

/// Sender of a PRIVMSG or USERNOTICE. `None` without a user id.
pub fn sender(line: &Line<'_>, colors: &mut Colors) -> Option<Sender> {
    let id = line.tag_nonempty("user-id")?.to_owned();
    let login = line
        .tag_nonempty("login")
        .map(str::to_owned)
        .unwrap_or_else(|| line.nick().to_owned());
    let display = line
        .tag("display-name")
        // V110-F94 Shown, so cleaned like the text.
        .map(|d| crate::tokenize::shown(&d).trim().to_owned())
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| login.clone());
    let raw = line
        .tag_nonempty("color")
        .unwrap_or_else(|| default_color(&id, &login));
    Some(Sender {
        color: colors.get(raw),
        badges: badges(line.raw_tag("badges"), line.raw_tag("badge-info")),
        id,
        login,
        display,
    })
}

/// `badges=subscriber/12,premium/1` with `badge-info=subscriber/14`.
pub fn badges(badges: Option<&str>, info: Option<&str>) -> Vec<Badge> {
    let info: Vec<(&str, &str)> = info
        .unwrap_or("")
        .split(',')
        .filter_map(|b| b.split_once('/'))
        .collect();
    badges
        .unwrap_or("")
        .split(',')
        .filter_map(|b| b.split_once('/'))
        .map(|(set, version)| Badge {
            set: badge_word(set),
            version: badge_word(version),
            info: info
                .iter()
                .find(|(s, _)| *s == set)
                .map(|(_, v)| unescape(v).into_owned())
                .filter(|v| !v.is_empty()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges_with_info() {
        let b = badges(
            Some("predictions/blue-1,subscriber/3012,premium/1"),
            Some(r"predictions/Yes\sthey\swill,subscriber/26"),
        );
        assert_eq!(b.len(), 3);
        assert_eq!(b[0].info.as_deref(), Some("Yes they will"));
        assert_eq!((&*b[1].set, &*b[1].version), ("subscriber", "3012"));
        assert_eq!(b[1].info.as_deref(), Some("26"));
        assert_eq!(b[2].info, None);
        assert!(badges(Some(""), None).is_empty());
    }

    #[test]
    fn sender_falls_back_to_login_and_default_color() {
        let line = Line::parse("@user-id=7;display-name= :foo!foo@foo.tmi.twitch.tv PRIVMSG #c :hi").unwrap();
        let s = sender(&line, &mut Colors::default()).unwrap();
        assert_eq!((s.login.as_str(), s.display.as_str()), ("foo", "foo"));
        assert_eq!(default_color("7", "foo"), DEFAULT_COLORS[7]);
        assert!(s.color.dark.starts_with('#'));
        assert!(!s.localized());
    }

    #[test]
    fn v110_f94_a_display_name_shows_no_controls_or_overrides() {
        let name = |tag: &str| {
            let raw = format!("@user-id=7;display-name={tag} :foo!foo@foo.tmi.twitch.tv PRIVMSG #c :hi");
            sender(&Line::parse(&raw).unwrap(), &mut Colors::default()).unwrap().display
        };
        assert_eq!(name("\u{202e}Mod\u{1}\u{202c}"), "Mod");
        assert_eq!(name("\u{202e}\u{2066}"), "foo");
        assert_eq!(name("サイ"), "サイ");
    }

    #[test]
    fn v114_m22_a_chatters_lines_share_one_sender_until_it_changes() {
        let line = |badges: &str| {
            let raw = format!("@user-id=7;display-name=Foo;color=#123456;badges={badges} :foo!foo@foo.tmi.twitch.tv PRIVMSG #c :hi");
            share(sender(&Line::parse(&raw).unwrap(), &mut Colors::shared()).unwrap())
        };
        let (a, b) = (line("subscriber/12"), line("subscriber/12"));
        assert!(Arc::ptr_eq(&a, &b));
        let c = line("subscriber/12,vip/1");
        assert!(!Arc::ptr_eq(&a, &c));
        assert!(Arc::ptr_eq(&a.badges[0].set, &c.badges[0].set), "badge words are shared too");
        assert!(Arc::ptr_eq(&a.color.dark, &c.color.dark), "and colours");
    }

    #[test]
    fn shared_handles_share_entries_and_private_ones_do_not() {
        let (mut a, mut b) = (Colors::shared(), Colors::shared());
        a.get("#123456");
        assert!(b.0.lock().unwrap().contains_key("#123456"));
        assert_eq!(a.get("#123456"), b.get("#123456"));
        let mut own = Colors::default();
        own.get("#abcdef");
        assert_eq!(own.len(), 1);
        assert!(!a.0.lock().unwrap().contains_key("#abcdef"));
    }

    #[test]
    fn both_themes_stored_and_cap_clears() {
        let mut c = Colors::default();
        let v = c.get("#336699");
        assert_ne!(v.dark, v.light);
        for i in 0..=Colors::MAX {
            c.get(&format!("#{:06x}", i));
        }
        assert!(c.len() <= Colors::MAX);
    }
}
