//! V119-25 Mentions out of loaded history. Lines a chat gets from the history service (its first
//! history, a refill, a connection gap) go to the feed tabs they would have gone to live: listed at
//! their time, without a sound, pop-up, flash or Activity entry. Only what the user missed counts as
//! new, so the app keeps when it last ran, and each feed's last Clear, so cleared lines stay away.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use cyex_chat::model::ChatMessage;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::{feeds, now_ms};

const FILE: &str = "feed-times.json";
/// How often the time is written while the app runs.
const EVERY: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// The last moment the app was running (unix ms).
    running: Option<i64>,
    /// Feed key to the time of the newest line its last Clear took.
    cleared: BTreeMap<String, i64>,
}

/// None there or not readable: a first start.
fn read(file: &Path) -> Kept {
    std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub struct Missed {
    /// When the app last ran before this start; `None`: never, or not known.
    before: Option<i64>,
    file: Option<PathBuf>,
    kept: Mutex<Kept>,
    /// One write at a time, each with what is newest then.
    writing: Mutex<()>,
}

impl Missed {
    fn load(file: Option<PathBuf>, now: i64) -> Self {
        let kept = file.as_deref().map(read).unwrap_or_default();
        // A clock that was ahead: nothing before now was missed for certain, and later lines count.
        let before = kept.running.map(|t| t.min(now));
        Self { before, file, kept: Mutex::new(kept), writing: Mutex::default() }
    }

    fn lock(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn save(&self, now: i64) {
        let Some(file) = &self.file else { return };
        let _one = self.writing.lock().unwrap_or_else(|p| p.into_inner());
        let kept = {
            let mut kept = self.lock();
            kept.running = Some(now);
            kept.clone()
        };
        let done = serde_json::to_vec(&kept).map_err(Into::into).and_then(|b| cyex_settings::write_atomic(file, &b));
        if let Err(e) = done {
            eprintln!("chat: feed times not kept: {e}");
        }
    }

    /// Feed `key` was cleared up to the line said at `ts`.
    fn cleared(&self, key: &str, ts: i64) {
        let mut kept = self.lock();
        let at = kept.cleared.entry(key.to_owned()).or_insert(ts);
        *at = ts.max(*at);
    }
}

pub fn init(app: &AppHandle) {
    let file = crate::paths::local(app).ok().map(|l| l.join(FILE));
    app.manage(Missed::load(file, now_ms()));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(EVERY).await;
            save_soon(&app);
        }
    });
}

/// Written off the caller's thread.
fn save_soon(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || flush(&app));
}

/// The app quits (or Windows ends it): this is the last moment it ran.
pub fn flush(app: &AppHandle) {
    if let Some(m) = app.try_state::<Missed>() {
        m.save(now_ms());
    }
}

/// A feed's Clear took lines, the newest said at `ts`.
pub(super) fn cleared(app: &AppHandle, key: &str, ts: i64) {
    if let Some(m) = app.try_state::<Missed>() {
        m.cleared(key, ts);
        save_soon(app);
    }
}

/// Lines of `key` up to this time were cleared.
pub(super) fn cleared_upto(app: &AppHandle, key: &str) -> Option<i64> {
    app.try_state::<Missed>()?.lock().cleared.get(key).copied()
}

/// Which history lines the user missed.
#[derive(Clone, Copy, Debug)]
pub enum Since {
    /// Said while the connection was gone: after and before these times. The logs answer in whole seconds,
    /// with lines the chat heard.
    Gap { after: i64, before: i64 },
    /// A chat's history: said after the app last ran, and before the chat heard its first line live.
    Start { live_from: Option<i64> },
}

impl Since {
    fn counts(self, before: Option<i64>, ts: i64) -> bool {
        match self {
            Since::Gap { after, before } => ts > after && ts < before,
            Since::Start { live_from } => before.is_some_and(|b| ts > b) && live_from.is_none_or(|l| ts < l),
        }
    }
}

/// `raw`: the history lines as they came, for Global mentions. `copies`: what the chat's own rules
/// send to feeds (`Room::take_copies`). Not under the chat lock.
pub fn route(app: &AppHandle, channel: &str, raw: &[String], copies: Vec<(Arc<ChatMessage>, Vec<String>)>, since: Since) {
    let global = super::global::in_history(app, channel, raw);
    if copies.is_empty() && global.is_empty() {
        return;
    }
    let before = app.try_state::<Missed>().and_then(|m| m.before);
    feeds::route_old(app, channel, copies, global, |ts| since.counts(before, ts));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cyex-missed-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Later than the last run counts; the last run itself, older lines and what the chat heard live don't.
    #[test]
    fn v119_25_only_what_came_while_the_app_was_off_counts() {
        let start = Since::Start { live_from: Some(9_000) };
        for (ts, want) in [(4_999, false), (5_000, false), (5_001, true), (8_999, true), (9_000, false), (9_500, false)] {
            assert_eq!(start.counts(Some(5_000), ts), want, "{ts}");
        }
        assert!(Since::Start { live_from: None }.counts(Some(5_000), 99_000), "nothing live yet");
        assert!(!start.counts(None, 8_000), "a first start: nothing");
        let gap = Since::Gap { after: 1_850, before: 4_100 };
        for (ts, want) in [(1_200, false), (1_850, false), (1_851, true), (4_099, true), (4_100, false), (4_200, false)] {
            assert_eq!((gap.counts(None, ts), gap.counts(Some(5_000), ts)), (want, want), "{ts}");
        }
    }

    #[test]
    fn v119_25_the_last_run_and_clears_are_kept() {
        let d = dir("kept");
        let file = d.join(FILE);
        let first = Missed::load(Some(file.clone()), 1_000);
        assert_eq!(first.before, None, "a first start");
        first.save(2_000);
        first.cleared("mentions", 1_500);
        first.cleared("mentions", 1_200);
        first.save(3_000);
        assert_eq!(first.before, None, "this run's own time says nothing about it");
        let next = Missed::load(Some(file.clone()), 9_000);
        assert_eq!(next.before, Some(3_000));
        assert_eq!(next.lock().cleared, BTreeMap::from([("mentions".to_owned(), 1_500)]), "never back in time");
        assert_eq!(Missed::load(Some(file), 2_500).before, Some(2_500), "the clock went back");
        assert!(!d.join("feed-times.tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn v119_25_a_broken_file_is_a_first_start() {
        let d = dir("broken");
        let file = d.join(FILE);
        for text in ["", "{ \"running\": 12", "[]", "{\"running\":\"yesterday\"}"] {
            std::fs::write(&file, text).unwrap();
            let m = Missed::load(Some(file.clone()), 9_000);
            assert_eq!((m.before, m.lock().clone()), (None, Kept::default()), "{text}");
        }
        Missed::load(Some(file.clone()), 9_000).save(9_100);
        assert_eq!(Missed::load(Some(file), 10_000).before, Some(9_100), "whole again");
        let _ = std::fs::remove_dir_all(&d);
    }
}
