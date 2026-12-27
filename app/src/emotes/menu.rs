//! 1.40 The emote menu: Twitch emotes by where they come from (with the channel's
//! locked ones, E5), then 7TV, BTTV and FFZ. Favorites and most used (C12) and emoji
//! (E1) are put together in the UI.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cyex_chat::model::Provider;
use cyex_emotes::{Emote, EmoteSet, Scope};
use cyex_twitch::gql::{self, ChannelEmotes, EmoteKind, EmoteSet as TwitchSet};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use super::{Emotes, load, owned};
use crate::auth::Auth;

/// E5 A channel's sub products and the rest, kept for the session up to an hour.
const CHANNEL_FRESH: Duration = Duration::from_secs(3600);

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EmoteMenu {
    pub twitch: Vec<MenuSection>,
    /// Why Twitch emotes are missing, e.g. signed out.
    pub twitch_note: Option<String>,
    pub seventv: Vec<MenuSection>,
    pub bttv: Vec<MenuSection>,
    pub ffz: Vec<MenuSection>,
    /// V112-04 cyex.tv.
    pub cyextv: Vec<MenuSection>,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MenuSection {
    pub id: String,
    pub title: String,
    pub avatar: Option<String>,
    pub emotes: Vec<MenuEmote>,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MenuEmote {
    #[serde(flatten)]
    pub emote: Emote,
    /// E5 Why you can't use it yet, e.g. "Tier 2 sub".
    pub locked: Option<String>,
    /// 1.40 Twitch sub emotes: the tier, 1 to 3.
    pub tier: Option<u8>,
    /// V114-33 Twitch emotes: what kind it is, for the headings inside a section.
    pub kind: Option<EmoteKind>,
}

fn open(emotes: impl IntoIterator<Item = Emote>) -> Vec<MenuEmote> {
    emotes
        .into_iter()
        .map(|emote| MenuEmote {
            emote,
            locked: None,
            tier: None,
            kind: None,
        })
        .collect()
}

pub async fn menu(app: &AppHandle, login: &str, account: Option<&str>) -> Result<EmoteMenu, String> {
    // 1.26 Whispers have no channel: the account's own channel stands in.
    let channel_id = match super::channel_id(app, login) {
        Some(id) => id,
        None if login.is_empty() => account.ok_or("Sign in to use emotes.")?.to_owned(),
        None => return Err("This chat isn’t open.".into()),
    };
    let (mine, note) = match account {
        Some(a) => match load::twitch_sets(app, a, &channel_id, false).await {
            Ok(sets) => (Some(sets), None),
            Err(e) => (None, Some(e)),
        },
        None => (None, Some("Sign in to use your Twitch emotes.".to_owned())),
    };
    let channel = channel_emotes(app, &channel_id).await;
    let sets = mine.as_deref().map_or(&[][..], Vec::as_slice);
    // V107-F10 A follow check only when the lists hold this channel's follower emotes.
    let follows = match account {
        Some(a) if owned::has_follower_emotes(sets, &channel_id) => {
            crate::tabs::follow::following(app, &channel_id, a).await.ok().flatten().unwrap_or(true)
        }
        _ => true,
    };
    let twitch = twitch_sections(sets, channel.as_deref(), &channel_id, follows);

    let state = app.state::<Emotes>();
    let inner = state.lock();
    let channel_sets: Vec<Arc<EmoteSet>> = inner
        .channels
        .get(login)
        .map(|c| c.sets.clone())
        .unwrap_or_default();
    let personal: Vec<Arc<EmoteSet>> = account
        .and_then(|a| inner.user_sets.get(a))
        .into_iter()
        .flatten()
        .filter_map(|id| inner.personal_sets.get(id).cloned())
        // V110-E13 Emotes switched off aren't offered.
        .filter(|s| !inner.sets_off.has(s.provider))
        .collect();
    let all: Vec<Arc<EmoteSet>> = personal
        .into_iter()
        .chain(channel_sets)
        .chain(inner.globals.iter().cloned())
        .collect();
    let provider = |p: Provider| provider_sections(&all, p);
    Ok(EmoteMenu {
        twitch,
        twitch_note: note,
        seventv: provider(Provider::Seventv),
        bttv: provider(Provider::Bttv),
        ffz: provider(Provider::Ffz),
        cyextv: provider(Provider::Cyextv),
    })
}

/// The channel's own emotes, public, cached for a while.
pub(super) async fn channel_emotes(app: &AppHandle, channel_id: &str) -> Option<Arc<ChannelEmotes>> {
    let state = app.state::<Emotes>();
    if let Some((at, c)) = state.lock().channel_twitch.get(channel_id)
        && at.elapsed() < CHANNEL_FRESH
    {
        return Some(c.clone());
    }
    let http = app.state::<Auth>().http.clone();
    let c = Arc::new(gql::channel_emotes(&http, channel_id).await.ok()??);
    state
        .lock()
        .channel_twitch
        .insert(channel_id.to_owned(), (Instant::now(), c.clone()));
    Some(c)
}

fn provider_sections(sets: &[Arc<EmoteSet>], provider: Provider) -> Vec<MenuSection> {
    let mut out: Vec<MenuSection> = Vec::new();
    for (scope, title) in [
        (Scope::Personal, "Personal"),
        (Scope::Channel, "Channel"),
        (Scope::Special, ""),
        (Scope::Global, "Global"),
    ] {
        // V108-C32 Event sets 7TV granted: one section per set, named by the set, in name order.
        if scope == Scope::Special {
            out.extend(event_sections(sets, provider));
            continue;
        }
        // V105-04 Names are unique per section, so one emote under two names is listed twice, once per name.
        let mut seen = HashSet::new();
        let emotes: Vec<Emote> = sets
            .iter()
            .filter(|s| s.provider == provider && s.scope == scope)
            .flat_map(|s| s.emotes.iter())
            .filter(|e| seen.insert(e.name.clone()))
            .map(|e| (**e).clone())
            .collect();
        if !emotes.is_empty() {
            out.push(MenuSection {
                id: format!("{provider:?}-{title}").to_lowercase(),
                title: title.into(),
                avatar: None,
                emotes: open(emotes),
            });
        }
    }
    out
}

/// V108-C32 One section per event set, by name then id so the order never shifts.
fn event_sections(sets: &[Arc<EmoteSet>], provider: Provider) -> Vec<MenuSection> {
    let mut found: Vec<&Arc<EmoteSet>> = sets
        .iter()
        .filter(|s| s.provider == provider && s.scope == Scope::Special && !s.emotes.is_empty())
        .collect();
    found.sort_by(|a, b| {
        let key = |s: &EmoteSet| (s.name.as_deref().unwrap_or("").to_lowercase(), s.id.clone());
        key(a).cmp(&key(b))
    });
    found
        .into_iter()
        .map(|s| {
            let mut seen = HashSet::new();
            let emotes: Vec<Emote> = s
                .emotes
                .iter()
                .filter(|e| seen.insert(e.name.clone()))
                .map(|e| (**e).clone())
                .collect();
            MenuSection {
                id: format!("{provider:?}-special-{}", s.id).to_lowercase(),
                title: s.name.clone().unwrap_or_else(|| "Event set".into()),
                avatar: None,
                emotes: open(emotes),
            }
        })
        .collect()
}

/// Sections in menu order: this channel, other channels A-Z, then Twitch's own kinds.
fn twitch_sections(
    mine: &[TwitchSet],
    channel: Option<&ChannelEmotes>,
    channel_id: &str,
    follows: bool,
) -> Vec<MenuSection> {
    let subbed = owned::subbed_owners(mine);
    let owned: HashSet<&str> = mine
        .iter()
        .flat_map(|s| s.emotes.iter().map(|e| e.id.as_str()))
        .collect();
    // 1.40 Sets without a tier (Helix) take it from the channel's products when known.
    let tier_here: HashMap<&str, u8> = channel
        .into_iter()
        .flat_map(|c| &c.tiers)
        .flat_map(|t| t.emotes.iter().map(move |e| (e.id.as_str(), t.tier)))
        .collect();
    // V119-33 A channel's tier can sit in two sets, and Twitch can leave one out: with the sub, every
    // emote up to its tier is yours.
    let sub_here = mine
        .iter()
        .filter(|s| s.owner.as_ref().is_some_and(|o| o.id == channel_id) && s.emotes.iter().any(|e| e.kind == EmoteKind::Subscription))
        .map(|s| s.tier.or_else(|| s.emotes.iter().filter_map(|e| tier_here.get(e.id.as_str()).copied()).max()).unwrap_or(1))
        .max();
    let mut by_owner: BTreeMap<String, MenuSection> = BTreeMap::new();
    let mut kinds: BTreeMap<u8, MenuSection> = BTreeMap::new();
    let mut here: Option<MenuSection> = None;

    for set in mine {
        for e in set.emotes.iter() {
            let emote = load::twitch_emote(e);
            let tier = (e.kind == EmoteKind::Subscription)
                .then(|| set.tier.or_else(|| tier_here.get(e.id.as_str()).copied()))
                .flatten();
            // V107-F10 Listed by Twitch but not usable here: shown greyed, never completed.
            let why = owned::lock_reason(e.kind, set.owner.as_ref().map(|o| o.id.as_str()), channel_id, &subbed, follows);
            let m = MenuEmote {
                emote,
                locked: why.map(str::to_owned),
                tier,
                kind: Some(e.kind),
            };
            let owner = set.owner.as_ref().filter(|_| {
                matches!(
                    e.kind,
                    EmoteKind::Subscription | EmoteKind::Follower | EmoteKind::Bits | EmoteKind::Other
                )
            });
            match owner {
                Some(o) if o.id == channel_id => {
                    // V119-33 Helix names no owners: this channel's own name is known.
                    let known = channel.map_or(o, |c| &c.owner);
                    let s = here.get_or_insert_with(|| {
                        section(format!("twitch-{}", o.id), &known.name, known.avatar.clone())
                    });
                    push_once(s, m);
                }
                Some(o) if e.kind != EmoteKind::Bits => {
                    let s = by_owner
                        .entry(o.name.to_lowercase())
                        .or_insert_with(|| section(format!("twitch-{}", o.id), &o.name, o.avatar.clone()));
                    push_once(s, m);
                }
                _ => {
                    let (rank, id, title) = kind_section(e.kind);
                    let s = kinds
                        .entry(rank)
                        .or_insert_with(|| section(id.into(), title, None));
                    push_once(s, m);
                }
            }
        }
    }

    // E5 The channel's emotes you don't have yet.
    if let Some(c) = channel {
        let here = here.get_or_insert_with(|| {
            section(
                format!("twitch-{}", c.owner.id),
                &c.owner.name,
                c.owner.avatar.clone(),
            )
        });
        let mut lock = |e: &gql::TwitchEmote, why: String, tier: Option<u8>, kind: EmoteKind| {
            let mine = kind == EmoteKind::Subscription && tier.is_some_and(|t| sub_here.is_some_and(|s| t <= s));
            if !owned.contains(e.id.as_str()) && !here.emotes.iter().any(|m| *m.emote.id == *e.id) {
                here.emotes.push(MenuEmote {
                    emote: load::twitch_emote(e),
                    locked: (!mine).then_some(why),
                    tier,
                    kind: Some(kind),
                });
            }
        };
        for e in &c.follower {
            lock(e, "Follow to use".into(), None, EmoteKind::Follower);
        }
        for t in &c.tiers {
            for e in &t.emotes {
                lock(e, format!("Tier {} sub", t.tier), Some(t.tier), EmoteKind::Subscription);
            }
        }
        for b in &c.bits {
            lock(
                &b.emote,
                format!(
                    "Cheer {} bits here",
                    cyex_core::number::grouped(u64::from(b.bits))
                ),
                None,
                EmoteKind::Bits,
            );
        }
        if here.emotes.is_empty() {
            *here = section(String::new(), "", None);
        }
    }

    let mut out: Vec<MenuSection> = here.into_iter().filter(|s| !s.emotes.is_empty()).collect();
    out.extend(by_owner.into_values());
    out.extend(kinds.into_values());
    out
}

/// V105-04 A section lists each emote once: Twitch can put one emote in two sets.
fn push_once(s: &mut MenuSection, m: MenuEmote) {
    if !s.emotes.iter().any(|x| x.emote.id == m.emote.id && x.emote.name == m.emote.name) {
        s.emotes.push(m);
    }
}

fn section(id: String, title: &str, avatar: Option<String>) -> MenuSection {
    MenuSection {
        id,
        title: title.to_owned(),
        avatar,
        emotes: Vec::new(),
    }
}

/// Order, key and title for Twitch's own kinds of emotes.
fn kind_section(kind: EmoteKind) -> (u8, &'static str, &'static str) {
    match kind {
        EmoteKind::Bits => (0, "twitch-bits", "Bits"),
        EmoteKind::HypeTrain => (1, "twitch-hype", "Hype train"),
        EmoteKind::Points => (2, "twitch-points", "Unlocked with points"),
        EmoteKind::LimitedTime => (3, "twitch-limited", "Limited time"),
        EmoteKind::Prime => (4, "twitch-prime", "Prime"),
        EmoteKind::Turbo => (5, "twitch-turbo", "Turbo"),
        EmoteKind::Global => (7, "twitch-global", "Global"),
        _ => (6, "twitch-other", "Other"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyex_twitch::gql::{EmoteOwner, SubTier, TwitchEmote};

    fn e(id: &str, kind: EmoteKind) -> TwitchEmote {
        TwitchEmote {
            id: id.into(),
            name: format!("e{id}"),
            set_id: "s".into(),
            kind,
            animated: false,
            modifiers: Vec::new(),
        }
    }

    fn owner(id: &str, name: &str) -> Option<EmoteOwner> {
        Some(EmoteOwner {
            id: id.into(),
            login: name.to_lowercase(),
            name: name.into(),
            avatar: None,
        })
    }

    #[test]
    fn v119_33_a_sub_opens_the_whole_tier() {
        let set = |id: &str, tier, emotes: &[&str]| TwitchSet { id: id.into(), owner: owner("7", "Here"), emotes: emotes.iter().map(|x| e(x, EmoteKind::Subscription)).collect::<Vec<_>>().into(), tier };
        let tier = |tier, emotes: &[&str]| SubTier { tier, emotes: emotes.iter().map(|x| e(x, EmoteKind::Subscription)).collect() };
        let channel = ChannelEmotes { owner: owner("7", "Here").unwrap(), tiers: vec![tier(1, &["a", "b"]), tier(2, &["c"]), tier(3, &["d"])], follower: Vec::new(), bits: Vec::new() };
        let locked = |mine: &[TwitchSet]| twitch_sections(mine, Some(&channel), "7", true)[0].emotes.iter().filter(|m| m.locked.is_some()).map(|m| m.emote.id.to_string()).collect::<Vec<_>>();
        assert_eq!(locked(&[set("1", None, &["a"])]), ["c", "d"], "the other half of tier 1 is open too");
        assert_eq!(locked(&[set("2", Some(2), &["c"])]), ["d"]);
        assert_eq!(locked(&[set("h", None, &["a", "c"])]), ["d"], "Helix: every tier in one set");
        assert_eq!(locked(&[]), ["a", "b", "c", "d"], "no sub");
        let elsewhere = TwitchSet { owner: owner("8", "There"), ..set("3", Some(3), &["x"]) };
        assert_eq!(twitch_sections(&[elsewhere], Some(&channel), "7", true)[0].emotes.iter().filter(|m| m.locked.is_some()).count(), 4, "a sub elsewhere opens nothing here");
    }

    #[test]
    fn sections_put_this_channel_first_and_lock_the_rest() {
        let mine = vec![
            TwitchSet {
                id: "0".into(),
                owner: None,
                emotes: vec![e("25", EmoteKind::Global)].into(),
                tier: None,
            },
            TwitchSet {
                id: "2".into(),
                owner: owner("9", "Zed"),
                emotes: vec![e("90", EmoteKind::Subscription)].into(),
                tier: Some(3),
            },
            TwitchSet {
                id: "1".into(),
                owner: owner("7", "Here"),
                emotes: vec![e("70", EmoteKind::Subscription), e("71", EmoteKind::Bits)].into(),
                tier: None,
            },
        ];
        let channel = ChannelEmotes {
            owner: owner("7", "Here").unwrap(),
            tiers: vec![
                SubTier { tier: 2, emotes: vec![e("70", EmoteKind::Subscription)] },
                SubTier { tier: 3, emotes: vec![e("72", EmoteKind::Subscription)] },
            ],
            follower: Vec::new(),
            bits: Vec::new(),
        };
        let s = twitch_sections(&mine, Some(&channel), "7", true);
        let titles: Vec<&str> = s.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Here", "Zed", "Global"]);
        let here: Vec<(&str, Option<&str>, Option<u8>)> = s[0]
            .emotes
            .iter()
            .map(|m| (m.emote.id.as_ref(), m.locked.as_deref(), m.tier))
            .collect();
        // 1.40 "70" has no set tier (Helix): the channel's products give it.
        assert_eq!(
            here,
            [
                ("70", None, Some(2)),
                ("71", None, None),
                ("72", Some("Tier 3 sub"), Some(3))
            ]
        );
        assert_eq!(s[1].emotes[0].tier, Some(3));
    }

    #[test]
    fn aliases_are_listed_once_each() {
        let set = Arc::new(EmoteSet::new(
            "c",
            Provider::Seventv,
            Scope::Channel,
            vec![
                Emote::new(Provider::Seventv, "A", "uncPls"),
                Emote::new(Provider::Seventv, "A", "Oldheaddance"),
                Emote::new(Provider::Seventv, "B", "x"),
                Emote::new(Provider::Seventv, "C", "x"),
            ],
        ));
        let s = provider_sections(&[set], Provider::Seventv);
        assert_eq!(s.len(), 1);
        let got: Vec<(&str, &str)> = s[0]
            .emotes
            .iter()
            .map(|m| (m.emote.id.as_ref(), m.emote.name.as_ref()))
            .collect();
        assert_eq!(got, [("A", "uncPls"), ("A", "Oldheaddance"), ("B", "x")]);
    }

    #[test]
    fn event_sets_have_their_own_sections_below_channel() {
        let mk = |id: &str, name: Option<&str>, scope, emote: &str| {
            let mut s = EmoteSet::new(id, Provider::Seventv, scope, vec![Emote::new(Provider::Seventv, emote, emote)]);
            s.name = name.map(str::to_owned);
            Arc::new(s)
        };
        let sets = [
            mk("g", None, Scope::Global, "gl"),
            mk("e2", Some("Zeta 2025"), Scope::Special, "z"),
            mk("p", None, Scope::Personal, "me"),
            mk("e1", Some("Halloween 2025"), Scope::Special, "h"),
            mk("e3", None, Scope::Special, "n"),
            mk("c", None, Scope::Channel, "ch"),
        ];
        let s = provider_sections(&sets, Provider::Seventv);
        let titles: Vec<&str> = s.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Personal", "Channel", "Event set", "Halloween 2025", "Zeta 2025", "Global"]);
        assert_eq!(s[3].id, "seventv-special-e1");
        // BTTV and FFZ have none.
        assert!(provider_sections(&sets, Provider::Bttv).is_empty());
    }

    #[test]
    fn twitch_repeats_are_listed_once() {
        let set = |id: &str| TwitchSet {
            id: id.into(),
            owner: None,
            emotes: vec![e("25", EmoteKind::Global)].into(),
            tier: None,
        };
        let s = twitch_sections(&[set("0"), set("1")], None, "7", true);
        let global = s.iter().find(|s| s.id == "twitch-global").unwrap();
        assert_eq!(global.emotes.len(), 1);
    }
}
