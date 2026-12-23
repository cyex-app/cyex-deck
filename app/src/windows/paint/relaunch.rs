//! V118-10 The app starts itself again when WebView2's browser process ends: every window's
//! page is gone then for good (plain grey, no header), and WebView2 has no way back in the same
//! run. Chromium ends that process itself after a handful of GPU process deaths, e.g. with the
//! monitors off for hours. Tabs, sizes and pins are saved as always; what isn't (open pop-outs,
//! in the tray or minimized) goes through a small note, `window-restart.json`, which also
//! spaces the restarts out when one doesn't help.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cyex_settings::Partition;
use cyex_settings::schema::Windows;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::log::log;
use crate::settings::Settings;
use crate::windows::{self, MAIN};

const FILE: &str = "window-restart.json";
/// Restarts closer together than this count as a row.
const ROW: u64 = 10 * 60;
/// A note older than this isn't the start it was written for (seconds).
const FRESH: u64 = 60;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Note {
    /// Unix seconds of the restart.
    at: u64,
    /// Restarts in a row, this one counted.
    row: u32,
    /// Not used by a start yet.
    pending: bool,
    /// The main window was in the tray.
    hidden: bool,
    minimized: bool,
    /// Routes of the open pop-outs.
    panels: Vec<String>,
}

/// Which restart in a row one at `now` is: within `ROW` of the last it counts on. A clock
/// that went back starts over.
fn next_row(last: Option<&Note>, now: u64) -> u32 {
    match last {
        Some(n) if now.checked_sub(n.at).is_some_and(|gap| gap < ROW) => n.row.saturating_add(1),
        _ => 1,
    }
}

/// V118-22 Restarts in a row before the app leaves it: with a driver that is broken for good it
/// would start again every minute for ever.
const MOST: u32 = 5;
/// V118-22 An open sign-in or checkout window holds the restart back at most this long.
const HOLD: Duration = Duration::from_secs(5 * 60);

/// How long the restart waits: the first gives the old
/// WebView2 processes a moment to let go of their folder, repeats a little later each time.
fn wait(row: u32) -> Duration {
    Duration::from_secs(match row {
        0 | 1 => 1,
        2 => 5,
        3 => 30,
        _ => 60,
    })
}

/// Whether a start at `now` is the one the note was written for.
fn fits(n: &Note, now: u64) -> bool {
    n.pending && now.checked_sub(n.at).is_some_and(|gap| gap < FRESH)
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn path(app: &AppHandle) -> Option<PathBuf> {
    crate::paths::local(app).ok().map(|l| l.join(FILE))
}

fn read(path: &Path) -> Option<Note> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn write(path: &Path, n: &Note) {
    let done = serde_json::to_vec(n).map_err(std::io::Error::from).and_then(|b| std::fs::write(path, b));
    if let Err(e) = done {
        log(&format!("restart note not written: {e}"));
    }
}

/// Starts the app again. Only the first call counts; the rest of this run is over.
pub(super) fn restart(app: &AppHandle, why: &str) {
    static GOING: AtomicBool = AtomicBool::new(false);
    // V118-22 Windows is shutting down: its processes end in any order.
    if crate::sys::paint::shutting_down() || GOING.swap(true, Ordering::Relaxed) {
        return;
    }
    let path = path(app);
    let row = next_row(path.as_deref().and_then(read).as_ref(), unix_now());
    if row > MOST {
        log(&format!("{why}: {MOST} restarts in a row didn't help, no more by itself"));
        return;
    }
    let wait = wait(row);
    log(&format!("{why}: the app starts again in {} s (restart {row} in a row)", wait.as_secs()));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(wait).await;
        let since = std::time::Instant::now();
        while windows::remote_page_open(&app) && since.elapsed() < HOLD {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        if crate::sys::paint::shutting_down() {
            return;
        }
        let main = app.get_webview_window(MAIN);
        // Read last: the user may close a pop-out or bring the window up while this waits.
        let note = Note {
            at: unix_now(),
            row,
            pending: true,
            hidden: main.as_ref().is_some_and(|w| !w.is_visible().unwrap_or(true)),
            minimized: main.as_ref().is_some_and(|w| w.is_minimized().unwrap_or(false)),
            panels: windows::panel_routes(&app),
        };
        if let Some(p) = &path {
            write(p, &note);
        }
        // Goes through `RunEvent::Exit`: settings flushed, a clean exit, the instance lock freed.
        app.request_restart();
    });
}

