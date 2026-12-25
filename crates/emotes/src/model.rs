//! Emotes and sets as every provider maps them.

use std::sync::{Arc, OnceLock};

use cyex_core::pool::Pool;

use cyex_chat::model::{EmoteLook, NoticeEmote, Provider};
use cyex_chat::tokenize::Found;
use serde::Serialize;
use ts_rs::TS;

// V114-M24 Ids, names and the people behind an emote are shared strings ([`word`]): the same
// emote in many channels, and the lines that show it, point at one copy. `Arc<str>` and
// `Box<str>` serialize and type as `String`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Emote {
    pub provider: Provider,
    /// The provider's id, also the picture's.
    pub id: Arc<str>,
    /// What's typed in chat.
    pub name: Arc<str>,
    /// 7TV: the emote's own name when the set renamed it.
    pub original: Option<Arc<str>>,
    /// C7
    pub zero_width: bool,
    /// C7 FFZ modifier emote: these flags go to the emote before it.
    pub modifier: Option<u32>,
    /// 2.4
    pub unlisted: bool,
    pub animated: bool,
    /// At 1x, when the provider says.
    pub size: Option<(u16, u16)>,
    /// Who made it: 7TV owner, BTTV or FFZ uploader. Display name.
    pub owner: Option<Arc<str>>,
    /// When it was added to the set (ISO), 7TV.
    pub added_at: Option<Box<str>>,
    /// Who added it, 7TV user id (names are looked up when a card opens).
    #[serde(skip)]
    pub added_by: Option<Arc<str>>,
    /// V113-30 cyex.tv: the adder's name, when the set carries one (`added_by_user`).
    #[serde(skip)]
    pub added_by_name: Option<Arc<str>>,
    /// I106-3 7TV private flag (only its owner may add it).
    #[serde(skip)]
    pub private: bool,
    /// 7TV user id of who made it.
    #[serde(skip)]
    pub owner_id: Option<Arc<str>>,
    /// 1.41 BTTV user id or FFZ login of who made it, for their page.
    #[serde(skip)]
    pub owner_key: Option<Arc<str>>,
    /// 1.41 Card flags: 7TV NSFW and personal-set rules, BTTV shared.
    #[serde(skip)]
    pub nsfw: bool,
    #[serde(skip)]
    pub approved_personal: bool,
    #[serde(skip)]
    pub denied_personal: bool,
    #[serde(skip)]
    pub shared: bool,
}

impl Emote {
    pub fn new(provider: Provider, id: impl AsRef<str>, name: impl AsRef<str>) -> Self {
        Self {
            provider,
            id: word(id.as_ref()),
            name: word(name.as_ref()),
            original: None,
            zero_width: false,
            modifier: None,
            unlisted: false,
            animated: false,
            size: None,
            owner: None,
            added_at: None,
            added_by: None,
            added_by_name: None,
            private: false,
            owner_id: None,
            owner_key: None,
            nsfw: false,
            approved_personal: false,
            denied_personal: false,
            shared: false,
        }
    }

    /// V113-30 cyex.tv: who added it, by name without asking: the set's own answer, else the emote's
    /// owner, else an account in `me` (id, name). `None` when none of them is the adder.
    pub fn adder_name(&self, me: &[(&str, &str)]) -> Option<String> {
        if let Some(n) = &self.added_by_name {
            return Some(n.to_string());
        }
        let id = self.added_by.as_deref()?;
        let owner = self.owner_id.as_deref().zip(self.owner.as_deref());
        owner
            .into_iter()
            .chain(me.iter().copied())
            .find(|(i, _)| *i == id)
            .map(|(_, n)| n.to_owned())
    }

    /// V111-01 The emote as an emote-change line carries it.
    pub fn notice(&self) -> NoticeEmote {
        NoticeEmote {
            provider: self.provider,
            id: self.id.to_string(),
            name: self.name.to_string(),
            animated: self.animated,
            size: self.size,
        }
    }

