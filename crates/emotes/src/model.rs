//! Emotes and sets as every provider maps them.

use std::sync::Arc;

use cyex_chat::model::{EmoteLook, NoticeEmote, Provider};
use cyex_chat::tokenize::Found;
use serde::Serialize;
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Emote {
    pub provider: Provider,
    /// The provider's id, also the picture's.
    pub id: String,
    /// What's typed in chat.
    pub name: String,
    /// 7TV: the emote's own name when the set renamed it.
    pub original: Option<String>,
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
    pub owner: Option<String>,
    /// When it was added to the set (ISO), 7TV.
    pub added_at: Option<String>,
    /// Who added it, 7TV user id (names are looked up when a card opens).
    #[serde(skip)]
    pub added_by: Option<String>,
    /// V113-30 cyex.tv: the adder's name, when the set carries one (`added_by_user`).
    #[serde(skip)]
    pub added_by_name: Option<String>,
    /// I106-3 7TV private flag (only its owner may add it).
    #[serde(skip)]
    pub private: bool,
    /// 7TV user id of who made it.
    #[serde(skip)]
    pub owner_id: Option<String>,
    /// 1.41 BTTV user id or FFZ login of who made it, for their page.
    #[serde(skip)]
    pub owner_key: Option<String>,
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
    pub fn new(provider: Provider, id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            provider,
            id: id.into(),
            name: name.into(),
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
            return Some(n.clone());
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
            id: self.id.clone(),
            name: self.name.clone(),
            animated: self.animated,
            size: self.size,
        }
    }

    pub fn found(&self) -> Found {
        Found {
            provider: self.provider,
            id: self.id.clone(),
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
}

impl EmoteSet {
    pub fn new(id: impl Into<String>, provider: Provider, scope: Scope, emotes: Vec<Emote>) -> Self {
        Self {
            id: id.into(),
            provider,
            scope,
            emotes: emotes.into_iter().map(Arc::new).collect(),
            name: None,
        }
    }

    pub fn get(&self, name: &str) -> Option<&Arc<Emote>> {
        self.emotes.iter().find(|e| e.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
