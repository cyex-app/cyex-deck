//! 1.6 Who each account follows, for home and the switcher. Fetched when asked and kept
//! in memory: the whole list again after 15 minutes, live status after a minute.
//! V115-L1 Live alerts' minute read of the same account counts as that live check.
//! V115-L2 Home asks for what changed since the version it holds.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use cyex_settings::Partition;
use cyex_settings::schema::Accounts;
use cyex_twitch::gql::{self, ChannelCard};
use cyex_twitch::{Http, helix};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;
use ts_rs::TS;

use crate::auth::{Auth, gql_token, helix_token};
use crate::settings::Settings;

const LIST_AGE: Duration = Duration::from_secs(15 * 60);
const LIVE_AGE: Duration = Duration::from_secs(50);
const HELIX_SCOPE: &str = "user:read:follows";
const NO_SIGN_IN: &str = "Sign in to see who you follow.";

#[derive(Default)]
pub struct Follows {
    /// By account user id.
    lists: Mutex<HashMap<String, Cached>>,
}

/// V115-L2 Versions count up across every account's list, so one list's version never means
/// another's state.
static VERSIONS: AtomicU64 = AtomicU64::new(0);

fn next_version() -> u64 {
    VERSIONS.fetch_add(1, Ordering::Relaxed) + 1
}

struct Cached {
    channels: Vec<ChannelCard>,
    listed: Instant,
    checked: Instant,
    /// V115-L1 Takes live status read elsewhere for this account (not a test build's mock list).
    shared: bool,
    /// V115-L2 The list's version; the oldest version a change can be told from (older ones get
    /// the whole list); the version each card and the order last changed at.
    version: u64,
    base: u64,
    stamps: HashMap<String, u64>,
    order_at: u64,
}

/// V115-L2 What Home gets on its minute: the list, the cards that changed, or nothing new.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum FollowsUpdate {
    Full {
        #[ts(type = "number")]
        version: u64,
        cards: Vec<ChannelCard>,
    },
    /// The cards that changed since the version asked about, and every id in order when the
    /// order changed (a card not in it is gone).
    Changed {
        #[ts(type = "number")]
        version: u64,
        order: Option<Vec<String>>,
        cards: Vec<ChannelCard>,
    },
    Unchanged {
        #[ts(type = "number")]
        version: u64,
    },
}

impl Cached {
    /// A list fetched whole. After `prev` (the same account's last list), cards and order that
    /// stayed keep their stamps, so a page on an older version still gets only the changes.
    fn new(channels: Vec<ChannelCard>, now: Instant, shared: bool, prev: Option<&Cached>) -> Self {
        let Some(prev) = prev else {
            let version = next_version();
            let stamps = channels.iter().map(|c| (c.id.clone(), version)).collect();
            return Self { channels, listed: now, checked: now, shared, version, base: version, stamps, order_at: version };
        };
        let mut fresh = Self {
            channels: Vec::new(),
            listed: now,
            checked: now,
            shared,
            version: prev.version,
            base: prev.base,
            stamps: prev.stamps.clone(),
            order_at: prev.order_at,
        };
        fresh.replace(&prev.channels, channels);
        fresh
    }

    /// Swaps in a whole new list, stamping what differs from `old`.
    fn replace(&mut self, old: &[ChannelCard], channels: Vec<ChannelCard>) {
        let (changed, reordered) = diff(old, &channels);
        self.channels = channels;
        self.stamp(changed, reordered);
    }

    /// Fresh live status merged in (see [`merge`]), read at `at`.
    fn merge_live(&mut self, live: Vec<ChannelCard>, at: Instant) {
        let (changed, reordered) = merge(&mut self.channels, live);
        self.stamp(changed, reordered);
        self.checked = at;
    }

    /// V115-L2 A new version when anything changed.
    fn stamp(&mut self, changed: Vec<String>, reordered: bool) {
        if changed.is_empty() && !reordered {
            return;
        }
        let v = next_version();
        self.version = v;
        for id in changed {
            self.stamps.insert(id, v);
        }
        if reordered {
            self.order_at = v;
            let ids: std::collections::HashSet<&str> = self.channels.iter().map(|c| c.id.as_str()).collect();
            self.stamps.retain(|id, _| ids.contains(id.as_str()));
        }
    }

    /// The live status is [`LIVE_AGE`] old: read it again (V115-L1 whoever read it last).
    fn live_due(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.checked) >= LIVE_AGE
    }

    fn full(&self) -> FollowsUpdate {
        FollowsUpdate::Full { version: self.version, cards: self.channels.clone() }
    }

    /// V115-L2 What a page holding version `have` of this list needs.
    fn since(&self, have: Option<u64>) -> FollowsUpdate {
        let version = self.version;
        match have {
            Some(v) if v == version => FollowsUpdate::Unchanged { version },
            Some(v) if v >= self.base && v < version => FollowsUpdate::Changed {
                version,
                order: (self.order_at > v).then(|| self.channels.iter().map(|c| c.id.clone()).collect()),
                cards: self
                    .channels
                    .iter()
                    .filter(|c| self.stamps.get(&c.id).is_none_or(|s| *s > v))
                    .cloned()
                    .collect(),
            },
            _ => self.full(),
        }
    }
}

