//! Playback (1.1, 1.2) wired to Tauri: one session per player, its playlists served to
//! hls.js over `cyexhls://` (`protocol.rs`). Sessions nobody asked about for a while are
//! dropped, so a closed window can't leave one behind.

pub mod blank;
pub mod clip_save;
pub mod clips;
mod device;
pub mod log;
#[cfg(feature = "mocks")]
pub mod mock;
pub mod positions;
mod protocol;
pub mod proxy;
pub mod replay;

pub use protocol::{SCHEME, handle};

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cyex_player::fetch::{SignIn, Twitch};
use cyex_player::live::{AdState, Live, Options};
use cyex_player::replay::{Replay, Shared};
use cyex_player::vod::Vod;
use cyex_settings::Partition;
use cyex_settings::schema::{Player, random_id};
use cyex_twitch::Http;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::auth::{Auth, gql_token};
use crate::settings::Settings;

const AD_EVENT: &str = "player:ads";
/// hls.js polls a live playlist every 2 s; a paused VOD asks for nothing.
const LIVE_IDLE: Duration = Duration::from_secs(60);
const VOD_IDLE: Duration = Duration::from_secs(4 * 3600);

pub struct Players {
    http: Http,
    device_id: String,
    /// P10 The ad-block proxy's client, when one is set.
    proxy: Mutex<Option<Http>>,
    sessions: Mutex<HashMap<String, Session>>,
    /// V108-N24 Each live player's replay by its key, with the channel it's of. Kept while a
    /// session of that player is.
    replays: Mutex<HashMap<String, (String, Shared)>>,
    pub positions: positions::Positions,
}

#[derive(Clone)]
pub enum Kind {
    Live(Arc<Live<Twitch>>),
    Vod(Arc<Vod<Twitch>>),
}

struct Session {
    kind: Kind,
    /// The window playing it: ad breaks are told there.
    window: String,
    used: Instant,
    ad: AdState,
    /// V110-U57 When the cut-out break ends as last told (the countdown runs in the window).
    ad_ends: Option<Instant>,
    /// W1 A live stream's channel and the account watching it.
    live: Option<(String, Option<String>)>,
    /// V108-N24 The player's replay key.
    replay: Option<String>,
    /// V114-45 The master fetch started at open; stopped with the session.
    warm: Option<tauri::async_runtime::JoinHandle<()>>,
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(task) = self.warm.take() {
            task.abort();
        }
    }
}

/// What a player loads: `url` is the master playlist for hls.js, `audio` the one with
/// only the sound (P1).
#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlayerSession {
    pub id: String,
    pub url: String,
    pub audio: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdChanged<'a> {
    id: &'a str,
    state: AdState,
    /// V110-U57 Ms left of a cut-out break, when the playlist says.
    left_ms: Option<u64>,
}

pub fn init(app: &AppHandle) {
    let dir = crate::paths::config(app).ok();
    app.manage(Players {
        http: app.state::<Auth>().http.clone(),
        device_id: device::id(app),
        proxy: Mutex::new(proxy::load().and_then(|u| proxy::client(&u))),
        sessions: Mutex::default(),
        replays: Mutex::default(),
        positions: positions::Positions::load(dir.map(|d| d.join("vod-positions.json"))),
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let now = Instant::now();
            lock(&app).retain(|_, s| {
                let idle = match s.kind {
                    Kind::Live(_) => LIVE_IDLE,
                    Kind::Vod(_) => VOD_IDLE,
                };
                now.duration_since(s.used) < idle
            });
            prune_replays(&app);
        }
    });
}

fn players(app: &AppHandle) -> tauri::State<'_, Players> {
    app.state::<Players>()
}

fn lock(app: &AppHandle) -> MutexGuard<'_, HashMap<String, Session>> {
    app.state::<Players>()
        .inner()
        .sessions
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

/// D19 Plays with `account`'s GQL sign-in when it has one, read fresh on each use.
fn fetch(app: &AppHandle, account: Option<&str>) -> Twitch {
    let p = players(app);
    let sign_in: Option<SignIn> = account.map(|id| {
        let (app, id) = (app.clone(), id.to_owned());
        Arc::new(move || gql_token(&app, &id)) as SignIn
    });
    Twitch {
        http: p.http.clone(),
        proxy: p.proxy.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        device_id: p.device_id.clone(),
        sign_in,
        #[cfg(feature = "mocks")]
        mock: mock::base(app),
    }
}

/// A live stream for a player in `window`, with the ad settings of the moment. `replay`:
/// the player's key, so what it plays is kept for going back (V108-N24); the same key keeps
/// the same replay across the player's sessions while the channel stays.
pub fn open_live(app: &AppHandle, window: &str, login: &str, account: Option<&str>, replay: Option<&str>) -> PlayerSession {
    let s: Player = app.state::<Settings>().read(Partition::Player);
    let options = Options {
        // L153 No prefetch segments where the media stack can't take them (the page loads whole).
        low_latency: s.low_latency && crate::sys::media::low_latency_works(),
        block_ads: s.block_ads,
    };
    let login = login.to_ascii_lowercase();
    let mut live = Live::new(fetch(app, account), &login, options);
    let key = replay.filter(|_| s.replay_minutes > 0).map(str::to_owned);
    if let Some(k) = &key {
        live = live.with_replay(replay_ring(app, k, &login, s.replay_minutes));
    }
    let who = Some((login, account.map(str::to_owned)));
    let live = Arc::new(live);
    // V114-45 Token and usher start now, not when hls.js gets to asking for the master.
    let warm = {
        let live = live.clone();
        tauri::async_runtime::spawn(async move { live.prefetch().await })
    };
    open(app, window, Kind::Live(live), "live", who, key, Some(warm))
}

