//! V114-35 Channel points balance history. Whenever the app learns a balance (the points menu
//! read, the miner's read, Twitch's points events) it may add one sample for that account and
//! channel: at most one per 10 minutes, none for a balance that hasn't moved (one every 6 hours
//! then), and none older than 90 days. `points\<account>\<channel>.jsonl`, one `[seconds,
//! balance]` per line, next to the miner's stats. The points menu draws it as a small chart.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use tauri::{AppHandle, Manager};

use super::{Chat, Identity, now_ms};

/// Least time between two samples of a moving balance.
const EVERY_MS: i64 = 10 * 60 * 1000;
/// A balance that sits still is written again after this, so the line has anchors.
const STILL_MS: i64 = 6 * 60 * 60 * 1000;
/// How long samples are kept.
const KEEP_MS: i64 = 90 * 24 * 60 * 60 * 1000;
/// Most points the chart gets.
const SHOWN: usize = 120;

/// Account and channel (digits only: they become path parts) → the last sample written.
type Last = HashMap<(String, String), Option<(i64, u64)>>;
static LAST: LazyLock<Mutex<Last>> = LazyLock::new(Mutex::default);

fn digits(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

fn file(app: &AppHandle, account: &str, channel_id: &str) -> Option<PathBuf> {
    if !digits(account) || !digits(channel_id) {
        return None;
    }
    let dir = crate::paths::config(app).ok()?.join("points").join(account);
    Some(dir.join(format!("{channel_id}.jsonl")))
}

/// Samples as `(unix ms, balance)`, oldest first. Broken lines (a crash cut one off) are skipped.
fn parse(text: &str) -> Vec<(i64, u64)> {
    text.lines()
        .filter_map(|l| serde_json::from_str::<(i64, u64)>(l).ok())
        .map(|(s, b)| (s * 1000, b))
        .collect()
}

/// Without what is past `KEEP_MS`.
fn prune(mut samples: Vec<(i64, u64)>, now: i64) -> Vec<(i64, u64)> {
    samples.retain(|(t, _)| now - t <= KEEP_MS);
    samples
}

/// Whether a balance seen at `now` is worth a sample, given the last one written.
fn due(last: Option<(i64, u64)>, now: i64, balance: u64) -> bool {
    match last {
        None => true,
        Some((t, b)) => {
            let gap = now - t;
            gap >= STILL_MS || (balance != b && gap >= EVERY_MS)
        }
    }
}

/// At most `max` of `samples`, evenly picked, the first and the last always in.
fn thin(samples: Vec<(i64, u64)>, max: usize) -> Vec<(i64, u64)> {
    if samples.len() <= max || max < 2 {
        return samples;
    }
    let last = samples.len() - 1;
    (0..max).map(|i| samples[i * last / (max - 1)]).collect()
}

/// A balance the app just learned. Cheap: most calls return at once.
pub fn note(app: &AppHandle, account: &str, channel_id: &str, balance: u64) {
    let Some(path) = file(app, account, channel_id) else { return };
    let now = now_ms();
    let key = (account.to_owned(), channel_id.to_owned());
    let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
    // The first one this run reads what is there, and drops what is too old.
    let known = *last.entry(key).or_insert_with(|| seed(&path, now));
    if !due(known, now, balance) {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let line = format!("[{},{balance}]\n", now / 1000);
    if OpenOptions::new().create(true).append(true).open(&path).and_then(|mut f| f.write_all(line.as_bytes())).is_ok() {
        last.insert((account.to_owned(), channel_id.to_owned()), Some((now, balance)));
    }
}

/// The last sample of a file, after the old ones were cut from it.
fn seed(path: &PathBuf, now: i64) -> Option<(i64, u64)> {
    let text = fs::read_to_string(path).ok()?;
    let all = parse(&text);
    let kept = prune(all.clone(), now);
    if kept.len() != all.len() {
        let body: String = kept.iter().map(|(t, b)| format!("[{},{b}]\n", t / 1000)).collect();
        let _ = cyex_settings::write_atomic(path, body.as_bytes());
    }
    kept.last().copied()
}

/// The chart's points for the channel a chat view shows, as the view's account.
pub fn history(app: &AppHandle, view: u32) -> Result<Vec<(i64, u64)>, String> {
    let (login, account) = {
        let chat = app.state::<Chat>();
        let inner = chat.lock();
        let ((identity, login), _) = inner.views.get(&view).cloned().ok_or("This chat is closed.")?;
        (login, match identity {
            Identity::Account(id) => Some(id),
            Identity::Anon => None,
        })
    };
    let (Some(account), Some(channel_id)) = (account, super::channel_id_of(app, &login)) else {
        return Ok(Vec::new());
    };
    let Some(path) = file(app, &account, &channel_id) else { return Ok(Vec::new()) };
    let text = fs::read_to_string(path).unwrap_or_default();
    Ok(thin(prune(parse(&text), now_ms()), SHOWN))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;

    #[test]
    fn a_moving_balance_is_sampled_every_ten_minutes_a_still_one_every_six_hours() {
        assert!(due(None, 0, 5));
        let last = Some((0, 100));
        assert!(!due(last, 5 * MIN, 200), "too soon");
        assert!(due(last, 10 * MIN, 200));
        assert!(!due(last, 10 * MIN, 100), "same balance");
        assert!(!due(last, 359 * MIN, 100));
        assert!(due(last, 360 * MIN, 100), "an anchor");
    }

    #[test]
    fn samples_are_read_pruned_and_thinned() {
        let text = "[1000,5]\nbroken\n[2000,7]\n[3,\n";
        assert_eq!(parse(text), [(1_000_000, 5), (2_000_000, 7)]);
        let day = 24 * 60 * MIN;
        let all = vec![(0, 1), (30 * day, 2), (91 * day, 3), (100 * day, 4)];
        assert_eq!(prune(all, 100 * day), [(30 * day, 2), (91 * day, 3), (100 * day, 4)]);
        let many: Vec<(i64, u64)> = (0..1000).map(|i| (i, i as u64)).collect();
        let t = thin(many.clone(), 120);
        assert_eq!(t.len(), 120);
        assert_eq!((t[0], t[119]), (many[0], many[999]));
        assert_eq!(thin(vec![(1, 1), (2, 2)], 120), [(1, 1), (2, 2)]);
        assert!(thin(Vec::new(), 120).is_empty());
    }

    #[test]
    fn ids_become_paths_only_as_digits() {
        assert!(digits("12345") && !digits("") && !digits("..") && !digits("12/3") && !digits("1a"));
    }
}