/// V115-L2 The ids of `new`'s cards that aren't in `old` as they are, and whether the order of
/// ids changed.
fn diff(old: &[ChannelCard], new: &[ChannelCard]) -> (Vec<String>, bool) {
    let by_id: HashMap<&str, &ChannelCard> = old.iter().map(|c| (c.id.as_str(), c)).collect();
    let changed = new.iter().filter(|c| by_id.get(c.id.as_str()).copied() != Some(*c)).map(|c| c.id.clone()).collect();
    let reordered = old.len() != new.len() || old.iter().zip(new).any(|(a, b)| a.id != b.id);
    (changed, reordered)
}

/// Where an account's follows come from. Helix is Twitch's documented API, so it goes
/// first when the account has it.
enum Source {
    Helix {
        token: String,
        client_id: String,
        user_id: String,
    },
    Gql {
        token: String,
        client_id: String,
    },
}

impl Source {
    fn of(app: &AppHandle, account: &str) -> Option<Self> {
        let accounts: Accounts = app.state::<Settings>().read(Partition::Accounts);
        let scoped = accounts
            .get(account)
            .and_then(|a| a.helix.as_ref())
            .is_some_and(|m| m.scopes.iter().any(|s| s == HELIX_SCOPE));
        if scoped && let Some((token, client_id)) = helix_token(app, account) {
            return Some(Source::Helix {
                token,
                client_id,
                user_id: account.to_owned(),
            });
        }
        gql_token(app, account).map(|(token, client_id)| Source::Gql { token, client_id })
    }

    async fn all(&self, http: &Http) -> cyex_twitch::Result<Vec<ChannelCard>> {
        match self {
            Source::Helix {
                token,
                client_id,
                user_id,
            } => {
                let auth = crate::auth::helix_auth(token, client_id);
                let ids = helix::followed_ids(http, auth, user_id).await?;
                gql::cards(http, &ids).await
            }
            Source::Gql { token, client_id } => {
                let auth = crate::auth::gql_auth(token, client_id);
                let ids = gql::followed_ids(http, auth).await?.unwrap_or_default();
                gql::cards(http, &ids).await
            }
        }
    }

    async fn live(&self, http: &Http) -> cyex_twitch::Result<Vec<ChannelCard>> {
        match self {
            Source::Helix {
                token,
                client_id,
                user_id,
            } => {
                let auth = crate::auth::helix_auth(token, client_id);
                let ids = helix::followed_live_ids(http, auth, user_id).await?;
                gql::cards(http, &ids).await
            }
            Source::Gql { token, client_id } => {
                let auth = crate::auth::gql_auth(token, client_id);
                Ok(gql::followed_live(http, auth).await?.unwrap_or_default())
            }
        }
    }
}

/// The account's follows, live ones up to a minute old. `force` refetches the list.
pub async fn follows(app: &AppHandle, account: &str, force: bool) -> Result<Vec<ChannelCard>, String> {
    load(app, account, force, |c| c.channels.clone()).await
}

/// V115-L2 [`follows`] for a page that holds version `have` of the list: only what changed
/// since. `force` (and a page with nothing) gets the whole list.
pub async fn update(app: &AppHandle, account: &str, force: bool, have: Option<u64>) -> Result<FollowsUpdate, String> {
    load(app, account, force, |c| if force { c.full() } else { c.since(have) }).await
}

/// V115-L1 Live alerts read this account's live follows (GQL `followedLiveUsers`, the cards
/// Home's own check reads) at `at`: the kept list takes them as its live check, so Home's next
/// minute asks Twitch only once they are [`LIVE_AGE`] old, as before. Nothing kept, a list due
/// again anyway, or a newer check already in: nothing happens.
pub fn note_live(app: &AppHandle, account: &str, live: Vec<ChannelCard>, at: Instant) {
    let Some(state) = app.try_state::<Follows>() else { return };
    // Never waits: a list being fetched right now is fresher anyway, and alerts go on at once.
    if let Ok(mut lists) = state.lists.try_lock() {
        note(&mut lists, account, live, at);
    }
}

/// [`note_live`] on the lists by account. Whether the account's list took it.
fn note(lists: &mut HashMap<String, Cached>, account: &str, live: Vec<ChannelCard>, at: Instant) -> bool {
    let Some(c) = lists.get_mut(account) else { return false };
    let takes = c.shared && at.saturating_duration_since(c.listed) < LIST_AGE && at > c.checked;
    if takes {
        c.merge_live(live, at);
    }
    takes
}

