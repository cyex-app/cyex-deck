//! V119-25 What history lines (a chat's first history, a refill, the lines of a gap) would have sent
//! to the feed tabs live: the app takes the copies and adds them without a sound.

use std::sync::Arc;

use super::Room;
use crate::build::{GiftLink, Incoming};
use crate::model::{ChatMessage, Gone, GoneHow};

/// A history line after the rules looked at it. A hidden one can still go to a feed (an ignore's own).
pub(super) struct OldLine {
    pub m: ChatMessage,
    shown: bool,
    routes: Vec<String>,
}

impl OldLine {
    pub fn new(m: ChatMessage, shown: bool, routes: Vec<String>) -> Self {
        Self { m, shown, routes }
    }
}

/// Which gifts of a page are part of a mass gift's line live (C16): those go to no feed of their own.
pub(super) struct Gifts {
    each: bool,
}

impl Gifts {
    /// `each`: every gift is its own line (V114-36).
    pub fn new(each: bool) -> Self {
        Self { each }
    }

    /// Also when a page starts in the middle of one: its own line is on the page before.
    pub fn merged(&self, incoming: &Incoming) -> bool {
        !self.each && matches!(incoming, Incoming::Gift { gift: GiftLink::Single { community: Some(_), .. }, .. })
    }
}

/// History says message `id` was deleted.
pub fn deleted<'a>(id: &str, mut lines: impl Iterator<Item = &'a mut ChatMessage>) {
    if let Some(m) = lines.find(|m| m.id == id) {
        m.mark_gone(&Gone::new(GoneHow::Deleted, None));
    }
}

/// History says this person was timed out (`secs`) or banned: what they said before it is gone.
pub fn cleared<'a>(user_id: &str, secs: Option<u64>, lines: impl Iterator<Item = &'a mut ChatMessage>) {
    let gone = Gone::new(super::cleared(secs), None).with_secs(secs);
    for m in lines.filter(|m| m.notice.is_none() && m.sender_id() == Some(user_id)) {
        m.mark_gone(&gone);
    }
}

impl Room {
    /// Keeps what goes to feeds for the app; returns the lines the chat shows.
    pub(super) fn keep_copies(&mut self, old: Vec<OldLine>) -> Vec<Arc<ChatMessage>> {
        let mut shown = Vec::with_capacity(old.len());
        for line in old {
            if !line.shown && line.routes.is_empty() {
                continue;
            }
            let m = Arc::new(line.m);
            if !line.routes.is_empty() {
                self.copies.push((m.clone(), line.routes));
            }
            if line.shown {
                shown.push(m);
            }
        }
        shown
    }

    /// The history lines for feed tabs since the last call, with their feeds.
    pub fn take_copies(&mut self) -> Vec<(Arc<ChatMessage>, Vec<String>)> {
        std::mem::take(&mut self.copies)
    }

    /// When the first live line came: from then on the room heard everything itself.
    pub fn live_from(&self) -> Option<i64> {
        self.live_from
    }
}

#[cfg(test)]
mod tests {
    use cyex_settings::schema::{Alert, Highlights, HiddenUser, IgnoreRule, PhraseRule};

    use super::*;
    use crate::build::Me;
    use crate::irc::Line;
    use crate::model::Flag;
    use crate::rules::Rules;
    use crate::tokenize::NoEmotes;

    fn said(id: &str, user: &str, ts: i64, text: &str) -> String {
        format!("@id={id};user-id={user};display-name=U{user};tmi-sent-ts={ts};historical=1 :u{user}!u@u PRIVMSG #chan :{text}")
    }

    fn room(h: &Highlights) -> Room {
        let mut r = Room::new("chan", Some(Me::new("1", "me", "Me")));
        r.set_rules(Arc::new(Rules::new(h)));
        r
    }

    fn rules() -> Highlights {
        let loud = Alert { sound: true, flash: true, notify: true, show: true, ..Alert::default() };
        Highlights {
            phrases: vec![
                PhraseRule { pattern: "loud".into(), alert: loud, ..PhraseRule::default() },
                PhraseRule {
                    pattern: "deck".into(),
                    alert: Alert { show: false, route: "Deck".into(), ..Alert::default() },
                    ..PhraseRule::default()
                },
            ],
            ignores: vec![IgnoreRule { pattern: "spam".into(), block: true, route: "Ignored".into(), ..IgnoreRule::default() }],
            hidden_users: vec![HiddenUser { id: "9".into(), login: "u9".into(), channel: String::new() }],
            ..Highlights::default()
        }
    }

