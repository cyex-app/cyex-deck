//! Who wears what, for the UI. Windows ask for the people they draw; changes to those people go
//! to every window a quarter second later, batched (V115-P4: nobody else's).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use cyex_emotes::Looks;
use cyex_emotes::cosmetics::SevenChange;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use super::Emotes;

mod ctv;

pub use ctv::{apply_user_cosmetics, refresh_catalog, resync as resync_cyextv, spoke, sync as sync_cyextv};

const EVENT: &str = "emotes:looks";
const BATCH: Duration = Duration::from_millis(250);
/// V115-P4 People remembered per window, the longest unasked first out. Twice the page's own cap
/// (`MAX_USERS` in lookMap.ts, 4000): a page keeps its last 4000 new names, and the people asked
/// since the oldest of them are those plus at most 4000 it dropped meanwhile, so everyone a page
/// keeps is in here.
const MAX_DRAWN: usize = 8000;

#[derive(Default)]
struct Pending {
    users: Mutex<HashSet<String>>,
    wake: Notify,
    drawn: Mutex<Drawn>,
}

/// V115-P4 Whom each window asked about: only changes to these people are pushed.
#[derive(Default)]
struct Drawn {
    windows: HashMap<String, Asked>,
}

/// One window's people with when each was last asked about (a counter).
#[derive(Default)]
struct Asked {
    seq: u64,
    when: HashMap<String, u64>,
    order: BTreeMap<u64, String>,
}

impl Drawn {
    fn ask(&mut self, window: &str, users: &[String], max: usize) {
        let asked = self.windows.entry(window.to_owned()).or_default();
        for u in users.iter().filter(|u| !u.is_empty()) {
            asked.seq += 1;
            if let Some(old) = asked.when.insert(u.clone(), asked.seq) {
                asked.order.remove(&old);
            }
            asked.order.insert(asked.seq, u.clone());
        }
        while asked.when.len() > max {
            let Some((_, old)) = asked.order.pop_first() else {
                break;
            };
            asked.when.remove(&old);
        }
    }

    fn forget(&mut self, window: &str) {
        self.windows.remove(window);
    }

    fn has(&self, user: &str) -> bool {
        self.windows.values().any(|a| a.when.contains_key(user))
    }
}

pub fn spawn(app: AppHandle) {
    app.manage(Pending::default());
    ctv::spawn(app.clone());
    tauri::async_runtime::spawn(async move {
        loop {
            let pending = app.state::<Pending>();
            pending.wake.notified().await;
            tokio::time::sleep(BATCH).await;
            let users: Vec<String> =
                std::mem::take(&mut *pending.users.lock().unwrap_or_else(|p| p.into_inner()))
                    .into_iter()
                    .collect();
            if users.is_empty() {
                continue;
            }
            // read() caps a single response. Keep the rest of a large push too.
            for batch in users.chunks(500) {
                let _ = app.emit(EVENT, read(&app, batch));
                tokio::task::yield_now().await;
            }
        }
    });
}

/// These users' looks changed. V115-P4 Only people a window asked about go out; anyone else
/// reads the current state when first drawn.
pub fn changed(app: &AppHandle, users: impl IntoIterator<Item = String>) {
    let Some(pending) = app.try_state::<Pending>() else {
        return;
    };
    let drawn = pending.drawn.lock().unwrap_or_else(|p| p.into_inner());
    let mut set = pending.users.lock().unwrap_or_else(|p| p.into_inner());
    let before = set.len();
    set.extend(users.into_iter().filter(|u| drawn.has(u)));
    if set.len() > before {
        pending.wake.notify_one();
    }
}

/// A window asks about the people it draws. V115-P4 They're noted first (before the state is
/// read), so a change landing meanwhile is pushed instead of lost.
pub fn looks_for(app: &AppHandle, window: &str, users: &[String]) -> Looks {
    if let Some(pending) = app.try_state::<Pending>() {
        pending.drawn.lock().unwrap_or_else(|p| p.into_inner()).ask(window, users, MAX_DRAWN);
    }
    // V112-04 Their cyex.tv personal sets, if not asked for yet.
    super::cyextv::want(app, users);
    // V112-10 Their cyex.tv paints and badges.
    ctv::want(app, users);
    read(app, users)
}

/// V115-P4 A window closed: its people stop being pushed.
pub fn forget(app: &AppHandle, window: &str) {
    if let Some(pending) = app.try_state::<Pending>() {
        pending.drawn.lock().unwrap_or_else(|p| p.into_inner()).forget(window);
    }
}

/// What these people wear now. V115-P4 The push path comes here directly: no lookups queued.
fn read(app: &AppHandle, users: &[String]) -> Looks {
    let state = app.state::<Emotes>();
    let inner = state.lock();
    // B9 Drawn: their personal emotes count as used too, so they outlive the cap.
    for u in users.iter().take(500) {
        inner.user_sets.touch(u.as_str());
    }
    let looks = inner.cosmetics.looks(users.iter().take(500).map(String::as_str));
    // V108-C10 Badges that met on a line wait for prints of their pictures.
    let waiting = inner.cosmetics.art_waiting();
    drop(inner);
    super::art::nudge(app, waiting);
    looks
}

/// V1051-03 What an account now wears.
pub enum Worn {
    Paint(Option<cyex_emotes::seventv::paint::PaintStyle>),
    Badge(Option<cyex_emotes::cosmetics::BadgeDef>),
}

/// V1051-03 The account's own new paint or badge, shown at once (before 7TV's events arrive).
pub fn wear(app: &AppHandle, twitch_id: &str, change: Worn) {
    {
        let state = app.state::<Emotes>();
        let mut inner = state.lock();
        match &change {
            Worn::Paint(p) => {
                if let Some(p) = p {
                    inner.cosmetics.add_paint(p.clone());
                }
                let id = p.as_ref().map(|p| p.id.as_str());
                inner.cosmetics.set_seventv(twitch_id, SevenChange::Paint(id));
            }
            Worn::Badge(b) => {
                if let Some(b) = b {
                    inner.cosmetics.add_badge(b.clone());
                }
                let id = b.as_ref().map(|b| b.id.as_str());
                inner.cosmetics.set_seventv(twitch_id, SevenChange::Badge(id));
            }
        }
    }
    changed(app, [twitch_id.to_owned()]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn v115_p4_only_asked_people_are_pushed() {
        let mut d = Drawn::default();
        assert!(!d.has("1"));
        d.ask("main", &ids(&["1", "2"]), 10);
        d.ask("popout-a", &ids(&["3"]), 10);
        assert!(d.has("1") && d.has("2") && d.has("3"));
        assert!(!d.has("4"));
        d.forget("popout-a");
        assert!(!d.has("3"));
        assert!(d.has("1"));
    }

    #[test]
    fn v115_p4_the_longest_unasked_go_first() {
        let mut d = Drawn::default();
        d.ask("main", &ids(&["1", "2", "3"]), 3);
        // Asked again (redrawn after the page dropped it, or a badge set refresh): newest now.
        d.ask("main", &ids(&["1", "4"]), 3);
        assert!(!d.has("2"));
        assert!(d.has("1") && d.has("3") && d.has("4"));
        d.ask("main", &ids(&["", "5"]), 3);
        assert!(!d.has("") && !d.has("3"));
        assert!(d.has("1") && d.has("4") && d.has("5"));
        assert_eq!(d.windows["main"].when.len(), 3);
        assert_eq!(d.windows["main"].order.len(), 3);
    }
}
