//! V113-15 Test builds only: `CYEX_SHARED_MOCK=<file>` on a test data folder stands in for
//! Twitch's Shared Chat events. The file is read every second; on a change each entry goes
//! through the real path (system lines, `chat:shared`), so a GUI check can start, change and
//! end a session by rewriting it. Nothing is asked of Twitch.
//!
//! `[{ "channel": "login", "id": "room id", "session": "s1" | null, "participants": [{ "id", "login", "name" }] }]`
//! A `null` session ends the one the channel is in.

use std::time::Duration;

use cyex_eventsub::events::{SharedChat, Who};
use serde::Deserialize;
use tauri::{AppHandle, Manager};

use super::{Chan, Shared, deliver};

pub const VAR: &str = "CYEX_SHARED_MOCK";
const EVERY: Duration = Duration::from_secs(1);

#[derive(Deserialize)]
struct Entry {
    channel: String,
    #[serde(default)]
    id: String,
    session: Option<String>,
    #[serde(default)]
    participants: Vec<Person>,
}

#[derive(Deserialize)]
struct Person {
    id: String,
    login: String,
    #[serde(default)]
    name: String,
}

pub fn start(app: &AppHandle) {
    let Some(path) = std::env::var(VAR).ok().filter(|v| !v.trim().is_empty()) else { return };
    if crate::paths::webview(app).is_none() {
        eprintln!("shared chat mock: {VAR} runs only on a test data folder");
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last = String::new();
        loop {
            tokio::time::sleep(EVERY).await;
            let Ok(text) = std::fs::read_to_string(path.trim()) else { continue };
            if text == last {
                continue;
            }
            last = text;
            match serde_json::from_str::<Vec<Entry>>(&last) {
                Ok(entries) => entries.into_iter().for_each(|e| play(&app, e)),
                Err(e) => eprintln!("shared chat mock: {e}"),
            }
        }
    });
}

fn play(app: &AppHandle, e: Entry) {
    let login = e.channel.to_ascii_lowercase();
    let ended = {
        let shared = app.state::<Shared>();
        let mut inner = shared.lock();
        let chan = inner.chans.entry(login.clone()).or_insert_with(|| Chan {
            id: e.id.clone(),
            account: "mock".into(),
            subs: Vec::new(),
            current: None,
        });
        chan.current.as_ref().map(|c| c.session.clone())
    };
    let ev = match e.session {
        Some(session_id) => SharedChat::Now {
            session_id,
            begin: true,
            participants: e
                .participants
                .into_iter()
                .map(|p| Who { name: if p.name.is_empty() { p.login.clone() } else { p.name }, id: p.id, login: p.login })
                .collect(),
        },
        None => {
            let Some(session_id) = ended else { return };
            SharedChat::End { session_id }
        }
    };
    deliver(app, &login, ev, false);
}