/// The kept list, brought up to date as [`follows`] says, handed to `answer`.
async fn load<R>(app: &AppHandle, account: &str, force: bool, answer: impl FnOnce(&Cached) -> R) -> Result<R, String> {
    let http = app.state::<Auth>().http.clone();
    let source = Source::of(app, account).ok_or(NO_SIGN_IN)?;
    let state = app.state::<Follows>();
    let mut lists = state.lists.lock().await;
    let now = Instant::now();
    if !force && let Some(c) = lists.get_mut(account).filter(|c| now - c.listed < LIST_AGE) {
        if c.live_due(now) {
            match source.live(&http).await {
                Ok(live) => c.merge_live(live, now),
                Err(e) if e.is_network() => return Err(error_text(e)),
                // Twitch's live query is touchy; asking for every channel works too.
                Err(e) => {
                    eprintln!("browse: live follows: {e}");
                    let ids: Vec<String> = c.channels.iter().map(|x| x.id.clone()).collect();
                    let all = gql::cards(&http, &ids).await.map_err(error_text)?;
                    let old = std::mem::take(&mut c.channels);
                    c.replace(&old, all);
                }
            }
            c.checked = now;
        }
        return Ok(answer(c));
    }
    let channels = source.all(&http).await.map_err(error_text)?;
    let fresh = Cached::new(channels, now, http.mock_base().is_none(), lists.get(account));
    let out = answer(&fresh);
    lists.insert(account.to_owned(), fresh);
    Ok(out)
}

/// Fresh live status into the list. Channels missing from `live` went offline; live
/// ones missing from the list were followed since it was fetched. V115-L2 The ids of the
/// cards that changed, and whether the order did.
fn merge(list: &mut Vec<ChannelCard>, live: Vec<ChannelCard>) -> (Vec<String>, bool) {
    let mut live: HashMap<String, ChannelCard> = live.into_iter().map(|c| (c.id.clone(), c)).collect();
    let mut changed = Vec::new();
    for c in list.iter_mut() {
        match live.remove(&c.id) {
            Some(fresh) if *c != fresh => {
                changed.push(c.id.clone());
                *c = fresh;
            }
            Some(_) => {}
            None if c.stream.is_some() => {
                changed.push(c.id.clone());
                c.stream = None;
            }
            None => {}
        }
    }
    let mut added: Vec<ChannelCard> = live.into_values().collect();
    added.sort_by(|a, b| a.login.cmp(&b.login));
    changed.extend(added.iter().map(|c| c.id.clone()));
    let reordered = !added.is_empty();
    list.splice(0..0, added);
    (changed, reordered)
}

pub fn error_text(e: cyex_twitch::Error) -> String {
    if e.is_network() {
        "Couldn’t reach Twitch.".into()
    } else {
        eprintln!("browse: {e}");
        "Twitch didn’t send the list. Try again in a bit.".into()
    }
}

#[cfg(test)]
mod tests {
    use cyex_twitch::gql::LiveStream;

    use super::*;

    fn card(id: &str, live: bool) -> ChannelCard {
        ChannelCard {
            id: id.into(),
            login: id.into(),
            name: id.into(),
            avatar: None,
            stream: live.then(|| LiveStream {
                title: String::new(),
                viewers: 1,
                started_at: "s".into(),
                rerun: false,
                game: None,
                tags: Vec::new(),
            }),
            last_live: Some("s".into()),
            last_game: None,
            last_title: None,
        }
    }

    #[test]
    fn live_status_merges_in() {
        let mut list = vec![card("a", true), card("b", false), card("c", false)];
        merge(&mut list, vec![card("c", true), card("new", true)]);
        let state: Vec<(&str, bool)> = list.iter().map(|c| (c.id.as_str(), c.stream.is_some())).collect();
        assert_eq!(state, [("new", true), ("a", false), ("b", false), ("c", true)]);
        // Offline keeps when it last went live.
        assert_eq!(list[1].last_live.as_deref(), Some("s"));
    }

    fn ids(cards: &[ChannelCard]) -> Vec<&str> {
        cards.iter().map(|c| c.id.as_str()).collect()
    }

    fn viewers(mut c: ChannelCard, n: u32) -> ChannelCard {
        c.stream.as_mut().unwrap().viewers = n;
        c
    }

