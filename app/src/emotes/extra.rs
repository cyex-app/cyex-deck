//! V108-N06 Extra badge sets from public lists. A set is fetched once
//! its switch is on (a few seconds after start so startup stays quiet), kept in `Cosmetics`, and
//! asked for again after its set's time (`badges::refresh`, V119-29). Turning it off drops the list at once. One task per set; nothing
//! runs per message.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use cyex_emotes::badges::{self, Asked, BadgeSet};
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
/// After a failed fetch: first wait, doubled each time up to `badges::REFRESH`.
const RETRY: Duration = Duration::from_secs(120);
/// V119-29 Between two sets' asks, so they don't all go in the same second.
const APART: Duration = Duration::from_secs(7);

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

/// The wait after a failed fetch: from `RETRY`, doubled each time up to the longest.
fn again(last: Option<Duration>) -> Duration {
    last.map_or(RETRY, |w| (w * 2).min(badges::REFRESH))
}

/// V119-29 `again`, or longer when the server asked for that (never past the longest).
fn after_error(backoff: Duration, retry_after: Option<u64>) -> Duration {
    backoff.max(Duration::from_secs(retry_after.unwrap_or(0)).min(badges::REFRESH))
}

/// How much later than the others a set asks the second time; it stays that far off them.
fn spread(set: BadgeSet) -> Duration {
    APART * BadgeSet::ALL.iter().position(|s| *s == set).unwrap_or(0) as u32
}

/// Fetches a set, then again after the refresh time, until its switch goes off.
async fn keep(app: AppHandle, set: BadgeSet, run: u64) {
    let (mut wait, mut asked, every) = (FIRST, Asked::default(), badges::refresh(set));
    let (mut offset, mut failed, mut retried) = (spread(set), None, Instant::now());
    loop {
        tokio::time::sleep(wait).await;
        let Some(extra) = app.try_state::<Extra>() else {
            return;
        };
        if !extra.current(set, run) {
            return;
        }
        let http = app.state::<crate::auth::Auth>().http.clone();
        let changed = match badges::fetch(&http, set, &mut asked).await {
            Ok(None) => false,
            Ok(Some(loaded)) => {
                // Switched off while it loaded: nothing to keep.
                if !extra.current(set, run) {
                    return;
                }
                let (badges, people) = (loaded.defs.len(), loaded.users.len());
                let changed = app.state::<Emotes>().lock().cosmetics.replace_extra(set, Some(loaded));
                *LAST.lock().unwrap_or_else(|p| p.into_inner()) = Some((Instant::now(), set, changed.len()));
                let any = !changed.is_empty();
                super::looks::changed(&app, changed);
                eprintln!("emotes: {} badges: {badges} badges for {people} people", set.prefix());
                any
            }
            Err(e) => {
                eprintln!("emotes: no {} badges: {}", set.prefix(), e.describe(set.prefix()));
                let backoff = again(failed);
                failed = Some(backoff);
                wait = after_error(backoff, asked.retry_after);
                continue;
            }
        };
        // V108-C10 Pictures that failed to load for comparing get another go: with news, else no
        // more often than before the lists were asked this often.
        if changed || retried.elapsed() >= badges::REFRESH {
            super::art::retry(&app);
            retried = Instant::now();
        }
        failed = None;
        wait = every + std::mem::take(&mut offset);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v119_29_a_failing_set_backs_off_to_the_longest() {
        let min = |m: u64| Duration::from_secs(m * 60);
        let mut last = None;
        for want in [2, 4, 8, 16, 32, 64, 128, 256, 360, 360] {
            let next = again(last);
            assert_eq!(next, min(want));
            last = Some(next);
        }
    }

    #[test]
    fn v119_29_retry_after_is_waited_out() {
        let s = Duration::from_secs;
        assert_eq!(after_error(s(120), None), s(120));
        assert_eq!(after_error(s(120), Some(30)), s(120), "never sooner than the back-off");
        assert_eq!(after_error(s(120), Some(900)), s(900));
        assert_eq!(after_error(s(120), Some(u64::MAX)), badges::REFRESH);
    }

    #[test]
    fn v119_29_sets_do_not_ask_together() {
        let seconds: HashSet<u64> = BadgeSet::ALL.iter().map(|s| (badges::refresh(*s) + spread(*s)).as_secs()).collect();
        assert_eq!(seconds.len(), BadgeSet::ALL.len());
        let offsets: HashSet<u64> = BadgeSet::ALL.iter().map(|s| spread(*s).as_secs()).collect();
        assert_eq!(offsets.len(), BadgeSet::ALL.len());
        // Within the shortest time, so a set keeps its place among the ones asked more rarely.
        assert!(BadgeSet::ALL.iter().all(|s| spread(*s) < badges::refresh(BadgeSet::Moltorino)));
    }
}
