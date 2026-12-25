//! V113-21 cyex.tv profile pictures by Twitch user id: asks that come within a moment of each
//! other go out as one lookup of up to 100 (a story row draws many at once). An answer is kept
//! for 10 minutes, so a lapsed subscription's picture goes within that. Off with cyex.tv's
//! cosmetics switch, and while cyex.tv isn't ready.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use cyex_emotes::cyextv::{api::MAX_LOOKUP, avatars};
use cyex_emotes::seventv::api::Avatar;
use cyex_settings::Partition;
use cyex_settings::schema::Chat as ChatSettings;
use cyex_twitch::pace::Lane;
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;

use crate::auth::Auth;
use crate::settings::Settings;

/// Asks gathered into one lookup.
const GATHER: Duration = Duration::from_millis(150);
/// How long an answer (a picture or none) is kept.
const KEEP: Duration = Duration::from_secs(600);
/// Answers kept at most; past this the cache starts over.
const MAX_KEPT: usize = 2_000;

type Reply = oneshot::Sender<Option<Avatar>>;

#[derive(Default)]
pub struct TvAvatars {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    kept: HashMap<String, (Instant, Option<Avatar>)>,
    waiting: HashMap<String, Vec<Reply>>,
    /// A lookup is gathering or running.
    busy: bool,
}

pub fn init(app: &AppHandle) {
    app.manage(TvAvatars::default());
}

fn on(app: &AppHandle) -> bool {
    // V118-98 With the paints or the badges on.
    let c = app.state::<Settings>().read::<ChatSettings>(Partition::Chat);
    cyex_core::CYEXTV_READY && (c.cyextv_cosmetics || c.cyextv_badges)
}

/// The user's cyex.tv picture, if they have one that shows now.
pub async fn avatar(app: &AppHandle, user_id: &str) -> Option<Avatar> {
    if !on(app) || user_id.is_empty() || user_id.len() > 20 || !user_id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let state = app.try_state::<TvAvatars>()?;
    let (rx, start) = {
        let mut s = state.state.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((at, a)) = s.kept.get(user_id)
            && at.elapsed() < KEEP
        {
            return a.clone();
        }
        let (tx, rx) = oneshot::channel();
        s.waiting.entry(user_id.to_owned()).or_default().push(tx);
        let start = !s.busy;
        s.busy = true;
        (rx, start)
    };
    if start {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { run(&app).await });
    }
    rx.await.ok().flatten()
}

/// Looks up whoever is waiting, 100 at a time, until no one is.
async fn run(app: &AppHandle) {
    tokio::time::sleep(GATHER).await;
    let state = app.state::<TvAvatars>();
    loop {
        let batch: Vec<(String, Vec<Reply>)> = {
            let mut s = state.state.lock().unwrap_or_else(|p| p.into_inner());
            let ids: Vec<String> = s.waiting.keys().take(MAX_LOOKUP).cloned().collect();
            if ids.is_empty() {
                s.busy = false;
                return;
            }
            ids.into_iter()
                .filter_map(|id| s.waiting.remove(&id).map(|r| (id, r)))
                .collect()
        };
        let ids: Vec<String> = batch.iter().map(|(id, _)| id.clone()).collect();
        let http = app.state::<Auth>().http.clone();
        let got = avatars::users_raw(&http, &ids, Lane::Front)
            .await
            .map_err(|e| e.describe("cyex.tv"))
            .and_then(|v| avatars::parse_users(&v).map_err(|e| format!("unexpected answer ({e})")));
        let found: Option<HashMap<String, Avatar>> = match got {
            Ok(list) => Some(list.into_iter().collect()),
            Err(e) => {
                eprintln!("emotes: no cyex.tv profile pictures: {e}");
                None
            }
        };
        let mut s = state.state.lock().unwrap_or_else(|p| p.into_inner());
        if s.kept.len() >= MAX_KEPT {
            s.kept.clear();
        }
        for (id, replies) in batch {
            let a = found.as_ref().and_then(|f| f.get(&id).cloned());
            // A failed lookup isn't kept: the next ask tries again.
            if found.is_some() {
                s.kept.insert(id, (Instant::now(), a.clone()));
            }
            for r in replies {
                let _ = r.send(a.clone());
            }
        }
    }
}