    fn copies(r: &mut Room) -> Vec<(String, Vec<String>, bool)> {
        r.take_copies().into_iter().map(|(m, f)| (m.id.clone(), f, m.has(Flag::Deleted))).collect()
    }

    fn page() -> Vec<String> {
        vec![
            said("m1", "7", 1_000, "hey @me"),
            said("m2", "7", 2_000, "plain"),
            said("m3", "8", 3_000, "loud deck"),
            said("m4", "8", 4_000, "some spam"),
            said("m5", "9", 5_000, "hey @me"),
            said("m6", "1", 6_000, "loud, by me"),
            "@target-user-id=8;ban-duration=60;tmi-sent-ts=7000;historical=1 :tmi.twitch.tv CLEARCHAT #chan :u8".into(),
            "@login=u7;target-msg-id=m1;tmi-sent-ts=7100;historical=1 :tmi.twitch.tv CLEARMSG #chan :hey".into(),
        ]
    }

    fn want() -> Vec<(String, Vec<String>, bool)> {
        let row = |id: &str, f: &[&str]| (id.to_owned(), f.iter().map(|x| (*x).to_owned()).collect(), true);
        vec![row("m1", &["Mentions"]), row("m3", &["Mentions", "Deck"]), row("m4", &["Ignored"])]
    }

    /// Mentions, own feeds and ignored lines go where they go live; hidden people, own lines and
    /// everything else don't. Deleted and timed-out ones say so. Nothing asks for a sound.
    #[test]
    fn v119_25_history_goes_to_the_feeds_silently() {
        let mut r = room(&rules());
        let shown = r.history(&page(), 9_000, &NoEmotes);
        assert_eq!(shown.iter().filter(|m| m.sender.is_some()).map(|m| m.id.as_str()).collect::<Vec<_>>(), ["m1", "m2", "m3", "m6"]);
        assert_eq!(copies(&mut r), want());
        assert!(r.take_outcomes().is_empty(), "no sound, flash or pop-up");
        assert!(r.take_moments().is_empty());
        assert!(copies(&mut r).is_empty(), "taken once");
    }

    /// The same lines after a reconnect, and none twice.
    #[test]
    fn v119_25_a_gap_goes_there_too() {
        let mut r = room(&rules());
        r.fill_gap(&page(), 9_000, &NoEmotes);
        assert_eq!(copies(&mut r), want());
        assert!(r.take_outcomes().is_empty());
        r.fill_gap(&page()[..3], 9_000, &NoEmotes);
        assert!(copies(&mut r).is_empty(), "already here");
    }

    /// The people of a mass gift go to no feed of their own, also when its own line isn't on the page.
    #[test]
    fn v119_25_a_page_that_starts_inside_a_mass_gift() {
        let one = |id: &str, community: &str| {
            format!("@id={id};user-id=5;login=u5;display-name=U5;msg-id=subgift;{community}msg-param-recipient-id=6;msg-param-recipient-user-name=u6;msg-param-recipient-display-name=U6;msg-param-sub-plan=1000;system-msg=x;tmi-sent-ts=1000;historical=1 :tmi.twitch.tv USERNOTICE #chan")
        };
        let gift = |raw: &str| crate::build::build(&Line::parse(raw).unwrap(), &mut crate::build::Ctx::new(None, &mut Default::default(), 0)).unwrap();
        let (part, alone) = (one("g1", "msg-param-community-gift-id=77;"), one("g2", ""));
        assert!(Gifts::new(false).merged(&gift(&part)));
        assert!(!Gifts::new(false).merged(&gift(&alone)), "a gift to one person");
        assert!(!Gifts::new(true).merged(&gift(&part)), "every gift its own line");
    }

    #[test]
    fn v119_25_a_copy_looks_like_the_live_one() {
        let raw = said("m1", "7", 1_000, "loud deck");
        let mut live = room(&rules());
        live.handle_line(&Line::parse(&raw.replace(";historical=1", "")).unwrap(), 1_000, &NoEmotes);
        let (l, out) = live.take_outcomes().remove(0);
        let mut old = room(&rules());
        old.history(&[raw], 9_000, &NoEmotes);
        let (o, routes) = old.take_copies().remove(0);
        assert_eq!(routes, out.routes);
        assert_eq!((&o.meta.highlight, &o.body, o.ts), (&l.meta.highlight, &l.body, l.ts));
        assert!(o.has(Flag::Mention) && l.has(Flag::Mention));
    }
}
