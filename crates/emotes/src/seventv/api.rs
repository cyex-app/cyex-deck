//! 7TV over HTTP: emote sets through v4 GQL (a tenth of v3's size, research/providers.md),
//! presences (D21) and animated avatars (C23).

use std::collections::HashMap;

use cyex_chat::model::Provider;
use cyex_twitch::pace::{Lane, Opts, Service};
use cyex_twitch::{Error, Http, Result};
use serde::Deserialize;
use serde_json::{Value, json};

use super::account::query;
use super::account::wearing::{Worn, read_worn};
use crate::model::{Emote, EmoteSet, Scope, word, word_of};

const GQL: &str = "https://api.7tv.app/v4/gql";
#[cfg(feature = "mocks")]
static BASE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
/// V106-31/32 Test runs with `CYEX_7TV_SETS=mock`: emote reads go to the local mock too.
#[cfg(feature = "mocks")]
pub fn use_mock(base: &str) {
    let _ = BASE.set(format!("{}/v4/gql", base.trim_end_matches('/')));
    let _ = V3_BASE.set(format!("{}/v3", base.trim_end_matches('/')));
}
fn gql_url() -> &'static str {
    #[cfg(feature = "mocks")]
    if let Some(b) = BASE.get() {
        return b;
    }
    GQL
}
const V3: &str = "https://7tv.io/v3";
/// Test hygiene: with the mock set, the v3 calls (presences, event-api bridge) go to it too.
#[cfg(feature = "mocks")]
static V3_BASE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
fn v3_url() -> &'static str {
    #[cfg(feature = "mocks")]
    if let Some(b) = V3_BASE.get() {
        return b;
    }
    V3
}

const ITEM: &str = "items { id alias addedAt addedById flags { zeroWidth } \
    emote { defaultName aspectRatio ownerId \
    flags { animated publicListed approvedPersonal deniedPersonal private nsfw } } }";

/// Emote sets past this many aren't asked for in one go (Twitch's limit is 50).
pub const MAX_BATCH: usize = 50;

/// A channel's 7TV account.
#[derive(Debug, PartialEq)]
pub struct Channel {
    /// 7TV user id, for live updates of which set is active.
    pub user_id: String,
    pub set: Option<EmoteSet>,
}

/// `None` when the channel has no 7TV account. E2 Paced: `lane` puts the tab on screen first.
/// S2 In the background it fails fast; the emote retry queue asks again.
pub async fn channel(http: &Http, twitch_id: &str, lane: Lane) -> Result<Option<Channel>> {
    parse_channel(&channel_raw(http, twitch_id, lane).await?).map_err(Error::Decode)
}

/// V111-14 [`channel`]'s answer as 7TV sent it, for the app's disk copy; [`parse_channel`] reads it.
pub async fn channel_raw(http: &Http, twitch_id: &str, lane: Lane) -> Result<Value> {
    let q = format!(
        "query($id: String!) {{ users {{ userByConnection(platform: TWITCH, platformId: $id) {{ id          style {{ activeEmoteSet {{ id name emotes {{ {ITEM} }} }} }} }} }} }}"
    );
    let opts = Opts {
        lane,
        quick: true,
        ..Opts::default()
    };
    paced(http, opts, &q, json!({ "id": twitch_id })).await
}

/// V111-14 A [`channel_raw`] answer; `None` when the channel has no 7TV account.
pub fn parse_channel(v: &Value) -> serde_json::Result<Option<Channel>> {
    let data = Data::<RawUsers>::deserialize(v)?;
    Ok(data.data.users.user_by_connection.map(|u| Channel {
        user_id: u.id,
        set: u
            .style
            .and_then(|s| s.active_emote_set)
            .map(|s| s.into_set(Scope::Channel)),
    }))
}

pub async fn global(http: &Http) -> Result<EmoteSet> {
    parse_global(&global_raw(http).await?).map_err(Error::Decode)
}