    #[test]
    fn v115_l2_a_page_gets_only_what_changed() {
        let t0 = Instant::now();
        let mut c = Cached::new(vec![card("a", true), card("b", false), card("c", true)], t0, true, None);
        let v1 = c.version;
        assert!(matches!(c.since(None), FollowsUpdate::Full { ref cards, .. } if cards.len() == 3));
        assert_eq!(c.since(Some(v1)), FollowsUpdate::Unchanged { version: v1 });

        // The same live status again: no new version.
        c.merge_live(vec![card("a", true), card("c", true)], t0);
        assert_eq!(c.version, v1);

        // One viewer count moved, one stream ended: those two only, same order.
        c.merge_live(vec![viewers(card("a", true), 9)], t0);
        let v2 = c.version;
        let FollowsUpdate::Changed { version, order, cards } = c.since(Some(v1)) else { panic!("a change") };
        assert_eq!((version, order, ids(&cards)), (v2, None, vec!["a", "c"]));
        assert_eq!(cards[0].stream.as_ref().unwrap().viewers, 9);

        // A new follow went live: it comes first, the order is sent. From v1 all three changes.
        c.merge_live(vec![viewers(card("a", true), 9), card("new", true)], t0);
        let FollowsUpdate::Changed { order, cards, .. } = c.since(Some(v2)) else { panic!("a change") };
        assert_eq!(order.as_deref(), Some(&["new".to_owned(), "a".into(), "b".into(), "c".into()][..]));
        assert_eq!(ids(&cards), ["new"]);
        let FollowsUpdate::Changed { cards, .. } = c.since(Some(v1)) else { panic!("a change") };
        assert_eq!(ids(&cards), ["new", "a", "c"]);

        // A version from before this list, or one it never had: the whole list.
        assert!(matches!(c.since(Some(v1 - 1)), FollowsUpdate::Full { .. }));
        assert!(matches!(c.since(Some(c.version + 5)), FollowsUpdate::Full { .. }));
        assert!(matches!(c.full(), FollowsUpdate::Full { version, .. } if version == c.version));
    }

    #[test]
    fn v115_l2_a_new_whole_list_keeps_the_stamps_of_what_stayed() {
        let t0 = Instant::now();
        let old = Cached::new(vec![card("a", true), card("b", false)], t0, true, None);
        let v1 = old.version;
        // Same cards: same version, nothing to send.
        let same = Cached::new(vec![card("a", true), card("b", false)], t0, true, Some(&old));
        assert_eq!(same.since(Some(v1)), FollowsUpdate::Unchanged { version: v1 });
        // One unfollowed, one changed: the order and the changed card.
        let next = Cached::new(vec![viewers(card("a", true), 4)], t0, true, Some(&old));
        let FollowsUpdate::Changed { order, cards, .. } = next.since(Some(v1)) else { panic!("a change") };
        assert_eq!((order, ids(&cards)), (Some(vec!["a".to_owned()]), vec!["a"]));
    }

    #[test]
    fn v115_l1_a_shared_live_read_counts_for_its_own_account_only() {
        let t0 = Instant::now();
        let later = t0 + Duration::from_secs(10);
        let mut lists = HashMap::from([
            ("1".to_owned(), Cached::new(vec![card("a", false)], t0, true, None)),
            ("2".to_owned(), Cached::new(vec![card("a", false)], t0, true, None)),
            ("mock".to_owned(), Cached::new(vec![card("a", false)], t0, false, None)),
        ]);
        assert!(note(&mut lists, "1", vec![card("a", true)], later));
        assert!(lists["1"].channels[0].stream.is_some());
        assert_eq!(lists["1"].checked, later);
        // The other account's list didn't hear of it; no list, no effect.
        assert!(lists["2"].channels[0].stream.is_none() && lists["2"].checked == t0);
        assert!(!note(&mut lists, "3", vec![card("a", true)], later));
        // A test build's mock list never takes real reads.
        assert!(!note(&mut lists, "mock", vec![card("a", true)], later));
        // A read older than the last check (or as old) doesn't overwrite it.
        assert!(!note(&mut lists, "1", vec![], later));
        assert!(!note(&mut lists, "1", vec![], t0));
        assert!(lists["1"].channels[0].stream.is_some());
        // A list that is due whole again ignores it.
        assert!(!note(&mut lists, "2", vec![card("a", true)], t0 + LIST_AGE));
    }

    #[test]
    fn v115_l1_home_asks_twitch_only_when_the_shared_read_is_live_age_old() {
        let t0 = Instant::now();
        let mut lists = HashMap::from([("1".to_owned(), Cached::new(vec![card("a", false)], t0, true, None))]);
        let read_at = t0 + Duration::from_secs(60);
        assert!(lists["1"].live_due(read_at));
        assert!(note(&mut lists, "1", vec![card("a", true)], read_at));
        let c = &lists["1"];
        assert!(!c.live_due(read_at + LIVE_AGE - Duration::from_secs(1)));
        assert!(c.live_due(read_at + LIVE_AGE));
    }
}
