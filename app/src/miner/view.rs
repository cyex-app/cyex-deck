//! V114-23 The Drops view: the running campaigns for games, the account's progress per
//! drop and what it already earned. A read of the account's inventory and the campaign
//! list, kept 60 s so opening the view again isn't another read. It never starts mining
//! and works with the miner off; a claim here is the same call the miner's claims use.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use cyex_twitch::gql::drops::{Campaign, Drop as RawDrop, Inventory};
use serde::Serialize;
use tauri::AppHandle;
use ts_rs::TS;

use super::log::{self, LogKind};
use super::{gql_auth, http, now_ms};

/// How long a read stands before the next open asks Twitch again.
const AGE: Duration = Duration::from_secs(60);
/// Allowed channels listed per campaign; the rest are counted.
const CHANNELS_SHOWN: usize = 6;
/// Earned rewards kept for the history.
const HISTORY_MAX: usize = 100;

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DropsView {
    /// Running campaigns, your games first, then by end date.
    pub campaigns: Vec<DropsCampaign>,
    /// Campaigns the account has progress in.
    pub inventory: Vec<DropsInventory>,
    pub history: Vec<DropsHistory>,
    /// Unix ms of the read.
    #[ts(type = "number")]
    pub read_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DropsCampaign {
    pub id: String,
    pub name: String,
    pub game: Option<String>,
    pub game_id: Option<String>,
    pub art: Option<String>,
    /// Unix seconds; 0 when Twitch didn't say.
    #[ts(type = "number")]
    pub ends_at: i64,
    /// Channel logins it is limited to (first few); empty means any channel.
    pub channels: Vec<String>,
    /// Allowed channels past the ones listed.
    pub more_channels: u32,
    pub drops: Vec<DropsDrop>,
    pub link_url: Option<String>,
    /// False when the game account isn't linked; None when Twitch didn't say.
    pub linked: Option<bool>,
    /// The account has progress in it or has its game account linked.
    pub mine: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DropsDrop {
    pub id: String,
    pub name: String,
    pub image: Option<String>,
    /// Minutes of watching it needs; 0 for subs-only ones.
    pub required: u32,
    pub subs: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DropsInventory {
    pub id: String,
    pub name: String,
    pub game: Option<String>,
    pub art: Option<String>,
    #[ts(type = "number")]
    pub ends_at: i64,
    pub link_url: Option<String>,
    pub linked: Option<bool>,
    pub drops: Vec<InventoryDrop>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InventoryDrop {
    pub id: String,
    pub name: String,
    pub image: Option<String>,
    pub minutes: u32,
    pub required: u32,
    /// Set when it is earned and can be claimed.
    pub instance: Option<String>,
    pub claimed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DropsHistory {
    pub name: String,
    pub image: Option<String>,
    pub game: Option<String>,
    /// Unix seconds; 0 when unknown.
    #[ts(type = "number")]
    pub at: i64,
}

struct Cached {
    at: Instant,
    account: String,
    view: DropsView,
}

static CACHE: Mutex<Option<Cached>> = Mutex::new(None);

fn cache() -> std::sync::MutexGuard<'static, Option<Cached>> {
    CACHE.lock().unwrap_or_else(|p| p.into_inner())
}

/// The account the view reads for: the mining one, else the one picked in the miner
/// settings, else the default.
fn account(app: &AppHandle) -> Option<String> {
    super::status(app)
        .account
        .or_else(|| super::settings(app).account)
        .or_else(|| crate::auth::accounts(app).default_id)
}

/// The view, from the cache while it is under a minute old and for the same account.
pub async fn read(app: &AppHandle, force: bool) -> Result<DropsView, String> {
    let account = account(app).ok_or("Sign in first.")?;
    if !force
        && let Some(c) = cache().as_ref()
        && c.account == account
        && c.at.elapsed() < AGE
    {
        return Ok(c.view.clone());
    }
    let (token, client_id) = crate::auth::gql_token(app, &account).ok_or("This account needs the full sign-in.")?;
    let http = http(app);
    let auth = gql_auth(&token, &client_id);
    let inv = super::source::inventory_view(app, &http, auth)
        .await
        .map_err(|e| read_error(&e))?;
    let ids = super::source::dashboard(app, &http, auth).await.map_err(|e| read_error(&e))?;
    let campaigns = if ids.is_empty() {
        Vec::new()
    } else {
        super::source::details_view(app, &http, auth, &account, &ids)
            .await
            .map_err(|e| read_error(&e))?
    };
    let view = build(campaigns, inv, now_ms() / 1000, now_ms());
    *cache() = Some(Cached { at: Instant::now(), account, view: view.clone() });
    Ok(view)
}

fn read_error(e: &cyex_twitch::Error) -> String {
    eprintln!("miner: drops view: {e}");
    if cyex_twitch::gql::drops::both_refused(e) {
        "Twitch turned the drops request down.".into()
    } else {
        "Couldn’t read the drops.".into()
    }
}

/// V114-23 The account that claims `instance`: the one the view was read with when it lists
/// that drop (the mining account may have changed since), else `now`.
fn claim_account(cached: Option<&Cached>, instance: &str, now: Option<String>) -> Option<String> {
    cached
        .filter(|c| c.view.inventory.iter().flat_map(|i| &i.drops).any(|d| d.instance.as_deref() == Some(instance)))
        .map(|c| c.account.clone())
        .or(now)
}

/// Claims one earned drop. False when Twitch said no (usually the game account isn't linked).
pub async fn claim(app: &AppHandle, instance: &str) -> Result<bool, String> {
    let account = claim_account(cache().as_ref(), instance, account(app)).ok_or("Sign in first.")?;
    let (token, client_id) = crate::auth::gql_token(app, &account).ok_or("This account needs the full sign-in.")?;
    let http = http(app);
    let ok = super::source::claim(app, &http, gql_auth(&token, &client_id), instance)
        .await
        .map_err(|e| read_error(&e).replace("read", "claim"))?;
    if ok {
        let name = cache().as_ref().and_then(|c| {
            c.view
                .inventory
                .iter()
                .flat_map(|i| &i.drops)
                .find(|d| d.instance.as_deref() == Some(instance))
                .map(|d| d.name.clone())
        });
        log::add(app, LogKind::Drop, None, format!("Claimed the drop “{}”.", name.unwrap_or_default()));
        // The next open reads again.
        *cache() = None;
    }
    Ok(ok)
}

/// Builds the view from the two reads. `now` is unix seconds.
pub fn build(campaigns: Vec<Campaign>, inv: Inventory, now: i64, now_ms: i64) -> DropsView {
    let mine_games: HashSet<&str> = inv.campaigns.iter().filter_map(|c| c.game_id.as_deref()).collect();
    let mut running: Vec<DropsCampaign> = campaigns
        .into_iter()
        .filter(|c| c.extra.status.as_deref().is_none_or(|s| s == "ACTIVE"))
        .filter(|c| c.ends_at == 0 || c.ends_at > now)
        .map(|c| {
            let mine = c.extra.linked == Some(true) || c.game_id.as_deref().is_some_and(|g| mine_games.contains(g));
            let more = c.allowed.len().saturating_sub(CHANNELS_SHOWN) as u32;
            DropsCampaign {
                channels: c.allowed.iter().take(CHANNELS_SHOWN).map(|a| a.login.clone()).collect(),
                more_channels: more,
                drops: c.drops.iter().map(drop_of).collect(),
                art: c.extra.game_art.or(c.extra.image),
                link_url: c.extra.link_url,
                linked: c.extra.linked,
                game_id: c.game_id,
                game: c.game,
                ends_at: c.ends_at,
                id: c.id,
                name: c.name,
                mine,
            }
        })
        .collect();
    running.sort_by_key(|c| (!c.mine, if c.ends_at == 0 { i64::MAX } else { c.ends_at }));

    let mut history: Vec<DropsHistory> = inv
        .history
        .iter()
        .map(|e| DropsHistory { name: e.name.clone(), image: e.image.clone(), game: None, at: e.at })
        .collect();
    if history.is_empty() {
        // Twitch sent no names for the earned list: the claimed drops of these campaigns stand in.
        history = inv
            .campaigns
            .iter()
            .flat_map(|c| c.drops.iter().filter(|d| d.claimed).map(move |d| (c, d)))
            .map(|(c, d)| DropsHistory { name: d.name.clone(), image: d.image.clone(), game: c.game.clone(), at: 0 })
            .collect();
    }
    history.truncate(HISTORY_MAX);

    let inventory = inv
        .campaigns
        .iter()
        .filter(|c| !c.drops.is_empty())
        .map(|c| DropsInventory {
            id: c.id.clone(),
            name: c.name.clone(),
            game: c.game.clone(),
            art: c.extra.game_art.clone().or_else(|| c.extra.image.clone()),
            ends_at: c.ends_at,
            link_url: c.extra.link_url.clone(),
            linked: c.extra.linked,
            drops: c
                .drops
                .iter()
                .map(|d| InventoryDrop {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    image: d.image.clone(),
                    minutes: d.watched_minutes,
                    required: d.required_minutes,
                    instance: d.claimable().then(|| d.instance_id.clone()).flatten(),
                    claimed: d.claimed,
                })
                .collect(),
        })
        .collect();
    DropsView { campaigns: running, inventory, history, read_at: now_ms }
}

fn drop_of(d: &RawDrop) -> DropsDrop {
    DropsDrop {
        id: d.id.clone(),
        name: d.name.clone(),
        image: d.image.clone(),
        required: d.required_minutes,
        subs: d.required_subs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v114_23_a_claim_uses_the_account_the_view_was_read_with() {
        let view = DropsView {
            campaigns: Vec::new(),
            inventory: vec![DropsInventory {
                id: "c".into(),
                name: "C".into(),
                game: None,
                art: None,
                ends_at: 0,
                link_url: None,
                linked: None,
                drops: vec![InventoryDrop {
                    id: "d".into(),
                    name: "D".into(),
                    image: None,
                    minutes: 10,
                    required: 10,
                    instance: Some("inst".into()),
                    claimed: false,
                }],
            }],
            history: Vec::new(),
            read_at: 0,
        };
        let cached = Cached { at: Instant::now(), account: "read-with".into(), view };
        assert_eq!(claim_account(Some(&cached), "inst", Some("other".into())).as_deref(), Some("read-with"));
        // A drop the view doesn't list, or no view: the current account.
        assert_eq!(claim_account(Some(&cached), "nope", Some("other".into())).as_deref(), Some("other"));
        assert_eq!(claim_account(None, "inst", Some("other".into())).as_deref(), Some("other"));
        assert_eq!(claim_account(None, "inst", None), None);
    }
    use cyex_twitch::gql::drops::{Allowed, CampaignExtra, Earned};

    fn drop(id: &str, need: u32, got: u32, instance: Option<&str>, claimed: bool) -> RawDrop {
        RawDrop {
            id: id.into(),
            name: format!("Drop {id}"),
            image: None,
            benefit_id: None,
            badge: false,
            required_subs: 0,
            starts_at: 0,
            ends_at: 0,
            required_minutes: need,
            watched_minutes: got,
            instance_id: instance.map(Into::into),
            claimed,
        }
    }

    fn campaign(id: &str, game: &str, ends: i64, status: &str, linked: Option<bool>) -> Campaign {
        Campaign {
            id: id.into(),
            name: format!("Campaign {id}"),
            game: Some(game.into()),
            game_id: Some(game.into()),
            game_slug: None,
            allowed: Vec::new(),
            starts_at: 0,
            ends_at: ends,
            drops: vec![drop("1", 60, 0, None, false)],
            extra: CampaignExtra {
                status: Some(status.into()),
                linked,
                game_art: Some(format!("{game}.jpg")),
                ..Default::default()
            },
        }
    }

    #[test]
    fn v114_23_only_running_campaigns_show_and_your_games_come_first() {
        let mut inv = Inventory::default();
        inv.campaigns.push(campaign("i", "rust", 900, "ACTIVE", None));
        let list = vec![
            campaign("late", "chess", 5_000, "ACTIVE", Some(false)),
            campaign("old", "chess", 50, "ACTIVE", None),
            campaign("dead", "chess", 5_000, "EXPIRED", None),
            campaign("soon", "chess", 2_000, "ACTIVE", Some(false)),
            campaign("rust", "rust", 9_000, "ACTIVE", None),
            campaign("linked", "doom", 8_000, "ACTIVE", Some(true)),
        ];
        let v = build(list, inv, 100, 7);
        let ids: Vec<&str> = v.campaigns.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["linked", "rust", "soon", "late"]);
        assert!(v.campaigns[0].mine && !v.campaigns[2].mine);
        assert_eq!(v.campaigns[0].art.as_deref(), Some("doom.jpg"));
        assert_eq!(v.read_at, 7);
    }

    #[test]
    fn v114_23_channels_are_capped_and_counted() {
        let mut c = campaign("a", "g", 0, "ACTIVE", None);
        c.allowed = (0..9).map(|i| Allowed { id: i.to_string(), login: format!("ch{i}") }).collect();
        let v = build(vec![c], Inventory::default(), 100, 0);
        assert_eq!(v.campaigns[0].channels.len(), CHANNELS_SHOWN);
        assert_eq!(v.campaigns[0].more_channels, 3);
    }

    #[test]
    fn v114_23_inventory_marks_claimable_drops_and_history_falls_back() {
        let mut c = campaign("i", "rust", 900, "ACTIVE", None);
        c.drops = vec![
            drop("a", 60, 60, Some("inst"), false),
            drop("b", 120, 30, None, false),
            drop("c", 10, 10, Some("old"), true),
        ];
        let inv = Inventory { campaigns: vec![c], ..Default::default() };
        let v = build(Vec::new(), inv, 100, 0);
        let d = &v.inventory[0].drops;
        assert_eq!(d[0].instance.as_deref(), Some("inst"));
        assert_eq!(d[1].instance, None);
        assert!(d[2].claimed && d[2].instance.is_none());
        // No named earned list: the claimed drop stands in.
        assert_eq!(v.history.len(), 1);
        assert_eq!(v.history[0].name, "Drop c");
        // A named list wins.
        let inv = Inventory {
            history: vec![Earned { id: "x".into(), name: "Hat".into(), image: None, at: 5 }],
            ..Default::default()
        };
        assert_eq!(build(Vec::new(), inv, 100, 0).history[0].name, "Hat");
    }

    #[test]
    fn v114_23_a_cache_under_a_minute_old_stands() {
        assert!(AGE >= Duration::from_secs(60));
    }
}
