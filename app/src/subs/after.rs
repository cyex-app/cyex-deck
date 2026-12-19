//! V116-38 After a checkout in the account's Twitch window (subscribe, resub, gift): what the
//! app knows is read again, so new sub emotes, the channel's standing and the Subscriptions
//! page show it without a restart. A purchase is seen by the window's address only (a success
//! or thank-you page, another Twitch page) or by the window closing; nothing on the page is
//! read and nothing is bought here. Twitch can take a moment to grant a sub, so the account's
//! emotes are read once more a little later.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use ts_rs::TS;

use crate::windows::twitch::{self, CheckoutStage};

/// Sent once a checkout ended: the pop-up, the header's standing and the Subscriptions page
/// read again.
pub const CHANGED: &str = "subs:changed";
/// How often the window's address is looked at.
const EVERY: Duration = Duration::from_secs(1);
/// A checkout left open longer than this is no longer watched (closing it still isn't seen).
const WATCH_FOR: Duration = Duration::from_secs(30 * 60);
/// The second read, for a grant that lands late.
const AGAIN_AFTER: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SubsChanged {
    pub account: String,
    /// The channel's login.
    pub login: String,
    /// A success address was seen (else the window closed or went to another page).
    pub done: bool,
}

struct Pending {
    run: u64,
    channel_id: String,
    login: String,
}

static PENDING: LazyLock<Mutex<HashMap<String, Pending>>> = LazyLock::new(Default::default);
static RUN: AtomicU64 = AtomicU64::new(0);

fn pending() -> std::sync::MutexGuard<'static, HashMap<String, Pending>> {
    PENDING.lock().unwrap_or_else(|p| p.into_inner())
}

/// The checkout for `login` (channel `channel_id`) opened in the account's Twitch window: watch
/// it until it ends. A newer checkout for the account replaces this one.
pub fn watch(app: &AppHandle, account: &str, channel_id: &str, login: &str) {
    let run = RUN.fetch_add(1, Ordering::Relaxed) + 1;
    pending().insert(
        account.to_owned(),
        Pending {
            run,
            channel_id: channel_id.to_owned(),
            login: login.to_lowercase(),
        },
    );
    let (app, account) = (app.clone(), account.to_owned());
    tauri::async_runtime::spawn(async move {
        let until = Instant::now() + WATCH_FOR;
        loop {
            tokio::time::sleep(EVERY).await;
            if pending().get(&account).is_none_or(|p| p.run != run) {
                return;
            }
            match twitch::checkout_now(&app, &account) {
                None => return ended(&app, &account, run, false),
                Some(CheckoutStage::Done) => return ended(&app, &account, run, true),
                Some(CheckoutStage::Left) => return ended(&app, &account, run, false),
                Some(CheckoutStage::Checkout) if Instant::now() > until => {
                    take(&account, run);
                    return;
                }
                Some(CheckoutStage::Checkout) => {}
            }
        }
    });
}

fn take(account: &str, run: u64) -> Option<Pending> {
    let mut p = pending();
    if p.get(account).is_some_and(|x| x.run == run) { p.remove(account) } else { None }
}

fn ended(app: &AppHandle, account: &str, run: u64, done: bool) {
    let Some(p) = take(account, run) else { return };
    eprintln!("subs: checkout in {} {}", p.login, if done { "finished" } else { "closed or left" });
    let note = SubsChanged {
        account: account.to_owned(),
        login: p.login,
        done,
    };
    crate::emotes::refresh_mine(app, account, &p.channel_id);
    let _ = app.emit(CHANGED, &note);
    let (app, id) = (app.clone(), p.channel_id);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(AGAIN_AFTER).await;
        crate::emotes::refresh_mine(&app, &note.account, &id);
        let _ = app.emit(CHANGED, &note);
    });
}