    pub fn found(&self) -> Found {
        Found {
            provider: self.provider,
            id: self.id.clone(),
            name: Some(self.name.clone()),
            zero_width: self.zero_width,
            modifier: self.modifier,
            unlisted: self.unlisted,
            look: EmoteLook {
                animated: self.animated.then_some(true),
                size: self.size,
            },
        }
    }
}

/// V114-M24 The shared copy of an emote id or name, or an emote owner's id or name: the
/// same pool chat lines take theirs from.
pub fn word(w: &str) -> Arc<str> {
    cyex_chat::tokenize::emote_word(w)
}

/// V114-M25 Distinct emote records kept by sets anywhere; past this the rest go unshared.
const RECORDS_CAP: usize = 1_000_000;

/// V114-M25 The shared copy of an emote record: the same emote with the same facts in many
/// channels' sets (BTTV and FFZ, 7TV when added alike, the global sets) is kept once.
pub fn shared(e: Emote) -> Arc<Emote> {
    static RECORDS: OnceLock<Pool<Emote>> = OnceLock::new();
    RECORDS.get_or_init(|| Pool::new(RECORDS_CAP)).value(e)
}

/// V114-M24 [`word`] for an optional one.
pub fn word_of<S: AsRef<str>>(w: Option<S>) -> Option<Arc<str>> {
    w.map(|w| word(w.as_ref()))
}

/// What a set is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Scope {
    Global,
    Channel,
    /// C9 Only its owner's messages.
    Personal,
    /// V108-C32 An event set 7TV granted to people (an entitlement), one section per set.
    Special,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmoteSet {
    pub id: String,
    pub provider: Provider,
    pub scope: Scope,
    pub emotes: Vec<Arc<Emote>>,
    /// V108-C31 7TV's name for the set, when it was asked for.
    pub name: Option<String>,
    /// V118-96 BTTV: the channel's page there, which lists its emotes.
    pub page: Option<String>,
}

impl EmoteSet {
    pub fn new(id: impl Into<String>, provider: Provider, scope: Scope, emotes: Vec<Emote>) -> Self {
        Self {
            id: id.into(),
            provider,
            scope,
            emotes: emotes.into_iter().map(shared).collect(),
            name: None,
            page: None,
        }
    }

    pub fn get(&self, name: &str) -> Option<&Arc<Emote>> {
        self.emotes.iter().find(|e| &*e.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v114_m25_alike_records_in_two_sets_are_one() {
        let e = |added: &str| {
            let mut e = Emote::new(Provider::Bttv, "5e76d338d6581c3724c0f0b2", "catJAM");
            e.added_at = Some(added.into());
            e
        };
        let a = EmoteSet::new("a", Provider::Bttv, Scope::Channel, vec![e("2024")]);
        let b = EmoteSet::new("b", Provider::Bttv, Scope::Channel, vec![e("2024")]);
        let c = EmoteSet::new("c", Provider::Bttv, Scope::Channel, vec![e("2025")]);
        assert!(Arc::ptr_eq(&a.emotes[0], &b.emotes[0]));
        assert!(!Arc::ptr_eq(&a.emotes[0], &c.emotes[0]));
        assert!(Arc::ptr_eq(&a.emotes[0].id, &c.emotes[0].id), "the id is one string either way");
    }

    #[test]
    fn adder_name_prefers_the_sets_answer_then_owner_then_me() {
        let mut e = Emote::new(Provider::Cyextv, "1", "x");
        e.added_by = Some("o".into());
        assert_eq!(e.adder_name(&[]), None);
        e.owner_id = Some("o".into());
        e.owner = Some("Owner".into());
        assert_eq!(e.adder_name(&[("m", "Me")]).as_deref(), Some("Owner"));
        e.added_by = Some("m".into());
        assert_eq!(e.adder_name(&[("m", "Me")]).as_deref(), Some("Me"));
        e.added_by_name = Some("Ed".into());
        assert_eq!(e.adder_name(&[]).as_deref(), Some("Ed"));
    }
}
