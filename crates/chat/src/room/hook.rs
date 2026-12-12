//! S5 Plugins see a line before the user's rules do and may hide it, change its text or
//! highlight it. The app implements [`LineHook`]; rooms only apply what comes back. S7
//! Plugins can change lines that are in already, and swap their own for new ones. S14
//! They take lines back and empty a chat on screen.

use std::collections::HashMap;
use std::sync::Arc;

use super::Room;
use crate::model::{ChatMessage, Flag, Fragment, Highlight, HighlightKind, Provider, RoomEvent};
use crate::tokenize::{Emotes, Found, Input, tokenize};

/// What a hook wants done to a line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineChange {
    pub hide: bool,
    pub text: Option<String>,
    /// `#rrggbb(aa)`, or empty for the usual highlight color.
    pub highlight: Option<String>,
}

pub trait LineHook: Send + Sync {
    /// Called with the room's channel login. Must answer quickly: the room waits.
    fn check(&self, channel: &str, m: &ChatMessage) -> Option<LineChange>;

    /// A batch (history), in order: one wait for all of them instead of one per line.
    fn check_all(&self, channel: &str, ms: &[&ChatMessage]) -> Vec<Option<LineChange>> {
        ms.iter().map(|m| self.check(channel, m)).collect()
    }
}

/// Applies a hook's answer; `false`: it hides the line.
pub(super) fn changed(m: &mut ChatMessage, change: Option<LineChange>, emotes: &dyn Emotes) -> bool {
    let Some(change) = change else { return true };
    if change.hide {
        return false;
    }
    apply(m, &change, emotes);
    true
}

impl Room {
    /// `false`: a hook hides the line.
    pub(super) fn hooked(&self, m: &mut ChatMessage, emotes: &dyn Emotes) -> bool {
        let change = self.hook.as_ref().and_then(|h| h.check(&self.login, m));
        changed(m, change, emotes)
    }

    /// What the hook says about each of these lines, asked all at once.
    pub(super) fn hook_all(&self, ms: &[&ChatMessage]) -> Vec<Option<LineChange>> {
        match &self.hook {
            Some(h) if !ms.is_empty() => h.check_all(&self.login, ms),
            _ => vec![None; ms.len()],
        }
    }

    /// S7 A plugin's change to a line that's in already: new text or a highlight in place;
    /// hiding it marks it deleted, in the user's look for deleted lines.
    pub fn change(&mut self, id: &str, change: &LineChange, emotes: &dyn Emotes) -> Vec<RoomEvent> {
        let Some(slot) = self.buffer.iter_mut().find(|m| m.id == id) else {
            return Vec::new();
        };
        let mut m = (**slot).clone();
        apply(&mut m, change, emotes);
        if change.hide {
            m.set(Flag::Deleted);
        }
        let m = Arc::new(m);
        *slot = m.clone();
        let mut events = vec![RoomEvent::Update { message: m }];
        if change.hide {
            events.push(RoomEvent::Delete { id: id.to_owned(), gone: None });
        }
        events
    }

    /// S7 Swaps a line for one with the same id, where it was. `None`: it's gone.
    pub fn replace(&mut self, m: Arc<ChatMessage>) -> Option<RoomEvent> {
        let slot = self.buffer.iter_mut().find(|old| old.id == m.id)?;
        *slot = m.clone();
        Some(RoomEvent::Update { message: m })
    }

    /// S14 Takes a line out. `None`: it's gone already.
    pub fn remove(&mut self, id: &str) -> Option<RoomEvent> {
        let at = self.buffer.iter().position(|m| m.id == id)?;
        self.buffer.remove(at);
        Some(RoomEvent::Remove { id: id.to_owned() })
    }

    /// S14 Empties the chat on screen. A window opened later starts empty too; the
    /// connection and the room's state stay.
    pub fn wipe(&mut self) -> RoomEvent {
        self.buffer.clear();
        RoomEvent::Wipe
    }
}

fn apply(m: &mut ChatMessage, change: &LineChange, emotes: &dyn Emotes) {
    if let Some(text) = &change.text {
        m.body = retext(&m.body, text, m.sender_id().unwrap_or(""), emotes);
    }
    if let Some(color) = &change.highlight {
        m.meta.highlight = Some(Box::new(Highlight {
            kind: HighlightKind::Rule,
            color: (!color.is_empty()).then(|| color.clone()),
            words: None,
        }));
    }
}

/// New text, tokenized again. Twitch emotes the line had keep working by name.
fn retext(old: &[Fragment], text: &str, sender: &str, emotes: &dyn Emotes) -> Vec<Fragment> {
    let twitch: HashMap<&str, &str> = old
        .iter()
        .filter_map(|f| match f {
            Fragment::Emote {
                provider: Provider::Twitch,
                id,
                name,
                ..
            } => Some((&**name, &**id)),
            _ => None,
        })
        .collect();
    let known = Known { twitch, emotes };
    let input = Input {
        text,
        sender,
        emotes: "",
        gifs: "",
        bits: 0,
    };
    tokenize(&input, &[], &known).body
}

struct Known<'a> {
    twitch: HashMap<&'a str, &'a str>,
    emotes: &'a dyn Emotes,
}

