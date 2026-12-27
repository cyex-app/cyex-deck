//! Twitch emotes (1.40, 1.41, E5): the ones an account can use, a channel's own, and one
//! emote's details for its card. Research: `research/twitch-api.md`, "Emotes, badges".

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use super::{Auth, BATCH_MAX, Response, batch, query, query_raw};
use crate::{Error, Http, Result};

/// Pages of `availableEmoteSetsPaginated`. Accounts with hundreds of subs fit in a few.
const MAX_PAGES: usize = 30;

/// V119-33 Sets asked for at once; smaller pages when Twitch can't answer the big one.
const PAGE_SIZES: [u32; 2] = [350, 50];

const AVAILABLE: &str = "query($channelID: ID!, $size: Int, $cursor: Cursor) { channel(id: $channelID) { self { \
    availableEmoteSetsPaginated(pageLimit: $size, after: $cursor) { \
      edges { cursor node { id emotes { id setID token type assetType subscriptionTier modifiers { code } } \
        owner { id login displayName profileImageURL(width: 28) } } } \
      pageInfo { hasNextPage } } } } }";

const CHANNEL: &str = "query($id: ID!) { user(id: $id) { id login displayName profileImageURL(width: 28) \
    subscriptionProducts { tier emotes { EMOTE } } \
    cheer { badgeTierEmotes(filter: ALL) { EMOTE bitsBadgeTierSummary { threshold } } } \
    channel { localEmoteSets { id emotes { EMOTE } } } } }";

const CARD: &str = "query($id: ID!) { emote(id: $id) { EMOTE subscriptionTier \
    artist { login displayName } owner { id login displayName profileImageURL(width: 28) } \
    bitsBadgeTierSummary { threshold } } }";

const EMOTE_FIELDS: &str = "id token type setID assetType";

/// Where an emote comes from, as the emote menu groups them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum EmoteKind {
    Global,
    Subscription,
    Follower,
    Bits,
    /// Unlocked with channel points.
    Points,
    HypeTrain,
    Prime,
    Turbo,
    LimitedTime,
    TwoFactor,
    Other,
}