/// V111-14 [`global`]'s answer as 7TV sent it; [`parse_global`] reads it.
pub async fn global_raw(http: &Http) -> Result<Value> {
    let q = format!("query {{ emoteSets {{ global {{ id name emotes {{ {ITEM} }} }} }} }}");
    paced(http, Lane::Front, &q, json!({})).await
}

pub fn parse_global(v: &Value) -> serde_json::Result<EmoteSet> {
    Ok(Data::<RawGlobal>::deserialize(v)?.data.emote_sets.global.into_set(Scope::Global))
}

/// Sets by id, e.g. personal ones (C9). At most [`MAX_BATCH`]. B8 Paced.
pub async fn sets(http: &Http, ids: &[String], lane: Lane) -> Result<Vec<EmoteSet>> {
    parse_sets(&sets_raw(http, ids, lane).await?).map_err(Error::Decode)
}

/// V111-14 [`sets`]' answer as 7TV sent it; [`parse_sets`] reads it.
pub async fn sets_raw(http: &Http, ids: &[String], lane: Lane) -> Result<Value> {
    let q = format!(
        "query($ids: [Id!]!) {{ emoteSets {{ emoteSets(ids: $ids) {{ id name kind emotes {{ {ITEM} }} }} }} }}"
    );
    let ids = &ids[..ids.len().min(MAX_BATCH)];
    paced(http, lane, &q, json!({ "ids": ids })).await
}

pub fn parse_sets(v: &Value) -> serde_json::Result<Vec<EmoteSet>> {
    Ok(Data::<RawSets>::deserialize(v)?
        .data
        .emote_sets
        .emote_sets
        .into_iter()
        .map(|s| {
            let scope = scope_of(s.kind.as_deref());
            s.into_set(scope)
        })
        .collect())
}

/// V108-C32 What a set is for, by 7TV's kind: only PERSONAL is a user's personal set;
/// SPECIAL ones are event sets 7TV granted (an entitlement).
pub fn scope_of(kind: Option<&str>) -> Scope {
    match kind {
        Some("PERSONAL") => Scope::Personal,
        Some("SPECIAL") => Scope::Special,
        Some("GLOBAL") => Scope::Global,
        _ => Scope::Channel,
    }
}

/// The account's 7TV user id, if it has one (D21: presences go out under it). B8 Paced.
pub async fn user_id(http: &Http, twitch_id: &str, lane: Lane) -> Result<Option<String>> {
    let q = "query($id: String!) { users { userByConnection(platform: TWITCH, platformId: $id) { id } } }";
    let data: Data<RawUsers> = paced(http, lane, q, json!({ "id": twitch_id })).await?;
    Ok(data.data.users.user_by_connection.map(|u| u.id))
}

/// V118-93 What these Twitch users wear and which sets are theirs in every chat, in one paced read (at
/// most [`MAX_WORN`]). No token.
///
/// [`MAX_WORN`]: super::account::query::MAX_WORN
pub async fn worn(http: &Http, twitch_ids: &[String], lane: Lane) -> Result<Vec<(String, Worn)>> {
    let ids = &twitch_ids[..twitch_ids.len().min(query::MAX_WORN)];
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let vars: serde_json::Map<String, Value> =
        ids.iter().enumerate().map(|(i, id)| (format!("t{i}"), Value::from(id.as_str()))).collect();
    let opts = Opts { lane, quick: true, ..Opts::default() };
    let answer: Value = paced(http, opts, &query::worn(ids.len()), Value::Object(vars)).await?;
    Ok(read_worn(ids, &answer))
}

