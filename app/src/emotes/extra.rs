//! V108-N06 Extra badge sets from public lists. A set is fetched once
//! its switch is on (a few seconds after start so startup stays quiet), kept in `Cosmetics`, and
//! fetched again every few hours (Moltorino's every 5 minutes, V119-28). Turning it off drops the list at once. One task per set; nothing
//! runs per message.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use cyex_emotes::badges::{self, BadgeSet};
use cyex_settings::Partition;
use cyex_settings::schema::{BadgeSets, Emotes as EmoteSettings};
use tauri::{AppHandle, Manager};

use super::Emotes;

static LAST: Mutex<Option<(Instant, BadgeSet, usize)>> = Mutex::new(None);

/// Only aggregate counts for correlating a renderer hang with a badge update.
pub fn badge_note() -> String {
    let Some((when, set, n)) = *LAST.lock().unwrap_or_else(|p| p.into_inner()) else { return String::new() };
    format!(", last badge set {} {} ms ago ({} wearers changed)", set.prefix(), when.elapsed().as_millis(), n)
}

/// Only a global artwork-equivalence change needs a full refresh.
pub(super) const EVENT: &str = "emotes:badge-sets";
/// Startup settles first.
const FIRST: Duration = Duration::from_secs(4);
/// After a failed fetch: first wait, doubled each time up to the refresh time.
const RETRY: Duration = Duration::from_secs(120);

#[derive(Default)]
struct Tasks {
    /// The task each switched-on set runs; a newer number replaces an older task.
    live: HashMap<BadgeSet, u64>,
    next: u64,
}

#[derive(Default)]
struct Extra(Mutex<Tasks>);

impl Extra {
    fn lock(&self) -> std::sync::MutexGuard<'_, Tasks> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn current(&self, set: BadgeSet, run: u64) -> bool {
        self.lock().live.get(&set) == Some(&run)
    }
}

pub fn init(app: &AppHandle) {
    app.manage(Extra::default());
    sync(app);
}

fn wanted(s: &BadgeSets) -> HashSet<BadgeSet> {
    [
        (s.ffzap, BadgeSet::FfzAp),
        (s.chatsen, BadgeSet::Chatsen),
        (s.dankchat, BadgeSet::DankChat),
        (s.homies, BadgeSet::Homies),
        (s.satorino, BadgeSet::Satorino),
        (s.jilchat, BadgeSet::JilChat),
        (s.moltorino, BadgeSet::Moltorino),
        (s.moddex, BadgeSet::Moddex),
    ]
    .into_iter()
    .filter_map(|(on, set)| on.then_some(set))
    .collect()
}

/// The switches changed (or the app started): starts the sets now on, drops the ones now off.
pub fn sync(app: &AppHandle) {
    let Some(extra) = app.try_state::<Extra>() else {
        return;
    };
    let want = wanted(&app.state::<crate::settings::Settings>().read::<EmoteSettings>(Partition::Emotes).badge_sets);
    let mut started = Vec::new();
    let mut off = Vec::new();
    {
        let mut t = extra.lock();
        for set in BadgeSet::ALL {
            match (want.contains(&set), t.live.contains_key(&set)) {
                (true, false) => {
                    t.next += 1;
                    let run = t.next;
                    t.live.insert(set, run);
                    started.push((set, run));
                }
                (false, true) => {
                    t.live.remove(&set);
                    off.push(set);
                }
                _ => {}
            }
        }
    }
    if !off.is_empty() {
        let state = app.state::<Emotes>();
        let mut inner = state.lock();
        let mut changed = Vec::new();
        for set in off {
            changed.extend(inner.cosmetics.replace_extra(set, None));
        }
        drop(inner);
        super::looks::changed(app, changed);
    }
    for (set, run) in started {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { keep(app, set, run).await });
    }
}

/// The wait after a failed fetch: it doubles from `RETRY` up to the longest, which a set asked often
/// has too (a server in trouble isn't asked every 5 minutes for hours).
fn again(waited: Duration, every: Duration) -> Duration {
    if waited == every || waited >= badges::REFRESH { RETRY } else { (waited * 2).clamp(RETRY, badges::REFRESH) }
}

/// Fetches a set, then again after the refresh time, until its switch goes off.
async fn keep(app: AppHandle, set: BadgeSet, run: u64) {
    let (mut wait, mut tag, every) = (FIRST, None, badges::refresh(set));
    loop {
        tokio::time::sleep(wait).await;
        let Some(extra) = app.try_state::<Extra>() else {
            return;
        };
        if !extra.current(set, run) {
            return;
        }
        let http = app.state::<crate::auth::Auth>().http.clone();
        match badges::fetch(&http, set, &mut tag).await {
            Ok(None) => wait = every,
            Ok(Some(loaded)) => {
                // Switched off while it loaded: nothing to keep.
                if !extra.current(set, run) {
                    return;
                }
                let (badges, people) = (loaded.defs.len(), loaded.users.len());
                let changed = app.state::<Emotes>().lock().cosmetics.replace_extra(set, Some(loaded));
                *LAST.lock().unwrap_or_else(|p| p.into_inner()) = Some((Instant::now(), set, changed.len()));
                super::looks::changed(&app, changed);
                eprintln!("emotes: {} badges: {badges} badges for {people} people", set.prefix());
                // V108-C10 Pictures that failed to load for comparing get another go.
                super::art::retry(&app);
                wait = every;
            }
            Err(e) => {
                eprintln!("emotes: no {} badges: {}", set.prefix(), e.describe(set.prefix()));
                wait = again(wait, every);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v119_28_a_set_asked_often_backs_off_too() {
        let min = |m: u64| Duration::from_secs(m * 60);
        let (soon, rare) = (badges::refresh(BadgeSet::Moltorino), badges::refresh(BadgeSet::Homies));
        assert_eq!((soon, rare), (min(5), badges::REFRESH));
        for every in [soon, rare] {
            assert_eq!(again(FIRST, every), min(2), "at the start");
            assert_eq!(again(every, every), min(2), "it worked until now");
            assert_eq!([again(min(2), every), again(min(4), every), again(min(8), every)], [min(4), min(8), min(16)]);
            assert_eq!(again(min(256), every), badges::REFRESH);
        }
    }
}