impl EmoteKind {
    /// From GQL's `Emote.type` or Helix's `emote_type`, with the set ids twitch.tv
    /// treats specially (FFZ's list).
    pub fn classify(set_id: &str, kind: &str) -> Self {
        match set_id {
            "0" | "33" | "42" => return EmoteKind::Global,
            "457" | "793" => return EmoteKind::Turbo,
            "19151" | "19194" => return EmoteKind::Prime,
            "300238151" => return EmoteKind::Points,
            "300374282" => return EmoteKind::TwoFactor,
            _ => {}
        }
        let k: String = kind
            .chars()
            .filter(|c| *c != '_')
            .collect::<String>()
            .to_ascii_lowercase();
        match k.as_str() {
            "globals" | "smilies" => EmoteKind::Global,
            "subscriptions" => EmoteKind::Subscription,
            "follower" => EmoteKind::Follower,
            "bitsbadgetiers" | "bitstier" => EmoteKind::Bits,
            "channelpoints" => EmoteKind::Points,
            "hypetrain" => EmoteKind::HypeTrain,
            "prime" => EmoteKind::Prime,
            "turbo" => EmoteKind::Turbo,
            "limitedtime" | "megacommerce" => EmoteKind::LimitedTime,
            "twofactor" => EmoteKind::TwoFactor,
            _ => EmoteKind::Other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TwitchEmote {
    pub id: String,
    pub name: String,
    pub set_id: String,
    pub kind: EmoteKind,
    pub animated: bool,
    /// Modified versions unlocked with points (`BW`), used as `<id>_<code>`.
    pub modifiers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EmoteOwner {
    pub id: String,
    pub login: String,
    pub name: String,
    pub avatar: Option<String>,
}

/// One emote set the account can use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmoteSet {
    pub id: String,
    /// The channel, or `None` for Twitch's own sets.
    pub owner: Option<EmoteOwner>,
    /// V114-M26 Shared: an account reads the same sets in every channel it opens, and the app
    /// keeps one copy of each list for all of them (`app/src/emotes/load.rs`).
    pub emotes: Arc<Vec<TwitchEmote>>,
    /// 1.40 A sub set's tier, 1 to 3, from its emotes' `subscriptionTier`.
    pub tier: Option<u8>,
}

/// A channel's own emotes, whether the viewer has them or not (E5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChannelEmotes {
    pub owner: EmoteOwner,
    /// Tier 1 to 3, in order.
    pub tiers: Vec<SubTier>,
    pub follower: Vec<TwitchEmote>,
    pub bits: Vec<BitsEmote>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SubTier {
    /// 1, 2 or 3.
    pub tier: u8,
    pub emotes: Vec<TwitchEmote>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BitsEmote {
    pub emote: TwitchEmote,
    /// Bits cheered in the channel to unlock it.
    pub bits: u32,
}

/// What an emote card shows for a Twitch emote (1.41).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TwitchEmoteInfo {
    pub emote: TwitchEmote,
    /// The channel it belongs to; `None` for Twitch's own.
    pub owner: Option<EmoteOwner>,
    pub tier: Option<u8>,
    pub bits: Option<u32>,
    /// Who drew it, when the channel says.
    pub artist: Option<String>,
    /// 1.41 The artist's login, for the in-app channel link.
    #[serde(skip)]
    pub artist_login: Option<String>,
    /// GQL's own `type` (`TWO_FACTOR`, `SMILIES`, `ARCHIVE`, `MEGA_COMMERCE`, ...) for card labels.
    #[serde(skip)]
    pub raw_type: Option<String>,
}

/// Every emote set the account can use in a channel, the channel's follower emotes
/// included. Needs the account's GQL token.
///
/// V119-33 Twitch can fail on one set of an account ("400: Bad Request" beside the rest of the
/// list): what did come is used, and `whole` says that something may be missing.
pub async fn available_emotes(http: &Http, auth: Auth<'_>, channel_id: &str) -> Result<Available> {
    let mut refused = None;
    for size in PAGE_SIZES {
        match available_in(http, auth, channel_id, size).await {
            // GQL's own errors come with a 200.
            Err(e) if e.status() == Some(200) => {
                eprintln!("emotes: Twitch's list in pages of {size}: {e}");
                refused.get_or_insert(e);
            }
            done => return done,
        }
    }
    Err(refused.unwrap_or_else(|| Error::Refused("no emote list".into())))
}

/// The sets an account can use, and whether Twitch gave all of them without an error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Available {
    pub sets: Vec<EmoteSet>,
    pub whole: bool,
}

/// Who owns these emotes, by emote id; readable signed out. Unknown ones are left out.
pub async fn owners_of(http: &Http, emotes: &[String]) -> HashMap<String, EmoteOwner> {
    const OWNER: &str = "query($id: ID!) { emote(id: $id) { owner { id login displayName profileImageURL(width: 28) } } }";
    let mut out = HashMap::new();
    for ids in emotes.chunks(BATCH_MAX) {
        let ops: Vec<_> = ids.iter().map(|id| (OWNER, json!({ "id": id }))).collect();
        let Ok(answers) = batch(http, Auth::PUBLIC, &ops).await else { break };
        for (id, a) in ids.iter().zip(answers) {
            if let Some(o) = a.ok().and_then(|a| RawOwner::deserialize(&a["emote"]["owner"]).ok()).and_then(|o| real_owner(Some(o))) {
                out.insert(id.clone(), o);
            }
        }
    }
    out
}

async fn available_in(http: &Http, auth: Auth<'_>, channel_id: &str, size: u32) -> Result<Available> {
    let mut out = Available { sets: Vec::new(), whole: true };
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let vars = json!({ "channelID": channel_id, "size": size, "cursor": cursor });
        let Some(page) = set_page(query_raw(http, auth, AVAILABLE, vars).await?)? else { break };
        out.sets.extend(page.sets);
        out.whole &= page.whole;
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    Ok(out)
}

struct SetPage {
    sets: Vec<EmoteSet>,
    whole: bool,
    next: Option<String>,
}

/// One answer: a page (the sets that can be read), `None` without a list, or Twitch's error when
/// it came with no list.
fn set_page(answer: Response<Value>) -> Result<Option<SetPage>> {
    let page = answer.data.as_ref().and_then(|d| d.pointer("/channel/self/availableEmoteSetsPaginated"));
    let edges = page.and_then(|p| p["edges"].as_array());
    if let Some(e) = answer.errors.first() {
        let at: Vec<String> = e.path.iter().map(|p| p.as_str().map_or_else(|| p.to_string(), str::to_owned)).collect();
        eprintln!("emotes: Twitch's list has {} errors, first \"{}\" at {}; {} sets came", answer.errors.len(), e.message, at.join("."), edges.map_or(0, Vec::len));
    }
    let (Some(page), Some(edges)) = (page, edges) else {
        return match answer.errors.into_iter().next() {
            Some(e) => Err(Error::Api { status: 200, message: e.message }),
            None => Ok(None),
        };
    };
    let whole = answer.errors.is_empty();
    let sets = edges.iter().filter_map(|e| RawSet::deserialize(&e["node"]).ok()).map(EmoteSet::from).collect();
    let more = page["pageInfo"]["hasNextPage"].as_bool() == Some(true);
    let next = edges.iter().rev().find_map(|e| e["cursor"].as_str()).filter(|_| more).map(str::to_owned);
    Ok(Some(SetPage { sets, whole, next }))
}

/// A channel's sub, follower and bits emotes, readable signed out. `None` if the
/// channel doesn't exist.
pub async fn channel_emotes(http: &Http, channel_id: &str) -> Result<Option<ChannelEmotes>> {
    let q = CHANNEL.replace("EMOTE", EMOTE_FIELDS);
    let data: RawChannelData = query(http, Auth::PUBLIC, &q, json!({ "id": channel_id })).await?;
    Ok(data.user.map(ChannelEmotes::from))
}

/// One emote's details, readable signed out. `None` if Twitch doesn't know it.
pub async fn emote_info(http: &Http, id: &str) -> Result<Option<TwitchEmoteInfo>> {
    let q = CARD.replace("EMOTE", EMOTE_FIELDS);
    let data: RawCardData = query(http, Auth::PUBLIC, &q, json!({ "id": id })).await?;
    Ok(data.emote.map(TwitchEmoteInfo::from))
}

// Raw shapes.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawEmote {
    id: String,
    token: String,
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(rename = "setID", default)]
    set_id: Option<String>,
    #[serde(default)]
    asset_type: Option<String>,
    #[serde(default)]
    modifiers: Option<Vec<RawModifier>>,
    /// 1.40 `TIER_2`; only asked for in the account's own sets.
    #[serde(default)]
    subscription_tier: Option<String>,
}

