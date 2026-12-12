//! V114-39 Name colour cycle. For the accounts Settings lists, the name colour moves on to the
//! next one in the list after a message goes out: at most once per message and not within 2 s
//! of the last change. Hex colours need Prime or Turbo; without it the cycle uses the named
//! colour nearest to each one and says so once. A failure (no sign-in for colours, Twitch
//! saying no) says so once and stops the cycle for that account until the app restarts.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use cyex_chat::model::NoticeKind;
use cyex_settings::Partition;
use cyex_settings::schema::Chat;
use tauri::{AppHandle, Manager};

use super::identity::{self, NAMED};
use super::{Identity, RoomKey};
use crate::settings::Settings;

/// Least time between two colour changes of one account.
const GAP: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Cycle {
    /// The position in the list the next change takes.
    at: usize,
    last: Option<Instant>,
    /// A change is on its way.
    busy: bool,
    /// Twitch said hex colours need Prime or Turbo: named ones only from here.
    named_only: bool,
    /// The one-time line was said.
    said: bool,
    /// Gave up for this run.
    stopped: bool,
}

static STATE: LazyLock<Mutex<HashMap<String, Cycle>>> = LazyLock::new(Mutex::default);

fn state() -> std::sync::MutexGuard<'static, HashMap<String, Cycle>> {
    STATE.lock().unwrap_or_else(|p| p.into_inner())
}

/// The colours when you set none: Twitch's named ones, which anyone may use.
fn preset() -> Vec<String> {
    NAMED.iter().map(|(_, hex)| (*hex).to_owned()).collect()
}

/// The colour at `at` (wrapping) and the position after it. `None` for an empty list.
fn pick(list: &[String], at: usize) -> Option<(String, usize)> {
    let i = at.checked_rem(list.len())?;
    Some((list[i].clone(), (i + 1) % list.len()))
}

/// Twitch's named colour (as `#RRGGBB`) closest to `hex`.
fn nearest_named(hex: &str) -> String {
    let rgb = |h: &str| {
        let n = u32::from_str_radix(h.trim_start_matches('#'), 16).unwrap_or(0);
        [(n >> 16) & 255, (n >> 8) & 255, n & 255].map(|v| v as i64)
    };
    let want = rgb(hex);
    NAMED
        .iter()
        .min_by_key(|(_, h)| rgb(h).iter().zip(want).map(|(a, b)| (a - b) * (a - b)).sum::<i64>())
        .map_or_else(|| hex.to_owned(), |(_, h)| (*h).to_owned())
}

impl Cycle {
    /// Whether a change may start now; marks it started.
    fn start(&mut self, now: Instant) -> bool {
        if self.stopped || self.busy || self.last.is_some_and(|t| now.duration_since(t) < GAP) {
            return false;
        }
        self.busy = true;
        self.last = Some(now);
        true
    }
}

/// A message of `key`'s account went out.
pub fn sent(app: &AppHandle, key: &RoomKey) {
    let Identity::Account(account) = &key.0 else { return };
    let cfg = app.state::<Settings>().read::<Chat>(Partition::Chat).color_cycle;
    if !cfg.on_for(account) {
        return;
    }
    let list = if cfg.colors.is_empty() { preset() } else { cfg.colors };
    let (colour, named_only) = {
        let mut all = state();
        let cycle = all.entry(account.clone()).or_default();
        if !cycle.start(Instant::now()) {
            return;
        }
        let Some((colour, next)) = pick(&list, cycle.at) else {
            cycle.busy = false;
            return;
        };
        cycle.at = next;
        (colour, cycle.named_only)
    };
    let (app, account, key) = (app.clone(), account.clone(), key.clone());
    tauri::async_runtime::spawn(async move {
        let first = if named_only { nearest_named(&colour) } else { colour.clone() };
        let mut done = identity::set_color(&app, &account, &first).await;
        let mut note = None;
        if let Err(e) = &done
            && !named_only
            && e.contains("Prime or Turbo")
        {
            // Hex colours need Prime or Turbo: go on with the named ones.
            note = Some("Your name color cycle uses Twitch’s named colors: hex colors need Prime or Turbo.");
            done = identity::set_color(&app, &account, &nearest_named(&colour)).await;
            state().entry(account.clone()).or_default().named_only = true;
        }
        let failed = done.err();
        let say = {
            let mut all = state();
            let cycle = all.entry(account.clone()).or_default();
            cycle.busy = false;
            if failed.is_some() {
                cycle.stopped = true;
            }
            let text = failed.as_deref().map(|e| format!("The name color cycle stopped: {e}")).or(note.map(str::to_owned));
            text.filter(|_| !std::mem::replace(&mut cycle.said, true))
        };
        if let Some(text) = say {
            super::local_line(&app, &key, NoticeKind::Info, &text);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_round_the_list() {
        let list: Vec<String> = ["#111111", "#222222", "#333333"].map(String::from).into();
        let (a, i) = pick(&list, 0).unwrap();
        let (b, i) = pick(&list, i).unwrap();
        let (c, i) = pick(&list, i).unwrap();
        let (d, _) = pick(&list, i).unwrap();
        assert_eq!([a, b, c, d], ["#111111", "#222222", "#333333", "#111111"]);
        // A list that got shorter since: the position wraps.
        assert_eq!(pick(&list, 7).unwrap().0, "#222222");
        assert_eq!(pick(&[], 0), None);
        assert_eq!(preset().len(), NAMED.len());
    }

    #[test]
    fn named_fallback_is_the_nearest_named_color() {
        assert_eq!(nearest_named("#FF0001"), "#FF0000");
        assert_eq!(nearest_named("#1E90FF"), "#1E90FF");
        assert_eq!(nearest_named("#ffffff"), nearest_named("#FFFFFF"));
        assert!(NAMED.iter().any(|(_, h)| *h == nearest_named("#123456")));
    }

    #[test]
    fn at_most_one_change_per_two_seconds_and_one_at_a_time() {
        let mut c = Cycle::default();
        let t = Instant::now();
        assert!(c.start(t));
        // Still on its way.
        assert!(!c.start(t + Duration::from_secs(5)));
        c.busy = false;
        // Done, but too soon.
        assert!(!c.start(t + Duration::from_millis(1500)));
        assert!(c.start(t + Duration::from_secs(2)));
        c.busy = false;
        c.stopped = true;
        assert!(!c.start(t + Duration::from_secs(60)));
    }
}
