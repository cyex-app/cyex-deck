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

/// V118-S1 What comes after `row` restarts in a row.
#[derive(Debug, PartialEq, Eq)]
enum Next {
    Restart(Duration),
    /// They didn't help: the user decides.
    Ask,
}

fn next(row: u32) -> Next {
    if row > MOST { Next::Ask } else { Next::Restart(wait(row)) }
}

const GAVE_UP: &str = "cyex deck’s window keeps closing. A new graphics driver or a restart of your PC often helps.\n\n\
Retry starts cyex deck again, Cancel closes it.";

/// V118-S1 Returns once `ending` said no `CALM` times in a row: a shutdown takes this app with it,
/// a called-off one leaves it running with a dead window.
async fn called_off(ending: impl Fn() -> bool, tick: Duration) {
    const CALM: u32 = 3;
    let mut calm = 0;
    while calm < CALM {
        calm = if ending() { 0 } else { calm + 1 };
        tokio::time::sleep(tick).await;
    }
}

/// This run is over: a restart (or the question about one) is on its way.
static GOING: AtomicBool = AtomicBool::new(false);

/// V118-S3 The watchdog leaves the dead page alone then: it ended WebView2 once a second.
pub(super) fn going() -> bool {
    GOING.load(Ordering::Relaxed)
}

/// Starts the app again. Only the first call counts; the rest of this run is over.
pub(super) fn restart(app: &AppHandle, why: &'static str) {
    if GOING.swap(true, Ordering::Relaxed) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // V118-22 Windows is shutting down: its processes end in any order.
        if crate::sys::paint::shutting_down() {
            log(&format!("{why}: Windows is shutting down"));
            called_off(crate::sys::paint::shutting_down, Duration::from_secs(1)).await;
        }
        let path = path(&app);
        let mut row = next_row(path.as_deref().and_then(read).as_ref(), unix_now());
        let wait = match next(row) {
            Next::Restart(wait) => wait,
            Next::Ask => {
                log(&format!("{why}: {MOST} restarts in a row didn't help, asking"));
                let again = tauri::async_runtime::spawn_blocking(|| crate::sys::fatal::ask(cyex_core::app::NAME, GAVE_UP));
                if !again.await.unwrap_or(false) {
                    log("the user closed the app");
                    app.exit(0);
                    return;
                }
                row = 1;
                wait(row)
            }
        };
        log(&format!("{why}: the app starts again in {} s (restart {row} in a row)", wait.as_secs()));
        tokio::time::sleep(wait).await;
        let since = std::time::Instant::now();
        while windows::remote_page_open(&app) && since.elapsed() < HOLD {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        if crate::sys::paint::shutting_down() {
            called_off(crate::sys::paint::shutting_down, Duration::from_secs(1)).await;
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

    /// V118-S1 It never just gives up: past the last restart the user is asked, and restarts days
    /// apart never get there.
    #[test]
    fn v118_s1_after_the_last_restart_the_user_is_asked() {
        assert!((1..=MOST).all(|r| next(r) == Next::Restart(wait(r))));
        assert_eq!(next(MOST + 1), Next::Ask);
        let day = 24 * 60 * 60;
        let mut last = note(1000, MOST);
        for _ in 0..20 {
            last = note(last.at + day, next_row(Some(&last), last.at + day));
            assert_eq!(last.row, 1);
        }
    }

    /// V118-S1 A shutdown another app called off: the restart goes on, not before.
    #[tokio::test]
    async fn v118_s1_a_called_off_shutdown_goes_on() {
        let asked = std::cell::Cell::new(0);
        // On its way, a gap, on its way again, then off for good.
        let ending = || {
            asked.set(asked.get() + 1);
            !matches!(asked.get(), 3 | 6..)
        };
        called_off(ending, Duration::ZERO).await;
        assert_eq!(asked.get(), 8);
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
