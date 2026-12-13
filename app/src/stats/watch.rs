//! V115-ST2 What windows measured (at most one call a minute per window). Off: dropped after
//! one settings read. On: written on a blocking thread, then cards for milestones crossed. A
//! failed write is an error, so the page keeps the pieces for its next send (it tries twice
//! more, then lets them go); a retry counts once.

use cyex_stats::WatchReport;
use tauri::AppHandle;

/// The most one call carries: the page sends more in several calls.
pub const MAX_REPORTS: usize = 64;

/// `open`: the window's page counts or holds pieces (`true`), or this is its last send
/// (`false`); `None` leaves it as it was.
pub async fn report(app: &AppHandle, label: &str, reports: Vec<WatchReport>, open: Option<bool>) -> Result<(), String> {
    let done = write(app, reports).await;
    if let Some(open) = open {
        super::window_counts(app, label, open);
    }
    done
}

async fn write(app: &AppHandle, reports: Vec<WatchReport>) -> Result<(), String> {
    if reports.is_empty() {
        return Ok(());
    }
    // Never cut short without a word: the page splits what it has.
    if reports.len() > MAX_REPORTS {
        return Err("Too many pieces at once.".into());
    }
    let s = super::settings(app);
    if !s.enabled || !s.watch_time {
        return Ok(());
    }
    let a = app.clone();
    // The settings are read again under the store's lock: turned off or a channel excluded
    // since this call came in, nothing more is written.
    let done = tauri::async_runtime::spawn_blocking(move || super::counting(&a, |s| s.watch_time, |store, s| store.watch(&reports, s)))
        .await
        .ok()
        .flatten();
    match done {
        None => Ok(()),
        Some(Ok(written)) => {
            if written.changed {
                super::changed(app);
                super::plan_flush(app);
            }
            super::cards::reached(app, written.reached);
            Ok(())
        }
        Some(Err(e)) => {
            eprintln!("stats: {e}");
            Err("Couldn't save the watch time.".into())
        }
    }
}
