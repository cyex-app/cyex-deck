//! V116-SG9 What a channel sells and where the account stands, for the Subscribe and Gift
//! pop-up: tiers with emotes, self-sub offers by length, gifts to one person by months,
//! community gift bundles with their deals, the sub and gift badges and the account's
//! progress on them. Reads only: buying happens on Twitch's own products page in the app's
//! Twitch window. A test below fails if a buying operation ever appears here
//! (docs/research/subs-gifts.md, "Operations that buy").

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use super::{Auth, Response, batch_raw, nullable, query_partial};
use crate::{Http, Result};

/// One price as Twitch sends it: minor units and the currency's exponent (CHF 699, 2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ShopPrice")]
pub struct Price {
    pub currency: String,
    pub exponent: u32,
    /// What is charged, in minor units.
    #[ts(type = "number")]
    pub total: i64,
}

/// One length (self sub) or month count (gift) Twitch offers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ShopOffer")]
pub struct Offer {
    pub id: String,
    pub months: u32,
    /// `None`: Twitch gave no price for this token.
    pub price: Option<Price>,
    /// The saving Twitch shows ("−10 %").
    pub percent: Option<u32>,
}

/// A bundle deal on community gifts ("Be the hero: 100 subs, −10 %").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ShopDeal")]
pub struct Deal {
    pub name: String,
    pub min: u32,
    pub max: u32,
    pub percent: u32,
}