/// `TIER_2` (or a product's `2000`) as 2.
fn tier_of(t: Option<&str>) -> Option<u8> {
    let t = t?;
    match t.strip_prefix("TIER_") {
        Some(n) => n.parse().ok().filter(|t| (1..=3).contains(t)),
        None => match t {
            "1000" => Some(1),
            "2000" => Some(2),
            "3000" => Some(3),
            _ => None,
        },
    }
}

#[derive(Deserialize)]
struct RawModifier {
    code: String,
}

impl From<RawEmote> for TwitchEmote {
    fn from(e: RawEmote) -> Self {
        let set_id = e.set_id.unwrap_or_default();
        Self {
            kind: EmoteKind::classify(&set_id, e.kind.as_deref().unwrap_or("")),
            id: e.id,
            name: e.token,
            set_id,
            animated: e.asset_type.as_deref() == Some("ANIMATED"),
            modifiers: e
                .modifiers
                .unwrap_or_default()
                .into_iter()
                .map(|m| m.code)
                .collect(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOwner {
    id: String,
    login: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(rename = "profileImageURL", default)]
    profile_image_url: Option<String>,
}

impl From<RawOwner> for EmoteOwner {
    fn from(o: RawOwner) -> Self {
        Self {
            id: o.id,
            name: o.display_name.unwrap_or_else(|| o.login.clone()),
            login: o.login,
            avatar: o.profile_image_url,
        }
    }
}

/// Twitch's test account owns some of its own sets (2FA, promotions).
fn real_owner(o: Option<RawOwner>) -> Option<EmoteOwner> {
    o.filter(|o| o.id != "139075904").map(EmoteOwner::from)
}

#[derive(Deserialize)]
struct RawSet {
    id: String,
    #[serde(default, deserialize_with = "super::nullable")]
    emotes: Vec<Option<RawEmote>>,
    owner: Option<RawOwner>,
}

impl From<RawSet> for EmoteSet {
    fn from(s: RawSet) -> Self {
        let tier = s
            .emotes
            .iter()
            .flatten()
            .find_map(|e| tier_of(e.subscription_tier.as_deref()));
        Self {
            tier,
            emotes: s
                .emotes
                .into_iter()
                .flatten()
                .map(|e| {
                    let mut e = TwitchEmote::from(e);
                    if e.set_id.is_empty() {
                        e.set_id.clone_from(&s.id);
                        e.kind = EmoteKind::classify(&s.id, "");
                    }
                    e
                })
                .collect::<Vec<_>>()
                .into(),
            owner: real_owner(s.owner),
            id: s.id,
        }
    }
}

#[derive(Deserialize)]
struct RawChannelData {
    user: Option<RawChannelUser>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawChannelUser {
    #[serde(flatten)]
    owner: RawOwner,
    #[serde(default)]
    subscription_products: Option<Vec<Option<RawProduct>>>,
    cheer: Option<RawCheer>,
    channel: Option<RawLocal>,
}

#[derive(Deserialize)]
struct RawProduct {
    tier: String,
    #[serde(default)]
    emotes: Vec<Option<RawEmote>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCheer {
    #[serde(default)]
    badge_tier_emotes: Vec<Option<RawBitsEmote>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawBitsEmote {
    #[serde(flatten)]
    emote: RawEmote,
    bits_badge_tier_summary: Option<RawThreshold>,
}

#[derive(Deserialize)]
struct RawThreshold {
    threshold: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLocal {
    #[serde(default)]
    local_emote_sets: Option<Vec<Option<RawSet>>>,
}

impl From<RawChannelUser> for ChannelEmotes {
    fn from(u: RawChannelUser) -> Self {
        let mut tiers: Vec<SubTier> = Vec::new();
        for p in u.subscription_products.unwrap_or_default().into_iter().flatten() {
            let tier = match p.tier.as_str() {
                "1000" => 1,
                "2000" => 2,
                "3000" => 3,
                _ => continue,
            };
            let emotes: Vec<TwitchEmote> = p.emotes.into_iter().flatten().map(TwitchEmote::from).collect();
            match tiers.iter_mut().find(|t| t.tier == tier) {
                Some(t) => t.emotes.extend(emotes),
                None => tiers.push(SubTier { tier, emotes }),
            }
        }
        tiers.sort_by_key(|t| t.tier);
        let follower = u
            .channel
            .and_then(|c| c.local_emote_sets)
            .unwrap_or_default()
            .into_iter()
            .flatten()
            .flat_map(|s| std::sync::Arc::unwrap_or_clone(EmoteSet::from(s).emotes))
            .map(|mut e| {
                e.kind = EmoteKind::Follower;
                e
            })
            .collect();
        let mut bits: Vec<BitsEmote> = u
            .cheer
            .map(|c| c.badge_tier_emotes)
            .unwrap_or_default()
            .into_iter()
            .flatten()
            .map(|b| BitsEmote {
                bits: b.bits_badge_tier_summary.map_or(0, |t| t.threshold),
                emote: TwitchEmote {
                    kind: EmoteKind::Bits,
                    ..TwitchEmote::from(b.emote)
                },
            })
            .collect();
        bits.sort_by_key(|b| b.bits);
        Self {
            owner: u.owner.into(),
            tiers,
            follower,
            bits,
        }
    }
}

#[derive(Deserialize)]
struct RawCardData {
    emote: Option<RawCard>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCard {
    #[serde(flatten)]
    emote: RawEmote,
    subscription_tier: Option<String>,
    artist: Option<RawArtist>,
    owner: Option<RawOwner>,
    bits_badge_tier_summary: Option<RawThreshold>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawArtist {
    #[serde(default)]
    login: Option<String>,
    display_name: String,
}

impl From<RawCard> for TwitchEmoteInfo {
    fn from(c: RawCard) -> Self {
        Self {
            raw_type: c.emote.kind.clone(),
            emote: c.emote.into(),
            owner: real_owner(c.owner),
            tier: tier_of(c.subscription_tier.as_deref()),
            bits: c.bits_badge_tier_summary.map(|t| t.threshold),
            artist_login: c.artist.as_ref().and_then(|a| a.login.clone()),
            artist: c.artist.map(|a| a.display_name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_follow_set_ids_first() {
        assert_eq!(EmoteKind::classify("42", "SUBSCRIPTIONS"), EmoteKind::Global);
        assert_eq!(
            EmoteKind::classify("19503", "SUBSCRIPTIONS"),
            EmoteKind::Subscription
        );
        assert_eq!(EmoteKind::classify("1", "BITS_BADGE_TIERS"), EmoteKind::Bits);
        assert_eq!(EmoteKind::classify("1", "bitstier"), EmoteKind::Bits);
        assert_eq!(EmoteKind::classify("1", "hypetrain"), EmoteKind::HypeTrain);
        assert_eq!(EmoteKind::classify("1", "NEW_THING"), EmoteKind::Other);
    }

    #[test]
    fn channel_emotes_parse() {
        let data: RawChannelData =
            serde_json::from_str(include_str!("../../tests/fixtures/channel_emotes.json"))
                .map(|d: serde_json::Value| serde_json::from_value(d["data"].clone()).unwrap())
                .unwrap();
        let c = ChannelEmotes::from(data.user.unwrap());
        assert_eq!(c.owner.login, "xqc");
        assert_eq!(c.tiers.iter().map(|t| t.tier).collect::<Vec<_>>(), [1, 2, 3]);
        let t1 = &c.tiers[0].emotes;
        assert!(
            t1.iter()
                .any(|e| e.name == "xqcSlam" && e.animated && e.set_id == "359369083")
        );
        assert!(c.follower.iter().all(|e| e.kind == EmoteKind::Follower));
        assert!(!c.follower.is_empty());
    }

    #[test]
    fn card_parses() {
        let v: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/emote_card.json")).unwrap();
        let data: RawCardData = serde_json::from_value(v["data"].clone()).unwrap();
        let info = TwitchEmoteInfo::from(data.emote.unwrap());
        assert_eq!(info.emote.name, "xqcSlam");
        assert_eq!(info.tier, Some(1));
        assert_eq!(info.raw_type.as_deref(), Some("SUBSCRIPTIONS"));
        assert_eq!(info.owner.unwrap().login, "xqc");
        assert!(info.emote.animated);
    }

    #[test]
    fn card_tier_2_and_plain_forms() {
        let raw = |t: &str| {
            format!(
                r#"{{"id":"1","token":"x","type":"SUBSCRIPTIONS","setID":"9","subscriptionTier":{t},
                "artist":null,"owner":null,"bitsBadgeTierSummary":null}}"#
            )
        };
        let tier = |t: &str| TwitchEmoteInfo::from(serde_json::from_str::<RawCard>(&raw(t)).unwrap()).tier;
        assert_eq!(tier("\"TIER_2\""), Some(2));
        assert_eq!(tier("\"2000\""), Some(2));
        assert_eq!(tier("null"), None);
        assert_eq!(tier("\"TIER_9\""), None);
    }

    #[test]
    fn card_artist_has_login() {
        let raw = r#"{"id":"1","token":"x","type":"SUBSCRIPTIONS","setID":"9","subscriptionTier":"TIER_3",
            "artist":{"login":"drawer","displayName":"Drawer"},"owner":null,"bitsBadgeTierSummary":null}"#;
        let info = TwitchEmoteInfo::from(serde_json::from_str::<RawCard>(raw).unwrap());
        assert_eq!(info.tier, Some(3));
        assert_eq!(info.artist.as_deref(), Some("Drawer"));
        assert_eq!(info.artist_login.as_deref(), Some("drawer"));
    }

    fn answer(data: &str, errors: &str) -> Response<Value> {
        serde_json::from_str(&format!(r#"{{"data":{data},"errors":{errors}}}"#)).unwrap()
    }

    #[test]
    fn v119_33_one_failing_set_leaves_the_others() {
        let bad = r#"[{"message":"400: Bad Request","path":["channel","self","availableEmoteSetsPaginated","edges",1,"node","owner"]}]"#;
        let raw = r#"{"channel":{"self":{"availableEmoteSetsPaginated":{"edges":[
            {"cursor":"c1","node":{"id":"7","owner":{"id":"8","login":"a","displayName":"A"},"emotes":[{"id":"1","setID":"7","token":"aHi","type":"SUBSCRIPTIONS"},null]}},
            {"cursor":"c2","node":{"id":"9","owner":null,"emotes":null}},
            null,
            {"cursor":"c3","node":null},
            {"cursor":"c4","node":{"id":"10","owner":{"id":"11","login":"b","displayName":null},"emotes":[{"id":"2","setID":"10","token":"bHi","type":"SUBSCRIPTIONS"}]}}
          ],"pageInfo":{"hasNextPage":true}}}}}"#;
        let page = set_page(answer(raw, bad)).unwrap().unwrap();
        assert_eq!(page.sets.iter().map(|s| (s.id.as_str(), s.emotes.len())).collect::<Vec<_>>(), [("7", 1), ("9", 0), ("10", 1)]);
        assert_eq!(page.sets[2].owner.as_ref().unwrap().name, "b", "the login stands in");
        assert_eq!((page.next.as_deref(), page.whole), (Some("c4"), false));
    }

    #[test]
    fn v119_33_no_list_gives_twitchs_error() {
        let bad = r#"[{"message":"400: Bad Request","path":["channel","self","availableEmoteSetsPaginated"]}]"#;
        for data in ["null", r#"{"channel":{"self":{"availableEmoteSetsPaginated":null}}}"#] {
            let e = set_page(answer(data, bad)).err().unwrap();
            assert_eq!((e.status(), e.to_string().as_str()), (Some(200), "Twitch said: 400: Bad Request (200)"));
        }
        assert!(set_page(answer(r#"{"channel":{"self":null}}"#, "[]")).unwrap().is_none(), "signed out");
    }

    #[test]
    fn available_sets_parse() {
        let raw = r#"{"channel":{"self":{"availableEmoteSetsPaginated":{"edges":[
            {"cursor":"c1","node":{"id":"0","owner":null,"emotes":[{"id":"25","setID":"0","token":"Kappa","type":"GLOBALS","assetType":"STATIC","modifiers":null}]}},
            {"cursor":"c2","node":{"id":"19503","owner":{"id":"71092938","login":"xqc","displayName":"xQc","profileImageURL":"a"},
              "emotes":[{"id":"305535174","setID":"19503","token":"xqcOmega","type":"SUBSCRIPTIONS","assetType":"STATIC","subscriptionTier":"TIER_2","modifiers":[{"code":"BW"}]}]}},
            {"cursor":"c3","node":{"id":"300374282","owner":{"id":"139075904","login":"qa_tw_partner","displayName":"q","profileImageURL":null},"emotes":[]}}
          ],"pageInfo":{"hasNextPage":false}}}}}"#;
        let page = set_page(answer(raw, "[]")).unwrap().unwrap();
        assert_eq!((page.next, page.whole), (None, true));
        let sets = page.sets;
        assert_eq!(sets[0].emotes[0].kind, EmoteKind::Global);
        assert_eq!(sets[1].owner.as_ref().unwrap().name, "xQc");
        assert_eq!(sets[1].emotes[0].modifiers, ["BW"]);
        assert!(sets[2].owner.is_none());
        assert_eq!(sets[0].tier, None);
        assert_eq!(sets[1].tier, Some(2));
        assert_eq!(tier_of(Some("TIER_9")), None);
    }
    /// fa-1 GQL answers `subscriptionTier: null` for animated tier 2 and 3 emotes (cohhHyper); only the
    /// channel's products place them.
    #[test]
    fn animated_tier_3_is_only_in_products() {
        let card = r#"{"id":"emotesv2_ee","token":"cohhHyper","type":"SUBSCRIPTIONS","setID":"359141473","assetType":"ANIMATED",
            "subscriptionTier":null,"artist":null,"owner":{"id":"7","login":"cohhcarnage","displayName":"CohhCarnage"},
            "bitsBadgeTierSummary":null}"#;
        let info = TwitchEmoteInfo::from(serde_json::from_str::<RawCard>(card).unwrap());
        assert_eq!(info.tier, None);
        assert!(info.emote.animated);
        let user = r#"{"id":"7","login":"cohhcarnage","displayName":"CohhCarnage","subscriptionProducts":[
            {"tier":"1000","emotes":[{"id":"a","token":"cohhJam","type":"SUBSCRIPTIONS","setID":"1","assetType":"ANIMATED"}]},
            {"tier":"3000","emotes":[{"id":"emotesv2_ee","token":"cohhHyper","type":"SUBSCRIPTIONS","setID":"359141473","assetType":"ANIMATED"}]}],
            "cheer":null,"channel":null}"#;
        let c = ChannelEmotes::from(serde_json::from_str::<RawChannelUser>(user).unwrap());
        let tier = c.tiers.iter().find(|t| t.emotes.iter().any(|e| e.id == info.emote.id));
        assert_eq!(tier.map(|t| t.tier), Some(3));
    }

}
