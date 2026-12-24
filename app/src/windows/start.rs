//! V118-S1 The first window, when WebView2 can't make it at once. After a crash, a kill, a quick
//! restart or an update the old copy's browser process can hold the folder for 10 s and more: a new
//! one then fails with "in use" (0x800700AA), or "wrong state" (0x8007139F) when the old copy
//! used other browser flags. What was left behind is ended first; anything else is tried again,
//! and then the user is asked. Nothing is on screen meanwhile (`builder` makes hidden windows).

use std::path::PathBuf;
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewWindow};

use super::paint::log;

/// How long it is tried before the user is asked: a folder in use gets free by itself.
const TRY: Duration = Duration::from_secs(20);
/// Any other error (WebView2 missing or broken) hardly ever goes away: asked soon.
const TRY_OTHER: Duration = Duration::from_secs(3);
const PAUSE: Duration = Duration::from_millis(250);
/// A browser process left behind may end by itself this long.
const LEFT: Duration = Duration::from_secs(2);

/// The words for `error`.
fn message(error: &str) -> String {
    if in_use(error) {
        return "cyex deck can’t open its window: an earlier cyex deck hasn’t closed yet.\n\n\
                Try again. If this keeps coming up, restart your PC."
            .into();
    }
    format!(
        "cyex deck can’t open its window. Microsoft Edge WebView2, which draws it, said:\n{error}\n\n\
         Try again. If this keeps coming up, restart your PC or install WebView2 again."
    )
}

fn in_use(error: &str) -> bool {
    ["0x800700AA", "0x8007139F"].iter().any(|code| error.contains(code))
}

fn try_for(error: &str) -> Duration {
    if in_use(error) { TRY } else { TRY_OTHER }
}

/// `build` until it works. Tried again for `try_for`, then `ask` decides about another round; a no
/// gives the last error back. `pause` waits and returns how long the round has taken so far.
fn keep_trying<T, E: std::fmt::Display>(
    mut build: impl FnMut() -> Result<T, E>,
    mut pause: impl FnMut(bool) -> Duration,
    mut ask: impl FnMut(&str) -> bool,
) -> Result<T, E> {
    let mut fresh = true;
    loop {
        let error = match build() {
            Ok(made) => return Ok(made),
            Err(e) => e,
        };
        if pause(fresh) < try_for(&error.to_string()) {
            fresh = false;
            continue;
        }
        if !ask(&error.to_string()) {
            return Err(error);
        }
        fresh = true;
    }
}

/// The main window through `build`. Doesn't return when the user gave up: the app ends cleanly.
pub fn window(app: &AppHandle, mut build: impl FnMut() -> tauri::Result<WebviewWindow>) -> tauri::Result<WebviewWindow> {
    if !cfg!(windows) {
        return build();
    }
    let folder: Option<PathBuf> = crate::paths::webview(app).or_else(|| app.path().app_local_data_dir().ok());
    let mut since = std::time::Instant::now();
    let made = keep_trying(
        || {
            if let Some(n) = folder.as_deref().map(|f| crate::sys::paint::clear_left_on(f, LEFT)).filter(|n| *n > 0) {
                log(&format!("start: ended {n} browser process(es) an earlier run left behind"));
            }
            build().inspect_err(|e| log(&format!("start: no window yet: {e}")))
        },
        |fresh| {
            if fresh {
                since = std::time::Instant::now();
            }
            std::thread::sleep(PAUSE);
            since.elapsed()
        },
        |error| crate::sys::fatal::ask(cyex_core::app::NAME, &message(error)),
    );
    if made.is_err() {
        log("start: the user gave up");
        // After a crash the next start still asks which tabs to open.
        if !crate::tabs::awaiting(app) {
            crate::tabs::clean_exit(app);
        }
        std::process::exit(1);
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const BUSY: &str = "WebView2 error: WindowsError(Error { code: HRESULT(0x800700AA), message: \"The requested resource is in use.\" })";

    /// Runs with `fails` errors first, 1 s a try, `yes` answers of Retry; (result, tries, asked).
    fn run(fails: u32, yes: u32) -> (Result<u32, String>, u32, u32) {
        run_with(BUSY, fails, yes)
    }

    fn run_with(error: &str, fails: u32, yes: u32) -> (Result<u32, String>, u32, u32) {
        let (tries, asked, clock) = (Cell::new(0), Cell::new(0), Cell::new(0u64));
        let made = keep_trying(
            || {
                tries.set(tries.get() + 1);
                if tries.get() > fails { Ok(tries.get()) } else { Err(error.to_owned()) }
            },
            |fresh| {
                clock.set(if fresh { 1 } else { clock.get() + 1 });
                Duration::from_secs(clock.get())
            },
            |_| {
                asked.set(asked.get() + 1);
                asked.get() <= yes
            },
        );
        (made, tries.get(), asked.get())
    }

    #[test]
    fn a_folder_in_use_is_tried_again_without_a_word() {
        assert_eq!(run(0, 0), (Ok(1), 1, 0), "a normal start: one try");
        assert_eq!(run(15, 0), (Ok(16), 16, 0));
    }

    #[test]
    fn then_the_user_decides() {
        assert_eq!(run(30, 1), (Ok(31), 31, 1), "Retry goes another round");
        let (made, tries, asked) = run(1000, 2);
        assert!(made.is_err());
        assert_eq!((tries, asked), (60, 3), "three rounds of 20 s, then Cancel");
    }

    #[test]
    fn another_error_asks_soon() {
        assert_eq!(run_with("0x80070002 not found", 2, 0), (Ok(3), 3, 0));
        let (made, tries, asked) = run_with("0x80070002 not found", 1000, 1);
        assert!(made.is_err());
        assert_eq!((tries, asked), (6, 2), "two rounds of 3 s");
    }

    #[test]
    fn the_box_says_what_helps() {
        assert!(message(BUSY).contains("hasn’t closed yet") && !message(BUSY).contains("0x"));
        assert!(message("0x8007139F").contains("hasn’t closed yet"));
        assert!(message("0x80070005 Access is denied.").contains("Access is denied."));
    }
}
