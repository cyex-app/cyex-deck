//! What chat looks words up in (C11): channel sets before global ones, providers in the
//! user's order. Personal emotes (C9) only for their owner, and the account's own Twitch
//! emotes for its own lines, which Twitch doesn't tag.

use std::collections::HashMap;
use std::sync::Arc;

use cyex_chat::model::Provider;
use cyex_chat::tokenize::{Emotes, Found, plus};

use crate::model::{Emote, EmoteSet, Scope};

/// Name → emote. The first set given wins a name. V114-M24 The key is the record's own
/// name (shared), not a second copy of it.
#[derive(Debug, Default)]
pub struct Lookup {
    map: HashMap<Arc<str>, Arc<Emote>>,
}

impl Lookup {
    pub fn build<'a>(sets: impl IntoIterator<Item = &'a EmoteSet>) -> Self {
        let mut map: HashMap<Arc<str>, Arc<Emote>> = HashMap::new();
        for set in sets {
            for e in &set.emotes {
                map.entry(e.name.clone()).or_insert_with(|| e.clone());
            }
        }
        Self { map }
    }

    pub fn get(&self, name: &str) -> Option<&Arc<Emote>> {
        self.map.get(name)
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

/// C11 Channel sets first, then global ones, each by the provider order (Twitch first).
pub fn ordered<'a>(sets: &'a [Arc<EmoteSet>], priority: &[Provider]) -> Vec<&'a EmoteSet> {
    let rank = |p: Provider| priority.iter().position(|x| *x == p).unwrap_or(priority.len());
    let scope = |s: Scope| match s {
        Scope::Personal => 0,
        Scope::Special => 1,
        Scope::Channel => 2,
        Scope::Global => 3,
    };
    let mut out: Vec<&EmoteSet> = sets.iter().map(Arc::as_ref).collect();
    out.sort_by_key(|s| (scope(s.scope), rank(s.provider)));
    out
}

/// Everything one room's lines are tokenized with.
#[derive(Clone, Default)]
pub struct RoomEmotes {
    /// The channel's own sets; they win over `global`.
    pub lookup: Arc<Lookup>,
    /// The global sets, one lookup shared by every room (not a copy per channel).
    pub global: Arc<Lookup>,
    /// C9 By Twitch user id.
    pub personal: Arc<HashMap<String, Arc<Lookup>>>,
    /// The reading account's id and its Twitch emotes.
    pub mine: Option<(String, Arc<Lookup>)>,
    /// V113-20 A service whose personal emotes this channel turned off (cyex.tv's
    /// `allow_personal_emotes`): its personal hits fall through to the channel and global sets.
    pub personal_off: Option<Provider>,
    /// V114-43 The channel's cyex.tv `modifiers` setting (`KEKW+w`).
    pub modifiers: plus::Mode,
}

impl Emotes for RoomEmotes {
    fn find(&self, word: &str, sender: &str) -> Option<Found> {
        if !sender.is_empty() {
            if let Some((me, twitch)) = &self.mine
                && me == sender
                && let Some(e) = twitch.get(word)
            {
                return Some(e.found());
            }
            if let Some(e) = self.personal.get(sender).and_then(|l| l.get(word))
                && self.personal_off != Some(e.provider)
            {
                return Some(e.found());
            }
        }
        self.lookup.get(word).or_else(|| self.global.get(word)).map(|e| e.found())
    }

