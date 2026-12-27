//! V119-26 Twitch's check for cyex cosmetics as the pop-up sees it: where it waits for the user
//! (Twitch's window in the app, or the browser), showing that place again, and the switch from
//! the window to the browser. One runs at a time (`Cyex::making`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::watch;
use ts_rs::TS;

use crate::windows::twitch_check::{self, Check};

/// Where the check waits for the user. Nothing while it runs hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CyexCheckStage", export)]
pub enum Stage {
    /// Twitch's window in the app is open.
    Window,
    /// The window is open and Twitch wanted a page that doesn't open in it.
    Blocked,
    /// The window is open, the login went through, and Twitch's page doesn't go on.
    Stuck,
    /// Twitch's page is open in the browser.
    Browser,
}

/// `{ account, stage }`; `stage` is null once the check no longer waits for the user.
pub const STAGE_EVENT: &str = "cyex:check";

#[derive(Clone, Serialize)]
struct Note<'a> {
    account: &'a str,
    stage: Option<Stage>,
}

struct Now {
    account: String,
    stage: Option<Stage>,
    /// The browser way's own attempt (`auth::confirm`).
    attempt: Option<watch::Receiver<bool>>,
    to_browser: Arc<AtomicBool>,
}

static NOW: Mutex<Option<Now>> = Mutex::new(None);

fn now() -> MutexGuard<'static, Option<Now>> {
    NOW.lock().unwrap_or_else(|p| p.into_inner())
}

/// The running check; dropped, the pop-up hears it no longer waits.
pub(crate) struct Run {
    app: AppHandle,
    account: String,
    to_browser: Arc<AtomicBool>,
}

impl Run {
    fn start(app: &AppHandle, account: &str) -> Self {
        let to_browser = Arc::new(AtomicBool::new(false));
        *now() = Some(Now { account: account.to_owned(), stage: None, attempt: None, to_browser: to_browser.clone() });
        Self { app: app.clone(), account: account.to_owned(), to_browser }
    }

    pub(crate) fn tell(&self, stage: Stage) {
        self.note(Some(stage));
    }

    pub(crate) fn wants_browser(&self) -> bool {
        self.to_browser.load(Ordering::Relaxed)
    }

    fn note(&self, stage: Option<Stage>) {
        if let Some(n) = now().as_mut() {
            n.stage = stage;
        }
        let _ = self.app.emit(STAGE_EVENT, Note { account: &self.account, stage });
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.note(None);
        *now() = None;
    }
}

/// `account`'s ID token for `nonce`: Twitch's window, or the browser when the user picks it.
pub(super) async fn id_token(app: &AppHandle, account: &str, nonce: &str, browser: bool) -> Result<String, Check> {
    let run = Run::start(app, account);
    let got = ask(app, account, nonce, browser, &run).await;
    // The outcome by name only: no token, address or person.
    eprintln!("cyex: Twitch check: {}", got.as_ref().map_or_else(|c| format!("{c:?}"), |_| "confirmed".to_owned()));
    got
}

async fn ask(app: &AppHandle, account: &str, nonce: &str, browser: bool, run: &Run) -> Result<String, Check> {
    if !browser {
        match twitch_check::id_token(app, account, nonce, run).await {
            Err(Check::ToBrowser) => {}
            r => return r,
        }
    }
    in_browser(app, account, nonce, run).await
}

/// What the browser's page says about the answer.
fn reply(r: &Result<String, Check>) -> &'static str {
    match r {
        Ok(_) => "Confirmed. You can close this tab and go back to cyex deck.",
        Err(Check::OtherUser) => "That’s a different Twitch account than the one in cyex deck. You can close this tab.",
        Err(Check::Cancelled) => "Cancelled. You can close this tab.",
        Err(_) => "That didn’t work. Try again in cyex deck.",
    }
}

async fn in_browser(app: &AppHandle, account: &str, nonce: &str, run: &Run) -> Result<String, Check> {
    use cyex_auth::AuthError;
    let mock = crate::windows::twitch::site(app).mock;
    eprintln!("cyex: Twitch check: browser");
    let (who, once) = (account.to_owned(), nonce.to_owned());
    let judge = move |f, state: &str| {
        let r = twitch_check::judge_parsed(Some(f), state, &once, &who);
        let line = reply(&r);
        (r, line)
    };
    let url_for = |state: &str| twitch_check::authorize_url(state, nonce, mock.as_deref());
    let on_open = |mine| {
        if let Some(n) = now().as_mut() {
            n.attempt = Some(mine);
        }
        run.tell(Stage::Browser);
    };
    match crate::auth::confirm::in_browser(app, url_for, judge, on_open).await {
        Ok(r) => r,
        Err(AuthError::Cancelled) => Err(Check::Cancelled),
        Err(AuthError::TimedOut) => Err(Check::TimedOut),
        Err(e) => {
            eprintln!("cyex: Twitch check in the browser: {e}");
            Err(Check::NoPage)
        }
    }
}

/// Where `account`'s check waits for the user now (a pop-up that opens while one runs).
pub fn stage(account: &str) -> Option<Stage> {
    now().as_ref().filter(|n| n.account == account).and_then(|n| n.stage)
}

fn attempt(account: &str) -> Option<watch::Receiver<bool>> {
    now().as_ref().filter(|n| n.account == account).and_then(|n| n.attempt.clone())
}

/// Shows Twitch's window, or its page in the browser, again.
pub fn show(app: &AppHandle, account: &str) -> Result<(), String> {
    match stage(account) {
        Some(Stage::Window | Stage::Blocked | Stage::Stuck) => {
            twitch_check::bring_forward(app, account);
            Ok(())
        }
        Some(Stage::Browser) => crate::auth::confirm::show(app, &attempt(account).ok_or("No check is running.")?),
        None => Ok(()),
    }
}

/// The window's check goes on in the browser.
pub fn to_browser(account: &str) {
    if let Some(n) = now().as_ref().filter(|n| n.account == account) {
        n.to_browser.store(true, Ordering::Relaxed);
    }
}

/// Ends the check that waits in the browser (a window is closed by its X).
pub fn cancel(app: &AppHandle, account: &str) {
    if let Some(mine) = attempt(account) {
        app.state::<crate::auth::Auth>().cancel_attempt(&mine);
    }
}

/// The account was removed: its check ends, wherever it waits.
pub(super) fn end(app: &AppHandle, account: &str) {
    cancel(app, account);
    twitch_check::close(app, account);
}