/// Display names of 7TV users by id, for "added by" on emote cards. B8 Paced.
pub async fn user_names(http: &Http, ids: &[String], lane: Lane) -> Result<HashMap<String, String>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let fields: String = ids
        .iter()
        .take(20)
        .enumerate()
        .filter(|(_, id)| id.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(|(i, id)| format!("u{i}: user(id: \"{id}\") {{ id mainConnection {{ platformDisplayName }} }} "))
        .collect();
    // V107-N9d No id left: `users { }` isn't a query, and 7TV would answer an error.
    if fields.is_empty() {
        return Ok(HashMap::new());
    }
    let q = format!("query {{ users {{ {fields}}} }}");
    let data: Data<HashMap<String, HashMap<String, Option<RawNamed>>>> = paced(http, lane, &q, json!({})).await?;
    Ok(data
        .data
        .into_values()
        .flat_map(HashMap::into_values)
        .flatten()
        .filter_map(|u| Some((u.id, u.main_connection?.platform_display_name)))
        .collect())
}

/// 1.41 An emote by id, for its card: owner name and id, and its own flags (for an
/// emote no loaded set has). `None` when 7TV doesn't know it. B8 Paced.
pub async fn emote(http: &Http, emote_id: &str, lane: Lane) -> Result<Option<Emote>> {
    let q = "query($id: Id!) { emotes { emote(id: $id) { defaultName ownerId \
        flags { animated publicListed approvedPersonal deniedPersonal private nsfw } \
        owner { mainConnection { platformDisplayName } } } } }";
    let v: Value = paced::<Value>(http, lane, q, json!({ "id": emote_id })).await?;
    Ok(card_emote(emote_id, &v))
}

fn card_emote(id: &str, v: &Value) -> Option<Emote> {
    let raw = v.pointer("/data/emotes/emote")?;
    let e: RawEmote = serde_json::from_value(raw.clone()).ok()?;
    let mut out = Emote::new(Provider::Seventv, id, e.default_name);
    e.flags.apply(&mut out);
    out.owner_id = word_of(e.owner_id);
    out.owner = raw
        .pointer("/owner/mainConnection/platformDisplayName")
        .and_then(Value::as_str)
        .map(word);
    Some(out)
}

/// D21 V106-08 The presence body, as the 7TV extension sends it (`worker.http.ts:236-245`):
/// `passive` only on joining, never a session id (7TV ignores both, `users.rs:471`).
pub fn presence_body(channel_id: &str, passive: bool) -> Value {
    let mut body = json!({ "kind": 1, "data": { "platform": "TWITCH", "id": channel_id } });
    if passive {
        body["passive"] = json!(true);
    }
    body
}

/// D21 Tells 7TV that this user is in a channel, so others see their cosmetics. No auth.
pub async fn post_presence(http: &Http, seventv_user: &str, channel_id: &str, passive: bool) -> Result<()> {
    let body = presence_body(channel_id, passive);
    let _: Value = http
        .post_json(&format!("{}/users/{seventv_user}/presences", v3_url()), &body)
        .await?;
    Ok(())
}

/// C23 Custom 7TV profile pictures by Twitch login (lowercase). Users without one are
/// left out.
pub async fn avatars(http: &Http, logins: &[String]) -> Result<HashMap<String, Avatar>> {
    let ids: Vec<String> = logins.iter().map(|l| format!("username:{l}")).collect();
    let items: Vec<RawBridgeItem> = http
        .post_json(&format!("{}/bridge/event-api", v3_url()), &json!({ "identifiers": ids }))
        .await?;
    Ok(items.into_iter().filter_map(RawBridgeItem::avatar).collect())
}

/// Picture URLs at 2x scale (fits a 56 px card).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Avatar {
    pub url: String,
    /// Still frame for E2; the same URL when it doesn't move.
    pub still: String,
}

/// E2 Emote sets for many tabs at once: few in flight, retried on 429 and 5xx. B8 Every
/// GQL read goes through here; presences and writes don't.
async fn paced<T: serde::de::DeserializeOwned>(
    http: &Http,
    opts: impl Into<Opts>,
    query: &str,
    variables: Value,
) -> Result<T> {
    let body = json!({ "query": query, "variables": variables });
    http.post_json_paced(Service::SevenTv, opts, gql_url(), &body).await
}

#[derive(Deserialize)]
struct Data<T> {
    data: T,
}