    fn modifiers(&self) -> plus::Mode {
        self.modifiers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(provider: Provider, scope: Scope, names: &[&str]) -> Arc<EmoteSet> {
        let emotes = names
            .iter()
            .map(|n| Emote::new(provider, format!("{provider:?}-{n}"), *n))
            .collect();
        Arc::new(EmoteSet::new("s", provider, scope, emotes))
    }

    #[test]
    fn channel_beats_global_then_priority() {
        let sets = vec![
            set(Provider::Seventv, Scope::Global, &["a", "b", "c"]),
            set(Provider::Ffz, Scope::Channel, &["a"]),
            set(Provider::Bttv, Scope::Channel, &["a", "b"]),
        ];
        let order = ordered(&sets, &[Provider::Seventv, Provider::Bttv, Provider::Ffz]);
        let l = Lookup::build(order);
        assert_eq!(l.get("a").unwrap().provider, Provider::Bttv);
        assert_eq!(l.get("b").unwrap().provider, Provider::Bttv);
        assert_eq!(l.get("c").unwrap().provider, Provider::Seventv);
        let l = Lookup::build(ordered(
            &sets,
            &[Provider::Ffz, Provider::Bttv, Provider::Seventv],
        ));
        assert_eq!(l.get("a").unwrap().provider, Provider::Ffz);
    }

    #[test]
    fn a_channel_layer_over_the_shared_globals_finds_what_one_lookup_did() {
        let channel = vec![
            set(Provider::Ffz, Scope::Channel, &["a", "f"]),
            set(Provider::Bttv, Scope::Channel, &["a", "b"]),
        ];
        let globals = vec![
            set(Provider::Seventv, Scope::Global, &["a", "b", "c"]),
            set(Provider::Twitch, Scope::Global, &["c", "Kappa"]),
        ];
        let priority = [Provider::Twitch, Provider::Seventv, Provider::Bttv, Provider::Ffz];
        let all: Vec<Arc<EmoteSet>> = channel.iter().chain(&globals).cloned().collect();
        let one = RoomEmotes {
            lookup: Arc::new(Lookup::build(ordered(&all, &priority))),
            ..RoomEmotes::default()
        };
        let two = RoomEmotes {
            lookup: Arc::new(Lookup::build(ordered(&channel, &priority))),
            global: Arc::new(Lookup::build(ordered(&globals, &priority))),
            ..RoomEmotes::default()
        };
        for word in ["a", "b", "c", "f", "Kappa", "none"] {
            assert_eq!(one.find(word, "").map(|f| f.id), two.find(word, "").map(|f| f.id), "{word}");
        }
    }

    #[test]
    fn personal_and_own_emotes_only_for_their_sender() {
        let room = RoomEmotes {
            lookup: Arc::new(Lookup::build([
                set(Provider::Seventv, Scope::Channel, &["x"]).as_ref()
            ])),
            global: Arc::default(),
            personal: Arc::new(HashMap::from([(
                "7".to_owned(),
                Arc::new(Lookup::build([set(
                    Provider::Seventv,
                    Scope::Personal,
                    &["p", "x"],
                )
                .as_ref()])),
            )])),
            mine: Some((
                "1".into(),
                Arc::new(Lookup::build([
                    set(Provider::Twitch, Scope::Global, &["Kappa"]).as_ref()
                ])),
            )),
            personal_off: None,
            modifiers: plus::Mode::All,
        };
        assert!(room.find("p", "7").is_some());
        assert!(room.find("nope", "7").is_none());
        assert!(room.find("p", "8").is_none());
        assert!(room.find("Kappa", "1").is_some());
        assert!(room.find("Kappa", "2").is_none());
        assert_eq!(&*room.find("x", "7").unwrap().id, "Seventv-x");
    }

    #[test]
    fn v113_20_a_channel_can_turn_one_service_s_personal_emotes_off() {
        let personal = Arc::new(HashMap::from([
            ("7".to_owned(), Arc::new(Lookup::build([set(Provider::Cyextv, Scope::Personal, &["p", "x"]).as_ref()]))),
            ("8".to_owned(), Arc::new(Lookup::build([set(Provider::Seventv, Scope::Personal, &["q"]).as_ref()]))),
        ]));
        let room = RoomEmotes {
            lookup: Arc::new(Lookup::build([set(Provider::Bttv, Scope::Channel, &["x"]).as_ref()])),
            personal,
            personal_off: Some(Provider::Cyextv),
            ..RoomEmotes::default()
        };
        assert!(room.find("p", "7").is_none(), "cyex.tv's personal emote is off here");
        assert_eq!(&*room.find("x", "7").unwrap().id, "Bttv-x", "the channel's emote shows instead");
        assert!(room.find("q", "8").is_some(), "7TV's stay");
    }
}