/// Community (mystery) gifts of one tier.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ShopCommunity")]
pub struct Community {
    /// One sub's price.
    pub price: Option<Price>,
    pub min: u32,
    pub max: u32,
    pub deals: Vec<Deal>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ShopEmote")]
pub struct Emote {
    pub id: String,
    pub token: String,
    pub animated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ShopTier")]
pub struct Tier {
    pub product_id: String,
    /// Twitch's product name (`xqcow_2000`): the products page's path. Checked as `[a-z0-9_]+`.
    pub product: String,
    /// `1000`, `2000`, `3000`.
    pub tier: String,
    pub emotes: Vec<Emote>,
    /// Modifier names ("Flipped", "Sunglasses").
    pub modifiers: Vec<String>,
    pub ad_free: bool,
    pub gifs: bool,
    /// Subscribe yourself, by length; empty when Twitch gave none for this token.
    pub offers: Vec<Offer>,
    /// Gift to one person, by months.
    pub gift_months: Vec<Offer>,
    pub community: Option<Community>,
    /// Signed in: the account may gift this tier here. `None` signed out.
    pub can_gift: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ShopBadge")]
pub struct Badge {
    /// Sub badges: months (0 = new sub); gift badges: gifts.
    pub at: u32,
    /// Sub badges: 1, 2 or 3; gift badges 1.
    pub tier: u32,
    pub title: String,
    pub image: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ShopSub")]
pub struct Sub {
    pub tier: String,
    pub months: Option<u32>,
    pub streak: Option<u32>,
    pub renews_at: Option<String>,
    pub ends_at: Option<String>,
    pub prime: bool,
    pub gifter: Option<String>,
    pub canceled: bool,
    /// `WEB`, `IOS`, `ANDROID`.
    pub platform: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Shop")]
pub struct Shop {
    pub channel_id: String,
    pub login: String,
    pub name: String,
    pub avatar: Option<String>,
    /// Twitch's country for this request (from the IP).
    pub country: Option<String>,
    /// Prices include tax there (false in the US and Canada, where tax comes at checkout).
    pub tax_included: bool,
    /// Twitch answered for an account (`self` was there).
    pub signed_in: bool,
    pub sub: Option<Sub>,
    pub can_prime: bool,
    pub tiers: Vec<Tier>,
    pub sub_badges: Vec<Badge>,
    pub gift_badges: Vec<Badge>,
    /// Gifts the account gave in this channel; `None` signed out or hidden.
    pub gifts_given: Option<u32>,
    /// Followers watching now, for Twitch's "gift to live followers" deal.
    pub live_followers: Option<u32>,
    /// V116-SG10 Parts that didn't load (signed in only): each shows its own line.
    pub unread: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ShopUser")]
pub struct User {
    pub id: String,
    pub login: String,
    pub name: String,
    pub avatar: Option<String>,
}

/// V116-SG10 The parts of the pop-up that are read on their own. One that fails is listed in
/// `Shop::unread`; the rest still shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ShopPart")]
pub enum Part {
    /// Your sub, Prime, gifts given.
    Standing,
    /// Self-sub lengths and prices.
    Offers,
    /// Community gift bundles, can-gift, live followers.
    Bundles,
}

/// V116-SG10 A read that failed, or came back with an error on a side field, for the app's log:
/// the operation's name, Twitch's message and where it sat. Never a token or a URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub op: &'static str,
    pub message: String,
    /// `user.subscriptionProducts.0.offers`; empty for a whole-request error.
    pub path: String,
    /// The part's data was kept anyway (a side field only).
    pub kept: bool,
}

impl Failure {
    fn of(op: &'static str, e: &crate::Error) -> Self {
        let message = match e {
            crate::Error::Api { status, message } => format!("{message} ({status})"),
            other => other.to_string(),
        };
        Failure { op, message, path: String::new(), kept: false }
    }
}

/// The shop (or why not) and what went wrong on the way, for the log.
pub struct ShopRead {
    pub shop: Result<Option<Shop>>,
    pub failures: Vec<Failure>,
}

const OFFER: &str = "id tagBindings { key value } listing { chargeModel { internal { \
    previewPrice { currency exponent price total } plan { interval { duration unit } } } } } \
    promotion { name promoDisplay { discountPercent } } quantity { min max }";
const BADGE: &str = "setID version title imageURL(size: DOUBLE)";

const BASE: &str = "ShopBase";
const STANDING: &str = "ShopStanding";
const OFFERS: &str = "ShopOffers";
const BUNDLES: &str = "ShopBundles";

/// Public: the channel, tiers, emotes, badges, gift months and their prices.
fn base_query() -> String {
    format!(
        "query {BASE}($login: String!, $recipient: String!) {{ requestInfo {{ countryCode }} \
         badges {{ {BADGE} }} \
         user(login: $login) {{ id login displayName profileImageURL(width: 70) \
         broadcastBadges {{ {BADGE} }} \
         subscriptionProducts {{ id name tier hasAdFree hasGifs emotes {{ id token assetType }} \
         emoteModifiers {{ code name }} \
         gifting {{ standard(recipientLogin: $recipient) {{ offer {{ {OFFER} }} }} }} }} }} }}"
    )
}

fn standing_query() -> String {
    format!(
        "query {STANDING}($login: String!) {{ currentUser {{ id hasPrime subscriptionSettings {{ isGiftCountHidden }} }} \
         user(login: $login) {{ id self {{ subscriptionBenefit {{ tier endsAt renewsAt purchasedWithPrime platform isDNRd \
         gift {{ isGift gifter {{ login displayName }} }} }} \
         subscriptionTenure(tenureMethod: CUMULATIVE) {{ months }} \
         streak: subscriptionTenure(tenureMethod: STREAK) {{ months }} canPrimeSubscribe subscriptionGiftCount }} }} }}"
    )
}

fn offers_query() -> String {
    format!("query {OFFERS}($login: String!) {{ user(login: $login) {{ id subscriptionProducts {{ id offers {{ {OFFER} }} }} }} }}")
}

fn bundles_query() -> String {
    format!(
        "query {BUNDLES}($login: String!) {{ user(login: $login) {{ id liveFollowerGiftRecipientsCount \
         subscriptionProducts {{ id self {{ canGiftInChannel }} \
         gifting {{ community {{ offer {{ {OFFER} promotions {{ name promoDisplay {{ discountPercent }} quantity {{ min max }} }} }} }} }} }} }} }}"
    )
}

/// The channel's shop for the account (`auth` with a token) or signed out. `recipient` picks
/// the gift-to-one-person offers ("" = anyone). `Ok(None)`: no such channel.
/// V116-SG10 Four reads in one request, each judged alone: a part that fails is left out and
/// listed in `unread`. When the request or the public part fails with a token, the public
/// part is read again signed out.
pub async fn shop(http: &Http, auth: Auth<'_>, login: &str, recipient: &str) -> ShopRead {
    let signed = auth.token.is_some();
    let (base, standing, offers, bundles) = (base_query(), standing_query(), offers_query(), bundles_query());
    let base_op = (base.as_str(), json!({ "login": login, "recipient": recipient }));
    let mut ops = vec![base_op.clone()];
    if signed {
        for q in [&standing, &offers, &bundles] {
            ops.push((q.as_str(), json!({ "login": login })));
        }
    }
    let mut failures = Vec::new();
    let answers = match batch_raw(http, auth, &ops).await {
        Ok(a) => a,
        Err(e) if signed && !e.is_network() => {
            failures.push(Failure::of("batch", &e));
            Vec::new()
        }
        Err(e) => {
            failures.push(Failure::of("batch", &e));
            return ShopRead { shop: Err(e), failures };
        }
    };
    let mut parts = read_parts(signed, answers, &mut failures);
    if signed && matches!(parts.base, Base::Failed(_)) {
        parts.base = match batch_raw(http, Auth::PUBLIC, &[base_op]).await {
            Ok(a) => judge_base(a.into_iter().next(), &mut failures),
            Err(e) => {
                failures.push(Failure::of(BASE, &e));
                Base::Failed(e)
            }
        };
    }
    ShopRead { shop: parts.into_shop(), failures }
}

/// The public part's outcome.
enum Base {
    Found(Box<Raw>),
    /// No such channel.
    Gone,
    Failed(crate::Error),
}

struct Parts {
    base: Base,
    standing: Option<StandingRaw>,
    offers: Option<OffersRaw>,
    bundles: Option<BundlesRaw>,
    unread: Vec<Part>,
}

impl Parts {
    fn into_shop(self) -> Result<Option<Shop>> {
        let raw = match self.base {
            Base::Found(r) => *r,
            Base::Gone => return Ok(None),
            Base::Failed(e) => return Err(e),
        };
        Ok(raw.merge(self.standing, self.offers, self.bundles).into_shop().map(|mut s| {
            s.unread = self.unread;
            s
        }))
    }
}

/// Judges each answer of the batch on its own (in the order sent). With no answers (the request
/// failed) everything is failed.
fn read_parts(signed: bool, answers: Vec<Response<Value>>, failures: &mut Vec<Failure>) -> Parts {
    if answers.is_empty() {
        // The request itself failed (logged by `shop`): nothing to judge.
        let failed = crate::Error::Api { status: 0, message: "no answer".into() };
        let unread = if signed { vec![Part::Standing, Part::Offers, Part::Bundles] } else { Vec::new() };
        return Parts { base: Base::Failed(failed), standing: None, offers: None, bundles: None, unread };
    }
    let mut it = answers.into_iter();
    let base = judge_base(it.next(), failures);
    if !signed {
        return Parts { base, standing: None, offers: None, bundles: None, unread: Vec::new() };
    }
    let standing: Option<StandingRaw> = judge(STANDING, it.next(), failures);
    let offers: Option<OffersRaw> = judge(OFFERS, it.next(), failures);
    let bundles: Option<BundlesRaw> = judge(BUNDLES, it.next(), failures);
    let unread = [(Part::Standing, standing.is_none()), (Part::Offers, offers.is_none()), (Part::Bundles, bundles.is_none())]
        .into_iter()
        .filter_map(|(p, missing)| missing.then_some(p))
        .collect();
    Parts { base, standing, offers, bundles, unread }
}

/// Twitch's errors on an answer, for the log.
fn note(op: &'static str, a: &Response<Value>, kept: bool, failures: &mut Vec<Failure>) {
    for e in &a.errors {
        let path = e.path.iter().map(|p| p.as_str().map_or_else(|| p.to_string(), str::to_owned)).collect::<Vec<_>>().join(".");
        failures.push(Failure { op, message: e.message.clone(), path, kept });
    }
}

/// One part: kept when its `user` came back (side-field errors are logged), `None` when it
/// failed or its shape didn't parse.
fn judge<T: serde::de::DeserializeOwned>(op: &'static str, a: Option<Response<Value>>, failures: &mut Vec<Failure>) -> Option<T> {
    let Some(a) = a else {
        failures.push(Failure { op, message: "no answer".into(), path: String::new(), kept: false });
        return None;
    };
    let data = a.data.as_ref().filter(|d| d["user"].is_object());
    note(op, &a, data.is_some(), failures);
    let Some(data) = data else {
        if a.errors.is_empty() {
            failures.push(Failure { op, message: "empty answer".into(), path: String::new(), kept: false });
        }
        return None;
    };
    match serde_json::from_value(data.clone()) {
        Ok(t) => Some(t),
        Err(e) => {
            failures.push(Failure { op, message: format!("parse: {e}"), path: String::new(), kept: false });
            None
        }
    }
}

fn judge_base(a: Option<Response<Value>>, failures: &mut Vec<Failure>) -> Base {
    let gone = a
        .as_ref()
        .is_some_and(|a| a.errors.is_empty() && a.data.as_ref().is_some_and(|d| d.get("user").is_none_or(Value::is_null)));
    if gone {
        return Base::Gone;
    }
    let before = failures.len();
    match judge::<Raw>(BASE, a, failures) {
        Some(r) => Base::Found(Box::new(r.public_only())),
        None => {
            let message = failures.get(before).map_or_else(|| "empty answer".to_owned(), |f| f.message.clone());
            Base::Failed(crate::Error::Api { status: 200, message })
        }
    }
}

/// Whether the channel sells subs at all (signed out is enough).
pub async fn sells(http: &Http, auth: Auth<'_>, login: &str) -> Result<bool> {
    let q = "query($l: String!) { user(login: $l) { id subscriptionProducts { id } } }";
    let v: Value = query_partial(http, auth, q, json!({ "l": login }), |v: &Value| !v["user"].is_null()).await?;
    Ok(v["user"]["subscriptionProducts"].as_array().is_some_and(|a| !a.is_empty()))
}

/// Whether `recipient` can get a gift of this product. `None`: no such user.
pub async fn can_gift(http: &Http, auth: Auth<'_>, recipient: &str, product_id: &str) -> Result<Option<bool>> {
    let q = "query($r: String!, $p: String!) { user(login: $r) { id self { canGift(product: $p) } } }";
    let v: Value = query_partial(http, auth, q, json!({ "r": recipient, "p": product_id }), |_| true).await?;
    if v["user"].is_null() {
        return Ok(None);
    }
    Ok(Some(v["user"]["self"]["canGift"].as_bool().unwrap_or(true)))
}

/// Recipient suggestions, at most `first`.
pub async fn search_users(http: &Http, auth: Auth<'_>, text: &str, first: u32) -> Result<Vec<User>> {
    let q = "query($q: String!, $n: Int!) { searchUsers(userQuery: $q, first: $n) { edges { node { \
        id login displayName profileImageURL(width: 70) } } } }";
    let v: Value = query_partial(http, auth, q, json!({ "q": text, "n": first }), |_| true).await?;
    Ok(parse_users(&v))
}

fn parse_users(v: &Value) -> Vec<User> {
    v["searchUsers"]["edges"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    let n = &e["node"];
                    Some(User {
                        id: n["id"].as_str()?.to_owned(),
                        login: n["login"].as_str()?.to_owned(),
                        name: n["displayName"].as_str().unwrap_or_default().to_owned(),
                        avatar: n["profileImageURL"].as_str().map(str::to_owned),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Twitch's product names are lowercase letters, digits and `_`; nothing else reaches a URL.
pub fn product_ok(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Where the products page goes (V116-SG7).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase", tag = "kind")]
#[ts(export, rename = "Checkout")]
pub enum Checkout {
    /// Subscribe yourself, `months` > 1 for a multi-month sub.
    #[serde(rename = "self")]
    #[ts(rename = "self")]
    Self_ { months: u32 },
    /// Community gift of `count`.
    Community { count: u32, anonymous: bool },
    /// Gift to one person for `months`.
    Person { recipient: String, months: u32, anonymous: bool },
}

/// Twitch's checkout page for a product, or `None` for anything off the four shapes.
pub fn checkout_url(base: &str, product: &str, c: &Checkout) -> Option<String> {
    if !product_ok(product) {
        return None;
    }
    let mut q: Vec<String> = Vec::new();
    match c {
        Checkout::Self_ { months } => {
            if !(1..=12).contains(months) {
                return None;
            }
            if *months > 1 {
                q.push(format!("months={months}"));
            }
        }
        Checkout::Community { count, anonymous } => {
            if !(1..=1000).contains(count) {
                return None;
            }
            q.push(format!("gift_count={count}"));
            if *anonymous {
                q.push("is_anonymous=true".into());
            }
        }
        Checkout::Person { recipient, months, anonymous } => {
            let login_ok = (1..=25).contains(&recipient.len())
                && recipient.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
            if !login_ok || !(1..=12).contains(months) {
                return None;
            }
            q.push(format!("recipient={recipient}"));
            if *months > 1 {
                q.push(format!("months={months}"));
            }
            if *anonymous {
                q.push("is_anonymous=true".into());
            }
        }
    }
    let path = format!("{base}/products/{product}");
    Some(if q.is_empty() { path } else { format!("{path}?{}", q.join("&")) })
}

/// The next gift badge: (gifts it takes, gifts to go), or `None` past the last one.
pub fn next_badge(badges: &[Badge], given: u32) -> Option<(u32, u32)> {
    badges.iter().map(|b| b.at).filter(|&at| at > given).min().map(|at| (at, at - given))
}

// ---- wire shapes ----

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    request_info: Option<RequestInfo>,
    current_user: Option<CurrentUser>,
    #[serde(default, deserialize_with = "nullable")]
    badges: Vec<Option<RawBadge>>,
    user: Option<RawUser>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestInfo {
    country_code: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CurrentUser {
    #[serde(default)]
    has_prime: bool,
    subscription_settings: Option<SubSettings>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubSettings {
    #[serde(default)]
    is_gift_count_hidden: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawBadge {
    #[serde(rename = "setID", default)]
    set_id: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    title: String,
    #[serde(rename = "imageURL", default)]
    image_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawUser {
    id: String,
    login: String,
    #[serde(default)]
    display_name: String,
    #[serde(rename = "profileImageURL")]
    profile_image_url: Option<String>,
    live_follower_gift_recipients_count: Option<u32>,
    #[serde(default, deserialize_with = "nullable")]
    broadcast_badges: Vec<Option<RawBadge>>,
    #[serde(rename = "self")]
    me: Option<RawSelf>,
    #[serde(default, deserialize_with = "nullable")]
    subscription_products: Vec<Option<RawProduct>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSelf {
    subscription_benefit: Option<RawBenefit>,
    subscription_tenure: Option<Months>,
    streak: Option<Months>,
    #[serde(default)]
    can_prime_subscribe: bool,
    subscription_gift_count: Option<u32>,
}

#[derive(Deserialize)]
struct Months {
    months: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawBenefit {
    #[serde(default)]
    tier: String,
    ends_at: Option<String>,
    renews_at: Option<String>,
    #[serde(default)]
    purchased_with_prime: bool,
    platform: Option<String>,
    #[serde(rename = "isDNRd", default)]
    is_dnrd: bool,
    gift: Option<RawGift>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGift {
    #[serde(default)]
    is_gift: bool,
    gifter: Option<RawGifter>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGifter {
    login: Option<String>,
    display_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawProduct {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    tier: String,
    #[serde(default)]
    has_ad_free: bool,
    #[serde(default)]
    has_gifs: bool,
    #[serde(default, deserialize_with = "nullable")]
    emotes: Vec<Option<RawEmote>>,
    #[serde(default, deserialize_with = "nullable")]
    emote_modifiers: Vec<Option<RawModifier>>,
    #[serde(rename = "self")]
    me: Option<ProductSelf>,
    offers: Option<Vec<Option<RawOffer>>>,
    gifting: Option<RawGifting>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProductSelf {
    can_gift_in_channel: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEmote {
    id: String,
    #[serde(default)]
    token: String,
    asset_type: Option<String>,
}

#[derive(Deserialize)]
struct RawModifier {
    code: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
struct RawGifting {
    standard: Option<Vec<Option<OfferBox>>>,
    #[serde(default)]
    community: Communities,
}

#[derive(Deserialize)]
struct OfferBox {
    offer: Option<RawOffer>,
}

#[derive(Deserialize)]
struct CommunityBox {
    offer: Option<RawOffer>,
}

/// V116-26 `gifting.community`: Twitch sends a list (one entry per bundle offer, 24 for seryxx on
/// 2026/12/18); older captures and the mock send one object. Both, or `null`, read here.
#[derive(Default)]
struct Communities(Vec<CommunityBox>);

impl<'de> Deserialize<'de> for Communities {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum OneOrMany {
            Many(Vec<Option<CommunityBox>>),
            One(Box<CommunityBox>),
        }
        Ok(match Option::<OneOrMany>::deserialize(d)? {
            None => Self::default(),
            Some(OneOrMany::One(b)) => Self(vec![*b]),
            Some(OneOrMany::Many(v)) => Self(v.into_iter().flatten().collect()),
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOffer {
    #[serde(default)]
    id: String,
    #[serde(default, deserialize_with = "nullable")]
    tag_bindings: Vec<Option<TagBinding>>,
    listing: Option<Listing>,
    promotion: Option<Promotion>,
    #[serde(default, deserialize_with = "nullable")]
    promotions: Vec<Option<Promotion>>,
    quantity: Option<Quantity>,
}

#[derive(Deserialize)]
struct TagBinding {
    key: Option<String>,
    value: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listing {
    charge_model: Option<ChargeModel>,
}

#[derive(Deserialize)]
struct ChargeModel {
    internal: Option<Internal>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Internal {
    preview_price: Option<PreviewPrice>,
    plan: Option<Plan>,
}

#[derive(Deserialize)]
struct PreviewPrice {
    currency: Option<String>,
    exponent: Option<u32>,
    price: Option<i64>,
    total: Option<i64>,
}

#[derive(Deserialize)]
struct Plan {
    interval: Option<Interval>,
}

#[derive(Deserialize)]
struct Interval {
    duration: Option<u32>,
    unit: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Promotion {
    name: Option<String>,
    promo_display: Option<PromoDisplay>,
    quantity: Option<Quantity>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PromoDisplay {
    discount_percent: Option<f64>,
}

#[derive(Deserialize)]
struct Quantity {
    min: Option<u32>,
    max: Option<u32>,
}

/// Countries where Twitch's web prices leave tax for the checkout.
const TAX_ON_TOP: [&str; 2] = ["US", "CA"];

impl Raw {
    fn into_shop(self) -> Option<Shop> {
        let user = self.user?;
        let country = self.request_info.and_then(|r| r.country_code).filter(|c| !c.is_empty());
        let tax_included = !country.as_deref().is_some_and(|c| TAX_ON_TOP.contains(&c));
        let has_prime = self.current_user.as_ref().is_some_and(|u| u.has_prime);
        let hidden = self
            .current_user
            .as_ref()
            .and_then(|u| u.subscription_settings.as_ref())
            .is_some_and(|s| s.is_gift_count_hidden);
        let me = user.me;
        let signed_in = me.is_some();
        let sub = me.as_ref().and_then(|m| {
            let b = m.subscription_benefit.as_ref()?;
            let gifter = b.gift.as_ref().filter(|g| g.is_gift).map(|g| {
                g.gifter
                    .as_ref()
                    .and_then(|u| u.display_name.clone().or_else(|| u.login.clone()))
                    .unwrap_or_else(|| "Anonymous".into())
            });
            Some(Sub {
                tier: b.tier.clone(),
                months: m.subscription_tenure.as_ref().and_then(|t| t.months),
                streak: m.streak.as_ref().and_then(|t| t.months).filter(|s| *s > 0),
                renews_at: b.renews_at.clone(),
                ends_at: b.ends_at.clone(),
                prime: b.purchased_with_prime,
                gifter,
                canceled: b.is_dnrd,
                platform: b.platform.clone().unwrap_or_default(),
            })
        });
        let can_prime = has_prime && me.as_ref().is_some_and(|m| m.can_prime_subscribe) && sub.is_none();
        let gifts_given = if hidden { None } else { me.as_ref().and_then(|m| m.subscription_gift_count) };
        let channel_badges: Vec<RawBadge> = user.broadcast_badges.into_iter().flatten().collect();
        let global_badges: Vec<RawBadge> = self.badges.into_iter().flatten().collect();
        let sub_badges = sub_badges(&channel_badges);
        // A channel's own gift badges win over the global ones.
        let own_gift = gift_badges(&channel_badges);
        let gift_badges = if own_gift.is_empty() { gift_badges(&global_badges) } else { own_gift };
        let mut tiers: Vec<Tier> = user
            .subscription_products
            .into_iter()
            .flatten()
            .filter(|p| product_ok(&p.name))
            .map(RawProduct::into_tier)
            .collect();
        tiers.sort_by(|a, b| a.tier.cmp(&b.tier));
        Some(Shop {
            channel_id: user.id,
            login: user.login,
            name: user.display_name,
            avatar: user.profile_image_url,
            country,
            tax_included,
            signed_in,
            sub,
            can_prime,
            tiers,
            sub_badges,
            gift_badges,
            gifts_given,
            live_followers: user.live_follower_gift_recipients_count,
            unread: Vec::new(),
        })
    }

    /// V116-SG10 Only what the public part asks for: anything signed-in comes from its own part.
    fn public_only(mut self) -> Self {
        self.current_user = None;
        if let Some(u) = self.user.as_mut() {
            u.me = None;
            u.live_follower_gift_recipients_count = None;
            for p in u.subscription_products.iter_mut().flatten() {
                p.me = None;
                p.offers = None;
                if let Some(g) = p.gifting.as_mut() {
                    g.community = Communities::default();
                }
            }
        }
        self
    }

    /// V116-SG10 The signed-in parts laid over the public one; products matched by id.
    fn merge(mut self, standing: Option<StandingRaw>, offers: Option<OffersRaw>, bundles: Option<BundlesRaw>) -> Self {
        if let Some(s) = standing {
            self.current_user = s.current_user;
            if let Some(u) = self.user.as_mut() {
                u.me = s.user.and_then(|x| x.me);
            }
        }
        let Some(user) = self.user.as_mut() else {
            return self;
        };
        for p in offers.and_then(|o| o.user).map(|u| u.subscription_products).unwrap_or_default().into_iter().flatten() {
            if let Some(t) = user.subscription_products.iter_mut().flatten().find(|t| t.id == p.id) {
                t.offers = p.offers;
            }
        }
        if let Some(b) = bundles.and_then(|b| b.user) {
            user.live_follower_gift_recipients_count = b.live_follower_gift_recipients_count;
            for p in b.subscription_products.into_iter().flatten() {
                if let Some(t) = user.subscription_products.iter_mut().flatten().find(|t| t.id == p.id) {
                    t.me = p.me;
                    let community = p.gifting.map(|g| g.community).unwrap_or_default();
                    match t.gifting.as_mut() {
                        Some(g) => g.community = community,
                        None => t.gifting = Some(RawGifting { standard: None, community }),
                    }
                }
            }
        }
        self
    }
}

// ---- V116-SG10 the signed-in parts ----

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StandingRaw {
    current_user: Option<CurrentUser>,
    user: Option<StandingUser>,
}

#[derive(Deserialize)]
struct StandingUser {
    #[serde(rename = "self")]
    me: Option<RawSelf>,
}

#[derive(Deserialize)]
struct OffersRaw {
    user: Option<OffersUser>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OffersUser {
    #[serde(default, deserialize_with = "nullable")]
    subscription_products: Vec<Option<OffersProduct>>,
}

#[derive(Deserialize)]
struct OffersProduct {
    id: String,
    offers: Option<Vec<Option<RawOffer>>>,
}

#[derive(Deserialize)]
struct BundlesRaw {
    user: Option<BundlesUser>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundlesUser {
    live_follower_gift_recipients_count: Option<u32>,
    #[serde(default, deserialize_with = "nullable")]
    subscription_products: Vec<Option<BundlesProduct>>,
}

#[derive(Deserialize)]
struct BundlesProduct {
    id: String,
    #[serde(rename = "self")]
    me: Option<ProductSelf>,
    gifting: Option<BundlesGifting>,
}

#[derive(Deserialize)]
struct BundlesGifting {
    #[serde(default)]
    community: Communities,
}

/// The subscriber set by months; `2003` is tier 2 at 3 months.
fn sub_badges(raw: &[RawBadge]) -> Vec<Badge> {
    let mut out: Vec<Badge> = raw
        .iter()
        .filter(|b| b.set_id == "subscriber" && !b.image_url.is_empty())
        .filter_map(|b| {
            let v: u32 = b.version.parse().ok()?;
            let (tier, at) = if v >= 1000 { (v / 1000, v % 1000) } else { (1, v) };
            Some(Badge { at, tier, title: b.title.clone(), image: b.image_url.clone() })
        })
        .collect();
    out.sort_by_key(|b| (b.tier, b.at));
    out.dedup_by_key(|b| (b.tier, b.at));
    out
}

fn gift_badges(raw: &[RawBadge]) -> Vec<Badge> {
    let mut out: Vec<Badge> = raw
        .iter()
        .filter(|b| b.set_id == "sub-gifter" && !b.image_url.is_empty())
        .filter_map(|b| {
            Some(Badge { at: b.version.parse().ok()?, tier: 1, title: b.title.clone(), image: b.image_url.clone() })
        })
        .collect();
    out.sort_by_key(|b| b.at);
    out.dedup_by_key(|b| b.at);
    out
}

impl RawProduct {
    fn into_tier(self) -> Tier {
        let offers = months_of(self.offers.unwrap_or_default().into_iter().flatten());
        let (gift_months, community) = match self.gifting {
            Some(g) => (
                months_of(g.standard.unwrap_or_default().into_iter().flatten().filter_map(|b| b.offer)),
                community_of(g.community.0.into_iter().filter_map(|c| c.offer).collect()),
            ),
            None => (Vec::new(), None),
        };
        Tier {
            product_id: self.id,
            product: self.name,
            tier: self.tier,
            emotes: self
                .emotes
                .into_iter()
                .flatten()
                .map(|e| Emote {
                    animated: e.asset_type.as_deref() == Some("ANIMATED"),
                    id: e.id,
                    token: e.token,
                })
                .collect(),
            modifiers: self
                .emote_modifiers
                .into_iter()
                .flatten()
                .filter_map(|m| m.name.or(m.code))
                .collect(),
            ad_free: self.has_ad_free,
            gifs: self.has_gifs,
            offers,
            gift_months,
            community,
            can_gift: self.me.and_then(|s| s.can_gift_in_channel),
        }
    }
}

impl RawOffer {
    /// `None` for a credit offer (`internal: null`, a sub token): not bought with money.
    fn internal(&self) -> Option<&Internal> {
        self.listing.as_ref()?.charge_model.as_ref()?.internal.as_ref()
    }

    fn price(&self) -> Option<Price> {
        let p = self.internal()?.preview_price.as_ref()?;
        Some(Price {
            currency: p.currency.clone().filter(|c| !c.is_empty())?,
            exponent: p.exponent.unwrap_or(2),
            total: p.total.or(p.price)?,
        })
    }

    fn months(&self) -> u32 {
        let from_plan = self
            .internal()
            .and_then(|i| i.plan.as_ref())
            .and_then(|p| p.interval.as_ref())
            .filter(|i| i.unit.as_deref().is_none_or(|u| u.to_ascii_uppercase().starts_with("MONTH")))
            .and_then(|i| i.duration);
        let from_tag = self
            .tag_bindings
            .iter()
            .flatten()
            .find(|t| matches!(t.key.as_deref(), Some("charge_interval" | "gift_months" | "months")))
            .and_then(|t| t.value.as_deref()?.parse().ok());
        from_tag.or(from_plan).filter(|m| *m > 0).unwrap_or(1)
    }

    fn percent(&self) -> Option<u32> {
        let p = self.promotion.as_ref()?.promo_display.as_ref()?.discount_percent?;
        (p >= 1.0).then(|| p.round() as u32)
    }
}

/// Offers by months, shortest first (Twitch lists 1, 6, 12, 3), one per month count, credit
/// offers dropped.
fn months_of(offers: impl Iterator<Item = RawOffer>) -> Vec<Offer> {
    let mut out: Vec<Offer> = Vec::new();
    for o in offers {
        if o.internal().is_none() {
            continue;
        }
        let months = o.months();
        if out.iter().any(|x| x.months == months) {
            continue;
        }
        out.push(Offer { id: o.id.clone(), months, price: o.price(), percent: o.percent() });
    }
    out.sort_by_key(|o| o.months);
    out
}

/// V116-26 One community gift from every bundle offer Twitch lists: the unit price from the first
/// one bought with money, the amounts over all of them, every deal once (by amount range).
fn community_of(offers: Vec<RawOffer>) -> Option<Community> {
    let money: Vec<&RawOffer> = offers.iter().filter(|o| o.internal().is_some()).collect();
    let first = money.first()?;
    let range = |o: &RawOffer| o.quantity.as_ref().map_or((1, 100), |q| (q.min.unwrap_or(1).max(1), q.max.unwrap_or(100)));
    let min = money.iter().map(|o| range(o).0).min().unwrap_or(1);
    let max = money.iter().map(|o| range(o).1).max().unwrap_or(100);
    let mut deals: Vec<Deal> = Vec::new();
    for p in money.iter().flat_map(|o| o.promotions.iter().flatten()) {
        let Some(percent) = p.promo_display.as_ref().and_then(|d| d.discount_percent).map(|x| x.round() as u32) else {
            continue;
        };
        let q = p.quantity.as_ref();
        let deal = Deal {
            name: p.name.clone().unwrap_or_default(),
            min: q.and_then(|q| q.min).unwrap_or(1),
            max: q.and_then(|q| q.max).unwrap_or(u32::MAX),
            percent,
        };
        if percent > 0 && !deals.iter().any(|d| d.min == deal.min && d.max == deal.max) {
            deals.push(deal);
        }
    }
    deals.sort_by_key(|d| d.min);
    Some(Community { price: first.price(), min, max: max.max(min), deals })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Raw {
        let path = format!("{}/tests/fixtures/subs/{name}.json", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        serde_json::from_value(v["data"].clone()).unwrap()
    }

    fn months(o: &[Offer]) -> Vec<u32> {
        o.iter().map(|o| o.months).collect()
    }

    #[test]
    fn signed_out_has_gift_months_only() {
        let s = fixture("signed_out").into_shop().unwrap();
        assert!(!s.signed_in);
        assert_eq!(s.tiers.len(), 3);
        let t1 = &s.tiers[0];
        assert!(t1.offers.is_empty());
        assert!(t1.community.is_none());
        // The credit offer (internal null) and the double 6 are dropped; shortest first.
        assert_eq!(months(&t1.gift_months), [1, 6, 12]);
        assert_eq!(months(&s.tiers[1].gift_months), [1]);
        let p = t1.gift_months[1].price.as_ref().unwrap();
        assert_eq!((p.currency.as_str(), p.exponent, p.total), ("CHF", 2, 4194));
        assert_eq!(t1.emotes.len(), 3);
        assert!(t1.emotes[2].animated);
        assert_eq!(s.tiers[1].modifiers, ["Flipped"]);
        assert_eq!(s.country.as_deref(), Some("CH"));
        assert!(s.tax_included);
        assert_eq!(s.gifts_given, None);
        assert!(s.tiers[0].can_gift.is_none());
    }

    #[test]
    fn signed_in_has_lengths_bundles_and_badges() {
        let s = fixture("signed_in").into_shop().unwrap();
        assert!(s.signed_in);
        let t1 = &s.tiers[0];
        assert_eq!(months(&t1.offers), [1, 3, 6]);
        assert_eq!(t1.offers.iter().map(|o| o.percent).collect::<Vec<_>>(), [None, Some(10), Some(15)]);
        let c = t1.community.as_ref().unwrap();
        assert_eq!((c.min, c.max, c.deals.len()), (1, 100, 2));
        assert_eq!(c.deals[1], Deal { name: "Be the hero".into(), min: 100, max: 100, percent: 10 });
        // Tier 3 has no offers at all: "Not sold here".
        assert!(s.tiers[2].offers.is_empty());
        let sub = s.sub.as_ref().unwrap();
        assert_eq!((sub.tier.as_str(), sub.months, sub.streak), ("1000", Some(14), Some(6)));
        assert!(!s.tax_included, "US prices leave tax for the checkout");
        assert_eq!(s.gifts_given, Some(7));
        assert_eq!(s.live_followers, Some(1234));
        // Sub badges: tier-prefixed versions fold to months; sorted by tier then months.
        let at: Vec<(u32, u32)> = s.sub_badges.iter().map(|b| (b.tier, b.at)).collect();
        assert_eq!(at, [(1, 0), (1, 3), (1, 6), (1, 12), (2, 3)]);
        // Gift badges: the global set, sorted.
        assert_eq!(s.gift_badges.iter().map(|b| b.at).collect::<Vec<_>>(), [1, 5, 10, 25]);
        assert_eq!(s.tiers[0].can_gift, Some(true));
        assert!(!s.can_prime, "subbed already");
    }

    #[test]
    fn gift_badge_progress() {
        let b: Vec<Badge> = [1, 5, 10, 25]
            .iter()
            .map(|&at| Badge { at, tier: 1, title: String::new(), image: String::new() })
            .collect();
        assert_eq!(next_badge(&b, 7), Some((10, 3)));
        assert_eq!(next_badge(&b, 0), Some((1, 1)));
        assert_eq!(next_badge(&b, 25), None);
    }

    #[test]
    fn hidden_gift_count_stays_hidden() {
        let mut raw = fixture("signed_in");
        raw.current_user.as_mut().unwrap().subscription_settings = Some(SubSettings { is_gift_count_hidden: true });
        assert_eq!(raw.into_shop().unwrap().gifts_given, None);
    }

    #[test]
    fn no_user_is_none() {
        let raw: Raw = serde_json::from_str(r#"{"user":null}"#).unwrap();
        assert!(raw.into_shop().is_none());
    }

    #[test]
    fn product_names() {
        assert!(product_ok("xqcow_2000"));
        for bad in ["", "../x", "a?b", "Xqcow", "a/b", "a b", "a&b"] {
            assert!(!product_ok(bad), "{bad}");
        }
    }

    #[test]
    fn checkout_urls_have_four_shapes() {
        let b = "https://www.twitch.tv";
        let u = |c: Checkout| checkout_url(b, "chan_2000", &c);
        assert_eq!(u(Checkout::Self_ { months: 1 }).unwrap(), "https://www.twitch.tv/products/chan_2000");
        assert_eq!(u(Checkout::Self_ { months: 3 }).unwrap(), "https://www.twitch.tv/products/chan_2000?months=3");
        assert_eq!(
            u(Checkout::Community { count: 5, anonymous: true }).unwrap(),
            "https://www.twitch.tv/products/chan_2000?gift_count=5&is_anonymous=true"
        );
        assert_eq!(
            u(Checkout::Person { recipient: "some_one".into(), months: 6, anonymous: false }).unwrap(),
            "https://www.twitch.tv/products/chan_2000?recipient=some_one&months=6"
        );
        assert_eq!(
            u(Checkout::Person { recipient: "x".into(), months: 1, anonymous: true }).unwrap(),
            "https://www.twitch.tv/products/chan_2000?recipient=x&is_anonymous=true"
        );
        // Anything off the shapes is refused.
        assert_eq!(u(Checkout::Self_ { months: 0 }), None);
        assert_eq!(u(Checkout::Community { count: 0, anonymous: false }), None);
        assert_eq!(u(Checkout::Person { recipient: "a&b=c".into(), months: 1, anonymous: false }), None);
        assert_eq!(u(Checkout::Person { recipient: "Upper".into(), months: 1, anonymous: false }), None);
        assert_eq!(checkout_url(b, "../wallet", &Checkout::Self_ { months: 1 }), None);
    }

    // ---- V116-SG10 parts on their own ----

    /// Real answers (2026/12/18, signed out, satxris offline): ShopBase, ShopStanding, ShopOffers,
    /// ShopBundles; the last with Twitch's `service error` on liveFollowerGiftRecipientsCount.
    fn batch() -> Vec<Response<Value>> {
        let path = format!("{}/tests/fixtures/subs/batch_signed_out_satxris.json", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
    }

    fn answer(json: &str) -> Response<Value> {
        serde_json::from_str(json).unwrap()
    }

    fn with(i: usize, json: &str) -> Vec<Response<Value>> {
        let mut b = batch();
        b[i] = answer(json);
        b
    }

    fn shop_of(signed: bool, answers: Vec<Response<Value>>) -> (Shop, Vec<Failure>) {
        let mut f = Vec::new();
        let s = read_parts(signed, answers, &mut f).into_shop().unwrap().unwrap();
        (s, f)
    }

    #[test]
    fn sg10_real_signed_out_answers_load() {
        let mut one = batch();
        one.truncate(1);
        let (s, f) = shop_of(false, one);
        assert_eq!((s.login.as_str(), s.tiers.len(), s.unread.len()), ("satxris", 3, 0));
        assert!(!s.signed_in && f.is_empty());
        assert!(!s.tiers[0].gift_months.is_empty(), "gift months come from the public part");
        // All four, as a signed-in read would send them: the side-field error is kept and logged.
        let (s, f) = shop_of(true, batch());
        assert!(s.unread.is_empty());
        assert_eq!(s.live_followers, None);
        assert_eq!(
            f,
            [Failure { op: BUNDLES, message: "service error".into(), path: "user.liveFollowerGiftRecipientsCount".into(), kept: true }]
        );
    }

    #[test]
    fn sg10_failed_offers_leave_the_rest() {
        let (s, f) = shop_of(true, with(2, r#"{"errors":[{"message":"service error","path":["user","subscriptionProducts",0,"offers"]}],"data":null}"#));
        assert_eq!(s.unread, [Part::Offers]);
        assert_eq!(s.tiers.len(), 3);
        assert!(s.tiers.iter().all(|t| t.offers.is_empty()));
        assert!(!s.tiers[0].gift_months.is_empty());
        let off: Vec<_> = f.iter().filter(|x| !x.kept).collect();
        assert_eq!((off[0].op, off[0].message.as_str(), off[0].path.as_str()), (OFFERS, "service error", "user.subscriptionProducts.0.offers"));
    }

    #[test]
    fn sg10_failed_standing_leaves_the_rest() {
        let (s, f) = shop_of(true, with(1, r#"{"errors":[{"message":"failed integrity check","path":["user","self"]}],"data":{"currentUser":null,"user":null}}"#));
        assert_eq!(s.unread, [Part::Standing]);
        assert!(!s.signed_in && s.sub.is_none());
        assert!(f.iter().any(|x| x.op == STANDING && x.message == "failed integrity check" && !x.kept));
    }

    #[test]
    fn sg10_unparsable_bundles_leave_the_rest() {
        let (s, f) = shop_of(true, with(3, r#"{"data":{"user":{"id":"1","liveFollowerGiftRecipientsCount":-5,"subscriptionProducts":[]}}}"#));
        assert_eq!(s.unread, [Part::Bundles]);
        assert_eq!(s.tiers.len(), 3);
        assert!(f.iter().any(|x| x.op == BUNDLES && x.message.starts_with("parse:")));
    }

    #[test]
    fn sg10_failed_public_part_is_read_again_signed_out() {
        let mut f = Vec::new();
        let mut parts = read_parts(true, with(0, r#"{"errors":[{"message":"service timeout"}],"data":null}"#), &mut f);
        assert!(matches!(&parts.base, Base::Failed(e) if e.api_message() == Some("service timeout")));
        // What `shop` does next: the public part alone, signed out.
        parts.base = judge_base(batch().into_iter().next(), &mut f);
        let s = parts.into_shop().unwrap().unwrap();
        assert_eq!((s.tiers.len(), s.unread.len()), (3, 0));
    }

    #[test]
    fn sg10_whole_request_refused_falls_back() {
        // Twitch's real 401 for a bad token (captured with a made-up one).
        let path = format!("{}/tests/fixtures/subs/unauthorized.json", env!("CARGO_MANIFEST_DIR"));
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let e = crate::Error::api(401, v["body"].to_string().as_bytes());
        assert!(e.is_unauthorized());
        assert_eq!(Failure::of("batch", &e).message, "The \"Authorization\" token is invalid. (401)");
        // No answers: everything failed; signed in, the signed-in parts are listed.
        let mut f = Vec::new();
        let mut parts = read_parts(true, Vec::new(), &mut f);
        assert!(matches!(parts.base, Base::Failed(_)));
        parts.base = judge_base(batch().into_iter().next(), &mut f);
        let s = parts.into_shop().unwrap().unwrap();
        assert_eq!(s.unread, [Part::Standing, Part::Offers, Part::Bundles]);
        // Signed out there is nothing to fall back to: the error stands.
        let mut f = Vec::new();
        assert!(read_parts(false, Vec::new(), &mut f).into_shop().is_err());
    }

    #[test]
    fn sg10_signed_in_fields_only_come_from_their_part() {
        // A public answer that carries signed-in fields (the full fixture) keeps only the public ones.
        let path = format!("{}/tests/fixtures/subs/signed_in.json", env!("CARGO_MANIFEST_DIR"));
        let full = answer(&std::fs::read_to_string(&path).unwrap());
        let mut f = Vec::new();
        let parts = Parts { base: judge_base(Some(full), &mut f), standing: None, offers: None, bundles: None, unread: Vec::new() };
        let s = parts.into_shop().unwrap().unwrap();
        assert!(!s.signed_in && s.sub.is_none() && s.live_followers.is_none() && s.gifts_given.is_none());
        assert!(s.tiers.iter().all(|t| t.offers.is_empty() && t.community.is_none() && t.can_gift.is_none()));
        assert!(s.tiers.iter().any(|t| !t.gift_months.is_empty()));
    }

    #[test]
    fn sg10_no_channel_is_none() {
        let mut f = Vec::new();
        let parts = read_parts(true, with(0, r#"{"data":{"user":null}}"#), &mut f);
        assert!(parts.into_shop().unwrap().is_none());
        let mut f = Vec::new();
        assert!(matches!(judge_base(Some(answer(r#"{"data":{}}"#)), &mut f), Base::Gone));
    }

    #[test]
    fn sg10_parts_land_on_their_product() {
        let offer = |m: u32| {
            format!(
                r#"{{"id":"o{m}","listing":{{"chargeModel":{{"internal":{{"previewPrice":{{"currency":"USD","exponent":2,"price":599,"total":599}},"plan":{{"interval":{{"duration":{m},"unit":"MONTHS"}}}}}}}}}}}}"#
            )
        };
        let offers = format!(
            r#"{{"data":{{"user":{{"id":"812407555","subscriptionProducts":[{{"id":"404919826","offers":[]}},{{"id":"404919824","offers":[{},{}]}},{{"id":"404919825","offers":[{}]}}]}}}}}}"#,
            offer(1),
            offer(3),
            offer(1)
        );
        let bundles = r#"{"data":{"user":{"id":"812407555","liveFollowerGiftRecipientsCount":12,"subscriptionProducts":[{"id":"404919825","self":{"canGiftInChannel":false},"gifting":{"community":null}}]}}}"#;
        let mut b = with(2, &offers);
        b[3] = answer(bundles);
        let (s, _) = shop_of(true, b);
        let t = |k: &str| s.tiers.iter().find(|t| t.tier == k).unwrap();
        assert_eq!(months(&t("1000").offers), [1, 3]);
        assert_eq!(months(&t("2000").offers), [1]);
        assert!(t("3000").offers.is_empty());
        assert_eq!((t("2000").can_gift, t("1000").can_gift), (Some(false), None));
        assert!(!t("1000").gift_months.is_empty(), "the public gift months stay");
        assert_eq!(s.live_followers, Some(12));
    }

    /// V116-26 The owner's log: "ShopBundles failed: parse: invalid length 24, expected fewer
    /// elements in array". Twitch sends `gifting.community` as a list; 24 entries (one null) parse.
    #[test]
    fn v116_26_community_as_a_list_of_24() {
        let text = std::fs::read_to_string(format!("{}/tests/fixtures/subs/bundles_24.json", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["data"]["user"]["subscriptionProducts"][0]["gifting"]["community"].as_array().unwrap().len(), 24);
        let (s, f) = shop_of(true, with(3, &text));
        assert!(f.is_empty(), "{f:?}");
        assert!(s.unread.is_empty());
        let t1 = s.tiers.iter().find(|t| t.product_id == "404919824").unwrap();
        let c = t1.community.as_ref().unwrap();
        assert_eq!((c.min, c.max), (1, 100));
        assert_eq!(c.price.as_ref().map(|p| (p.currency.as_str(), p.total)), Some(("CHF", 599)));
        assert_eq!(c.deals.iter().map(|d| (d.min, d.percent)).collect::<Vec<_>>(), [(20, 5), (50, 10)], "each deal once");
        assert_eq!(t1.can_gift, Some(true));
        // The one-object shape (older captures, the mock) still reads.
        let one: Communities = serde_json::from_value(json!({"offer": null})).unwrap();
        assert_eq!(one.0.len(), 1);
        let none: Communities = serde_json::from_value(Value::Null).unwrap();
        assert!(none.0.is_empty());
    }

    #[test]
    fn users_parse() {
        let v = json!({"searchUsers":{"edges":[{"node":{"id":"1","login":"a","displayName":"A","profileImageURL":null}},{"node":null}]}});
        assert_eq!(parse_users(&v).len(), 1);
    }

    /// V116-SG9 The app reads; buying stays on Twitch's page. Fails if a buying operation
    /// or any mutation appears in this module, or a new mutation in `subs.rs`.
    #[test]
    fn no_buying_operations() {
        let shop = include_str!("sub_shop.rs");
        let subs = include_str!("subs.rs");
        let banned = [
            "purchaseOffer",
            "initiatePendingPurchaseOffer",
            "setPaymentMethod",
            "cancelSubscriptionGift",
            "redeemSubToken",
            "giftTheme",
        ];
        // Only this test's own lines name them.
        let code: String = shop.split("mod tests").next().unwrap().to_owned();
        for b in banned {
            assert!(!code.contains(b), "sub_shop.rs names {b}");
            assert!(!subs.contains(b), "subs.rs names {b}");
        }
        for m in ["mutation(", "mutation {", "mutation{", "mutation "] {
            assert!(!code.contains(m), "sub_shop.rs has a mutation");
        }
        let known = ["useChatNotificationToken", "spendSubscriptionCredit", "doNotRenewSubscription"];
        let found: Vec<&str> = subs
            .match_indices("\"mutation")
            .map(|(i, _)| {
                let rest = &subs[i..];
                known.iter().copied().find(|k| rest[..rest.len().min(160)].contains(k)).unwrap_or("unknown")
            })
            .collect();
        assert_eq!(found, known, "subs.rs mutations changed");
    }
}