/// V108-N24 The replay for `key`: the one there for this channel, else a new one.
fn replay_ring(app: &AppHandle, key: &str, login: &str, minutes: u8) -> Shared {
    let p = players(app);
    let mut rings = p.replays.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((l, ring)) = rings.get(key)
        && l == login
    {
        ring.lock().unwrap_or_else(|p| p.into_inner()).set_minutes(minutes);
        return ring.clone();
    }
    let ring = Replay::shared(minutes);
    rings.insert(key.to_owned(), (login.to_owned(), ring.clone()));
    ring
}

/// V108-N24 Replays no session uses anymore go.
fn prune_replays(app: &AppHandle) {
    let keys: Vec<String> = lock(app).values().filter_map(|s| s.replay.clone()).collect();
    players(app)
        .replays
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .retain(|k, _| keys.contains(k));
}

pub fn open_vod(app: &AppHandle, window: &str, id: &str, account: Option<&str>) -> PlayerSession {
    let vod = Vod::new(fetch(app, account), id);
    open(app, window, Kind::Vod(Arc::new(vod)), "vod", None, None, None)
}

/// W1 Live streams playing now (hls.js asked for their playlist in the last 15 s), as
/// (login, account), once each.
pub fn playing_live(app: &AppHandle) -> Vec<(String, Option<String>)> {
    let now = Instant::now();
    let mut out: Vec<(String, Option<String>)> = lock(app)
        .values()
        .filter(|s| now.duration_since(s.used) < Duration::from_secs(15))
        .filter_map(|s| s.live.clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// V103-07 A live player of `login` plays now, in any window, as any account.
pub fn plays(app: &AppHandle, login: &str) -> bool {
    let login = login.to_ascii_lowercase();
    playing_live(app).iter().any(|(l, _)| *l == login)
}

fn open(
    app: &AppHandle,
    window: &str,
    kind: Kind,
    path: &str,
    live: Option<(String, Option<String>)>,
    replay: Option<String>,
    warm: Option<tauri::async_runtime::JoinHandle<()>>,
) -> PlayerSession {
    let id = random_id();
    lock(app).insert(
        id.clone(),
        Session {
            kind,
            window: window.to_owned(),
            used: Instant::now(),
            ad: AdState::None,
            ad_ends: None,
            live,
            replay,
            warm,
        },
    );
    let base = format!("{}{path}/{id}/", protocol::base());
    PlayerSession {
        url: format!("{base}master.m3u8"),
        audio: format!("{base}audio.m3u8"),
        id,
    }
}

/// V116-40 The channel a live session plays (lower case), for the stall log.
pub fn live_login(app: &AppHandle, id: &str) -> Option<String> {
    lock(app).get(id)?.live.as_ref().map(|(l, _)| l.clone())
}

pub fn close(app: &AppHandle, id: &str) {
    lock(app).remove(id);
    prune_replays(app);
}

/// P10 Sets or clears the proxy. New players use it.
pub fn set_proxy(app: &AppHandle, url: Option<&str>) -> Result<(), String> {
    let client = proxy::save(url)?;
    *players(app).proxy.lock().unwrap_or_else(|e| e.into_inner()) = client;
    Ok(())
}

/// The session for a request, marked as used.
pub(crate) fn session(app: &AppHandle, id: &str) -> Option<Kind> {
    let mut sessions = lock(app);
    let s = sessions.get_mut(id)?;
    s.used = Instant::now();
    Some(s.kind.clone())
}

/// V108-N24 The session, not marked as used: reading its replay's range isn't playing.
pub(crate) fn peek(app: &AppHandle, id: &str) -> Option<Kind> {
    lock(app).get(id).map(|s| s.kind.clone())
}

/// Tells the player's window when a break starts or ends, and (V110-U57) how long a cut-out
/// one still runs once that moves by more than a few seconds.
pub(crate) fn set_ad(app: &AppHandle, id: &str, state: AdState, left_ms: Option<u64>) {
    let now = Instant::now();
    let ends = left_ms.map(|ms| now + Duration::from_millis(ms));
    let window = {
        let mut sessions = lock(app);
        let Some(s) = sessions.get_mut(id) else { return };
        if s.ad == state && !ad_end_moved(s.ad_ends, ends) {
            return;
        }
        s.ad = state;
        s.ad_ends = ends;
        s.window.clone()
    };
    let _ = app.emit_to(window.as_str(), AD_EVENT, AdChanged { id, state, left_ms });
}

/// V110-U57 The announced end moved: appeared, went, or shifted by over 3 s (a pod's next ad).
fn ad_end_moved(old: Option<Instant>, new: Option<Instant>) -> bool {
    match (old, new) {
        (None, None) => false,
        (Some(a), Some(b)) => a.max(b) - a.min(b) > Duration::from_secs(3),
        _ => true,
    }
}

#[cfg(test)]
mod ad_tests {
    use super::*;

    #[test]
    fn ad_end_moves_past_three_seconds() {
        let t = Instant::now();
        let at = |s| Some(t + Duration::from_secs(s));
        assert!(!ad_end_moved(None, None));
        assert!(ad_end_moved(None, at(30)));
        assert!(ad_end_moved(at(30), None));
        assert!(!ad_end_moved(at(30), at(32)));
        assert!(ad_end_moved(at(30), at(45)));
    }
}