impl Emotes for Known<'_> {
    fn find(&self, word: &str, sender: &str) -> Option<Found> {
        match self.twitch.get(word) {
            Some(id) => Some(Found::plain(Provider::Twitch, crate::tokenize::emote_word(id))),
            None => self.emotes.find(word, sender),
        }
    }

    /// V114-43 The channel's choice still holds for edited text.
    fn modifiers(&self) -> crate::tokenize::plus::Mode {
        self.emotes.modifiers()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::irc::Line;
    use crate::model::{RoomEvent, plain};
    use crate::tokenize::NoEmotes;

    struct Upper;

    impl LineHook for Upper {
        fn check(&self, channel: &str, m: &ChatMessage) -> Option<LineChange> {
            assert_eq!(channel, "chan");
            let text = plain(&m.body);
            if text.contains("secret") {
                return Some(LineChange {
                    hide: true,
                    ..LineChange::default()
                });
            }
            Some(LineChange {
                text: Some(format!("{} Kappa", text.to_uppercase())),
                highlight: Some("#ff0000".into()),
                ..LineChange::default()
            })
        }
    }

    fn feed(r: &mut Room, id: &str, text: &str, emotes: &str) -> Vec<RoomEvent> {
        let raw =
            format!("@id={id};emotes={emotes};user-id=7;tmi-sent-ts=1000 :bob!bob@bob PRIVMSG #chan :{text}");
        r.handle_line(&Line::parse(&raw).unwrap(), 1_000, &NoEmotes)
    }

    #[test]
    fn hooks_hide_change_and_highlight() {
        let mut r = Room::new("chan", None);
        r.set_hook(Some(Arc::new(Upper)));
        // "Kappa" was a Twitch emote in the line, so it still is after the change.
        let events = feed(&mut r, "1", "hi Kappa", "25:3-7");
        let RoomEvent::Message { message } = &events[0] else {
            panic!("{events:?}")
        };
        assert_eq!(plain(&message.body), "HI KAPPA Kappa");
        assert!(
            matches!(&message.body[..], [Fragment::Text { .. }, Fragment::Emote { id, .. }] if &**id == "25")
        );
        let h = message.meta.highlight.as_ref().unwrap();
        assert_eq!(
            (h.kind, h.color.as_deref()),
            (HighlightKind::Rule, Some("#ff0000"))
        );
        assert!(feed(&mut r, "2", "a secret", "").is_empty());
        assert_eq!(r.snapshot().messages.len(), 1);
        // History goes through it too.
        let old = r.history(
            &["@id=0;user-id=7;tmi-sent-ts=500 :bob!bob@bob PRIVMSG #chan :old secret".into()],
            1_000,
            &NoEmotes,
        );
        assert!(old.is_empty());
    }

    #[test]
    fn lines_change_and_swap_in_place() {
        let mut r = Room::new("chan", None);
        feed(&mut r, "1", "first", "");
        feed(&mut r, "2", "second", "");
        let change = LineChange {
            text: Some("changed".into()),
            highlight: Some(String::new()),
            ..LineChange::default()
        };
        let events = r.change("1", &change, &NoEmotes);
        assert!(matches!(&events[..], [RoomEvent::Update { message }] if plain(&message.body) == "changed"));
        let hide = LineChange {
            hide: true,
            ..LineChange::default()
        };
        assert!(matches!(&r.change("2", &hide, &NoEmotes)[..], [RoomEvent::Update { .. }, RoomEvent::Delete { .. }]));
        assert!(r.change("gone", &hide, &NoEmotes).is_empty());
        let mut new = (*r.snapshot().messages[0]).clone();
        new.body = vec![Fragment::text("swapped")];
        assert!(r.replace(Arc::new(new)).is_some());
        let snap = r.snapshot();
        assert_eq!(plain(&snap.messages[0].body), "swapped");
        assert!(snap.messages[1].has(Flag::Deleted));
    }

    #[test]
    fn lines_come_out_and_chats_empty() {
        let mut r = Room::new("chan", None);
        feed(&mut r, "1", "first", "");
        feed(&mut r, "2", "second", "");
        assert!(matches!(r.remove("1"), Some(RoomEvent::Remove { id }) if id == "1"));
        assert!(r.remove("1").is_none());
        assert_eq!(r.snapshot().messages.len(), 1);
        assert!(matches!(r.wipe(), RoomEvent::Wipe));
        assert!(r.snapshot().messages.is_empty());
        // New lines come in as before.
        assert_eq!(feed(&mut r, "3", "third", "").len(), 1);
        assert_eq!(r.snapshot().messages.len(), 1);
    }

    /// Counts how often the room asked, and hides "secret".
    struct Counting(std::sync::atomic::AtomicUsize);
    impl LineHook for Counting {
        fn check(&self, _: &str, m: &ChatMessage) -> Option<LineChange> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            plain(&m.body).contains("secret").then(|| LineChange { hide: true, ..LineChange::default() })
        }
        fn check_all(&self, _: &str, ms: &[&ChatMessage]) -> Vec<Option<LineChange>> {
            self.0.fetch_add(100, std::sync::atomic::Ordering::Relaxed);
            ms.iter()
                .map(|m| plain(&m.body).contains("secret").then(|| LineChange { hide: true, ..LineChange::default() }))
                .collect()
        }
    }

    #[test]
    fn a_page_of_history_is_asked_about_once_and_answers_land_on_their_lines() {
        let hook = Arc::new(Counting(std::sync::atomic::AtomicUsize::new(0)));
        let mut r = Room::new("chan", None);
        r.set_hook(Some(hook.clone()));
        let line = |id: u32, text: &str| format!("@id={id};user-id=7;tmi-sent-ts={} :bob!bob@bob PRIVMSG #chan :{text}", 100 + id);
        let old = r.history(&[line(1, "one"), line(2, "a secret"), line(3, "three"), line(4, "secret too"), line(5, "five")], 1_000, &NoEmotes);
        let texts: Vec<String> = old.iter().map(|m| plain(&m.body)).collect();
        assert_eq!(texts, ["one", "three", "five"]);
        assert_eq!(hook.0.load(std::sync::atomic::Ordering::Relaxed), 100);
    }
}