#[derive(Deserialize)]
struct RawUsers {
    users: RawUserByConnection,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawUserByConnection {
    user_by_connection: Option<RawUser>,
}

#[derive(Deserialize)]
struct RawUser {
    id: String,
    style: Option<RawStyle>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawStyle {
    active_emote_set: Option<RawSet>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGlobal {
    emote_sets: RawGlobalSets,
}

#[derive(Deserialize)]
struct RawGlobalSets {
    global: RawSet,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSets {
    emote_sets: RawSetList,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSetList {
    emote_sets: Vec<RawSet>,
}

#[derive(Deserialize)]
pub(crate) struct RawSet {
    id: String,
    #[serde(default)]
    name: Option<String>,
    kind: Option<String>,
    emotes: RawItems,
}

#[derive(Deserialize)]
struct RawItems {
    #[serde(default)]
    items: Vec<RawItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawItem {
    id: String,
    alias: String,
    added_at: Option<String>,
    added_by_id: Option<String>,
    flags: RawItemFlags,
    emote: Option<RawEmote>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawItemFlags {
    #[serde(default)]
    zero_width: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEmote {
    default_name: String,
    aspect_ratio: Option<f64>,
    #[serde(default)]
    owner_id: Option<String>,
    flags: RawEmoteFlags,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEmoteFlags {
    #[serde(default)]
    animated: bool,
    #[serde(default = "yes")]
    public_listed: bool,
    /// `None` (a mock without it) lets personal sets keep the emote.
    #[serde(default)]
    approved_personal: Option<bool>,
    #[serde(default)]
    denied_personal: bool,
    #[serde(default)]
    private: bool,
    #[serde(default)]
    nsfw: bool,
}

impl RawEmoteFlags {
    fn apply(&self, e: &mut Emote) {
        e.unlisted = !self.public_listed;
        e.private = self.private;
        e.animated = self.animated;
        e.nsfw = self.nsfw;
        e.approved_personal = self.approved_personal == Some(true);
        e.denied_personal = self.denied_personal;
    }
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawNamed {
    id: String,
    main_connection: Option<RawConnection>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawConnection {
    platform_display_name: String,
}

impl RawSet {
    fn into_set(self, scope: Scope) -> EmoteSet {
        let personal = scope == Scope::Personal;
        let emotes = self
            .emotes
            .items
            .into_iter()
            .filter_map(|i| {
                let e = i.emote?;
                // C9 Personal sets only lend emotes 7TV approved for that.
                if personal && e.flags.approved_personal == Some(false) {
                    return None;
                }
                let mut emote = Emote::new(Provider::Seventv, i.id, i.alias);
                emote.original = (*e.default_name != *emote.name).then(|| word(&e.default_name));
                emote.zero_width = i.flags.zero_width;
                e.flags.apply(&mut emote);
                emote.owner_id = word_of(e.owner_id);
                emote.size = e.aspect_ratio.map(box_1x);
                emote.added_at = i.added_at.map(Into::into);
                emote.added_by = word_of(i.added_by_id);
                Some(emote)
            })
            .collect();
        let mut set = EmoteSet::new(self.id, Provider::Seventv, scope, emotes);
        set.name = self.name.filter(|n| !n.is_empty());
        set
    }
}

/// 7TV's 1x pictures are 32 px tall and at most 96 wide.
pub(crate) fn box_1x(aspect: f64) -> (u16, u16) {
    if !(aspect.is_finite() && aspect > 0.0) {
        return (32, 32);
    }
    let w = (32.0 * aspect).round();
    if w <= 96.0 {
        (w.max(1.0) as u16, 32)
    } else {
        (96, (96.0 / aspect).round().max(1.0) as u16)
    }
}

#[derive(Deserialize)]
struct RawBridgeItem {
    body: Option<RawBridgeBody>,
}

#[derive(Deserialize)]
struct RawBridgeBody {
    object: Option<RawBridgeObject>,
}

#[derive(Deserialize)]
struct RawBridgeObject {
    kind: String,
    data: Option<RawAvatarData>,
}

#[derive(Deserialize)]
struct RawAvatarData {
    user: Option<RawAvatarUser>,
    host: Option<super::events::RawHost>,
}

#[derive(Deserialize)]
struct RawAvatarUser {
    username: Option<String>,
}

impl RawBridgeItem {
    fn avatar(self) -> Option<(String, Avatar)> {
        let obj = self.body?.object?;
        if obj.kind != "AVATAR" {
            return None;
        }
        let data = obj.data?;
        let login = data.user?.username?.to_lowercase();
        let host = data.host?;
        let (url, still) = host.pick("2x")?;
        Some((login, Avatar { url, still }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// V107-N9d Only ids that can't break the query go out; none left asks nothing.
    #[tokio::test]
    async fn names_without_a_usable_id_ask_nothing() {
        let http = Http::with_proxy("http://127.0.0.1:1").unwrap();
        let got = user_names(&http, &["a\"b".into(), "x y".into()], Lane::Front).await.unwrap();
        assert!(got.is_empty());
    }

    #[test]
    fn presence_body_is_kind_and_data() {
        assert_eq!(
            presence_body("123", false),
            json!({ "kind": 1, "data": { "platform": "TWITCH", "id": "123" } })
        );
    }

    #[test]
    fn joining_adds_only_passive() {
        assert_eq!(
            presence_body("123", true),
            json!({ "kind": 1, "passive": true, "data": { "platform": "TWITCH", "id": "123" } })
        );
    }

    #[test]
    fn presence_never_has_a_session_id() {
        for passive in [false, true] {
            assert!(presence_body("1", passive).get("session_id").is_none());
        }
    }

    fn fixture<T: serde::de::DeserializeOwned>(name: &str) -> T {
        let path = format!("{}/tests/fixtures/7tv/{name}", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// V111-14 A kept answer reads back the same as the live one; a stranger answer is an error.
    #[test]
    fn v111_14_raw_answers_parse_again() {
        let v: Value = fixture("v4_channel_emote_set.json");
        let ch = parse_channel(&v).unwrap().unwrap();
        assert!(ch.set.unwrap().get("GAMBA").is_some());
        let none: Value = fixture("v4_channel_emote_set_no_account.json");
        assert_eq!(parse_channel(&none).unwrap(), None);
        assert!(parse_channel(&json!({ "nope": 1 })).is_err());
        let batch: Value = fixture("v4_emote_sets_batch.json");
        assert!(!parse_sets(&batch).unwrap().is_empty());
    }

    #[test]
    fn channel_set_maps_flags() {
        let d: Data<RawUsers> = fixture("v4_channel_emote_set.json");
        let u = d.data.users.user_by_connection.unwrap();
        let set = u
            .style
            .unwrap()
            .active_emote_set
            .unwrap()
            .into_set(Scope::Channel);
        let get = |n: &str| set.get(n).unwrap().clone();
        assert!(get("notL").zero_width);
        assert!(get("AlienRave").unlisted);
        assert!(get("GAMBA").animated);
        assert_eq!(get("GAMBA").size, Some((39, 32)));
        assert_eq!(get("reeferSad").original.as_deref(), Some("TriSad"));
        assert_eq!(
            get("notL").added_by.as_deref(),
            Some("01F7MSXWXR0001THV7TZX9W4ZK")
        );
    }

    #[test]
    fn private_and_owner_are_read() {
        let raw: RawSet = serde_json::from_str(
            r#"{"id":"S","emotes":{"items":[{"id":"E1","alias":"a","flags":{},
            "emote":{"defaultName":"a","ownerId":"U1","flags":{"private":true}}}]}}"#,
        )
        .unwrap();
        let set = raw.into_set(Scope::Channel);
        let e = set.get("a").unwrap();
        assert!(e.private);
        assert_eq!(e.owner_id.as_deref(), Some("U1"));
    }

    #[test]
    fn card_flags_are_read() {
        let raw: RawSet = serde_json::from_str(
            r#"{"id":"S","emotes":{"items":[{"id":"E1","alias":"a","flags":{},
            "emote":{"defaultName":"a","flags":{"nsfw":true,"deniedPersonal":true,"approvedPersonal":false}}},
            {"id":"E2","alias":"b","flags":{},"emote":{"defaultName":"b","flags":{}}}]}}"#,
        )
        .unwrap();
        let set = raw.into_set(Scope::Channel);
        let a = set.get("a").unwrap();
        assert!(a.nsfw && a.denied_personal && !a.approved_personal);
        // Without the flag (a mock) it's neither approved nor dropped from personal sets.
        let b = set.get("b").unwrap();
        assert!(!b.approved_personal && !b.denied_personal && !b.nsfw);
    }

    #[test]
    fn card_emote_by_id() {
        let v: Value = fixture("v4_emote.json");
        let e = card_emote("01FG70GMPR00021TQRJX35KWP1", &v).unwrap();
        assert_eq!(&*e.name, "notL");
        assert_eq!(e.owner.as_deref(), Some("bodybuffalo28"));
        assert_eq!(e.owner_id.as_deref(), Some("01F6MTQK0R0000QWQEJTQA0MJ7"));
        assert!(e.animated && !e.unlisted && !e.private && !e.nsfw);
        assert!(card_emote("x", &json!({ "data": { "emotes": { "emote": null } } })).is_none());
    }

    #[test]
    fn no_account_or_no_set() {
        let d: Data<RawUsers> = fixture("v4_channel_emote_set_no_account.json");
        assert!(d.data.users.user_by_connection.is_none());
        let d: Data<RawUsers> = fixture("v4_channel_emote_set_no_set.json");
        assert!(
            d.data
                .users
                .user_by_connection
                .unwrap()
                .style
                .unwrap()
                .active_emote_set
                .is_none()
        );
    }

    #[test]
    fn batches_know_personal_sets() {
        let d: Data<RawSets> = fixture("v4_emote_sets_batch.json");
        let first = d.data.emote_sets.emote_sets.into_iter().next().unwrap();
        assert_eq!(first.kind.as_deref(), Some("PERSONAL"));
        assert!(!first.into_set(Scope::Personal).emotes.is_empty());
    }

    #[test]
    fn event_sets_are_not_personal() {
        let d: Data<RawSets> = fixture("v4_emote_sets_batch.json");
        let sets: Vec<EmoteSet> = d
            .data
            .emote_sets
            .emote_sets
            .into_iter()
            .map(|s| {
                let scope = scope_of(s.kind.as_deref());
                s.into_set(scope)
            })
            .collect();
        assert_eq!(sets[0].scope, Scope::Personal);
        assert_eq!(sets[1].scope, Scope::Special);
        assert_eq!(sets[1].name.as_deref(), Some("NNYS 2025"));
        assert_eq!(scope_of(Some("GLOBAL")), Scope::Global);
        assert_eq!(scope_of(Some("NORMAL")), Scope::Channel);
        assert_eq!(scope_of(None), Scope::Channel);
    }

    #[test]
    fn global_set_parses() {
        let d: Data<RawGlobal> = fixture("v4_global_emote_set.json");
        let set = d.data.emote_sets.global.into_set(Scope::Global);
        assert_eq!(set.emotes.iter().filter(|e| e.zero_width).count(), 2);
    }

    #[test]
    fn boxes_are_capped() {
        assert_eq!(box_1x(1.0), (32, 32));
        assert_eq!(box_1x(4.0), (96, 24));
        assert_eq!(box_1x(f64::NAN), (32, 32));
    }

    #[test]
    fn bridge_avatars() {
        let item: RawBridgeItem = fixture("bridge_avatar_response_item.json");
        let (login, a) = item.avatar().unwrap();
        assert!(!login.is_empty());
        assert!(a.url.starts_with("https://cdn.7tv.app/"));
    }
}