/// The main window couldn't be made at start. Right after a restart of ours the old WebView2 may
/// still hold its folder (0x800700AA): start once more, until the note is `FRESH` no longer.
/// Returns when this start wasn't one of ours.
pub fn retry_start(app: &AppHandle, error: &str) {
    if !path(app).and_then(|p| read(&p)).is_some_and(|n| fits(&n, unix_now())) {
        return;
    }
    log(&format!("the window couldn't be made ({error}): once more"));
    std::thread::sleep(Duration::from_secs(2));
    // On the main thread `restart` skips `RunEvent::Exit`: leave cleanly here.
    crate::tabs::clean_exit(app);
    tauri_plugin_single_instance::destroy(app);
    app.restart();
}

/// How the main window comes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    Normal,
    Minimized,
    /// Stays in the tray.
    Hidden,
}

/// At start, before the main window shows: how it was before a restart of ours. Its pop-outs
/// open again.
pub fn resume(app: &AppHandle) -> Show {
    let Some(path) = path(app) else { return Show::Normal };
    let Some(mut n) = read(&path).filter(|n| fits(n, unix_now())) else { return Show::Normal };
    n.pending = false;
    write(&path, &n);
    log(&format!("started again (hidden {}, minimized {}, {} pop-outs)", n.hidden, n.minimized, n.panels.len()));
    let panels = std::mem::take(&mut n.panels);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let saved: Windows = app.state::<Settings>().read(Partition::Windows);
        for route in panels {
            let title = saved.panels.get(windows::panel_key(&route)).map(|p| p.title.clone()).unwrap_or_default();
            if let Err(e) = windows::open_panel(&app, &route, &title, None) {
                log(&format!("pop-out not opened again: {e}"));
            }
        }
    });
    show(&n)
}

fn show(n: &Note) -> Show {
    match (n.hidden, n.minimized) {
        (true, _) => Show::Hidden,
        (_, true) => Show::Minimized,
        _ => Show::Normal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(at: u64, row: u32) -> Note {
        Note { at, row, pending: true, ..Note::default() }
    }

    #[test]
    fn restarts_in_a_row_wait_longer() {
        assert_eq!(next_row(None, 1000), 1);
        assert_eq!(next_row(Some(&note(1000, 1)), 1005), 2);
        assert_eq!(next_row(Some(&note(1000, 3)), 1000 + ROW - 1), 4);
        assert_eq!(next_row(Some(&note(1000, 3)), 1000 + ROW), 1);
        // The clock went back.
        assert_eq!(next_row(Some(&note(1000, 3)), 900), 1);
        let waits: Vec<u64> = (1..=5).map(|r| wait(r).as_secs()).collect();
        assert_eq!(waits, [1, 5, 30, 60, 60]);
    }

    #[test]
    fn a_note_counts_once_and_only_right_after() {
        assert!(fits(&note(1000, 1), 1002));
        assert!(!fits(&note(1000, 1), 1000 + FRESH));
        assert!(!fits(&note(1000, 1), 999));
        assert!(!fits(&Note { pending: false, ..note(1000, 1) }, 1002));
    }

    #[test]
    fn the_window_comes_back_the_way_it_was() {
        assert_eq!(show(&note(0, 1)), Show::Normal);
        assert_eq!(show(&Note { minimized: true, ..note(0, 1) }), Show::Minimized);
        assert_eq!(show(&Note { hidden: true, minimized: true, ..note(0, 1) }), Show::Hidden);
    }

    #[test]
    fn a_broken_note_is_no_note() {
        let p = std::env::temp_dir().join(format!("cyex-restart-note-{}.json", std::process::id()));
        std::fs::write(&p, "{ nope").unwrap();
        assert_eq!(read(&p), None);
        let n = Note { panels: vec!["chat/1".into()], ..note(5, 2) };
        write(&p, &n);
        assert_eq!(read(&p), Some(n));
        std::fs::remove_file(&p).unwrap();
        assert_eq!(read(&p), None);
    }
}
