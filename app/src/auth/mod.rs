//! Accounts and sign-in (spec 01) wired to Tauri: shared state, the `accounts:changed`
//! event, the token keeper. Logic lives in `cyex_auth`.

mod as_account;
pub mod confirm;
mod keeper;
pub mod open;
mod sign_in;
#[cfg(feature = "mocks")]
pub mod test_token;

pub use as_account::{gql_auth, gql_auth_or_public, helix_auth};
pub use sign_in::{
    DeviceStart, SignedIn, add_gql_token, remove_account, remove_token, reopen, sign_in_browser, sign_in_device,
};

use std::sync::{Arc, Mutex, MutexGuard};

use cyex_auth::secrets::KeyringStore;
use cyex_auth::secrets::{MemoryStore, SecretStore};
use cyex_auth::{AccountView, CyextvSessions, SevenTvTokens, TokenKind, TokenState, Vault, views};
use cyex_settings::Partition;
use cyex_settings::schema::Accounts;
use cyex_twitch::Http;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::watch;
use ts_rs::TS;

use crate::settings::Settings;

const CHANGED_EVENT: &str = "accounts:changed";

pub struct Auth {
    pub http: Http,
    pub vault: Vault,
    /// V1051-02 7TV sessions (own keys; a test run keeps them in memory).
    pub seventv: SevenTvTokens,
    /// V112-14 cyex.tv sessions (own keys; a test run keeps them in memory).
    pub cyextv: CyextvSessions,
    /// Cancels the Device Code sign-in that's running, if any.
    sign_in: Mutex<Option<watch::Sender<bool>>>,
    /// V108-02 Where the running sign-in's page opened, for "Open again" (V113-11: and for
    /// which account).
    page: Mutex<Option<open::Page>>,
    /// V113-13 How often the activate page was sent back for its code in this sign-in.
    again: std::sync::atomic::AtomicU8,
}

#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AuthSnapshot {
    pub accounts: Vec<AccountView>,
}

/// V103-01 The sign-in's client ID is built in (`clients::SIGN_IN`); a `.env` left in the
/// app's data folder from before isn't read, and is deleted on start (`paths::remove_old_env`).
pub fn init(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    // L110 Linux: a keyring that was locked at start hands over the tokens once it's unlocked.
    if !cfg!(windows) {
        let app = app.clone();
        cyex_auth::secrets::on_back(move || {
            let app = app.clone();
            std::thread::spawn(move || {
                // Unlocked while the app was still starting: wait for the vault.
                for _ in 0..150 {
                    if app.try_state::<Auth>().is_some() {
                        return reload(&app);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            });
        });
    }
    // L131 Test builds: the mock sign-in, in memory (no keyring, no keeper).
    let mock = mock_vault(app);
    let keep = mock.is_none();
    let vault = mock.unwrap_or_else(|| {
        let vault = Vault::new(Arc::new(KeyringStore));
        for e in vault.load(&accounts(app)) {
            eprintln!("auth: couldn't read a token: {e}");
        }
        vault
    });
    let store: Arc<dyn SecretStore> = if crate::paths::webview(app).is_some() {
        Arc::new(MemoryStore::default())
    } else {
        Arc::new(KeyringStore)
    };
    app.manage(Auth {
        http: Http::new()?,
        vault,
        seventv: SevenTvTokens::new(store.clone()),
        cyextv: CyextvSessions::new(store),
        sign_in: Mutex::default(),
        page: Mutex::default(),
        again: Default::default(),
    });
    if keep {
        keeper::spawn(app.clone());
    }
    Ok(())
}

#[cfg(feature = "mocks")]
fn mock_vault(app: &AppHandle) -> Option<Vault> {
    test_token::vault(app, &accounts(app))
}

#[cfg(not(feature = "mocks"))]
fn mock_vault(_: &AppHandle) -> Option<Vault> {
    None
}

impl Auth {
    /// Starts tracking a new sign-in and cancels the previous one.
    fn begin_sign_in(&self) -> watch::Receiver<bool> {
        let (tx, rx) = watch::channel(false);
        if let Some(old) = lock(&self.sign_in).replace(tx) {
            let _ = old.send(true);
        }
        rx
    }

    pub fn cancel_sign_in(&self) {
        if let Some(tx) = lock(&self.sign_in).take() {
            let _ = tx.send(true);
        }
    }

    /// V119-26 `cancel_sign_in`, but only the sign-in `mine` belongs to: never one started since.
    pub(crate) fn cancel_attempt(&self, mine: &watch::Receiver<bool>) {
        let mut slot = lock(&self.sign_in);
        if is_mine(slot.as_ref(), mine)
            && let Some(tx) = slot.take()
        {
            let _ = tx.send(true);
        }
    }

    /// V119-26 Runs `f` while `mine` is still the running sign-in; none can start meanwhile.
    fn while_mine<T>(&self, mine: &watch::Receiver<bool>, f: impl FnOnce() -> T) -> Option<T> {
        let slot = lock(&self.sign_in);
        is_mine(slot.as_ref(), mine).then(f)
    }

    fn set_page(&self, page: open::Page) {
        *lock(&self.page) = Some(page);
        self.again.store(0, std::sync::atomic::Ordering::Relaxed);
    }

    /// V113-13 The sign-in's own page to show again when `landed` is twitch.tv/activate without
    /// the code (Twitch's login redirect drops it). At most twice per sign-in.
    pub(crate) fn activate_again(&self, landed: &str) -> Option<String> {
        use std::sync::atomic::Ordering::Relaxed;
        let page = self.page()?;
        if !open::needs_code_again(landed, &page.url) || self.again.load(Relaxed) >= open::MAX_AGAIN {
            return None;
        }
        self.again.fetch_add(1, Relaxed);
        Some(page.url)
    }

    fn page(&self) -> Option<open::Page> {
        lock(&self.page).clone()
    }

    fn clear_page(&self) {
        lock(&self.page).take();
    }

    /// Whether another sign-in started after the one `mine` belongs to.
    fn sign_in_replaced(&self, mine: &watch::Receiver<bool>) -> bool {
        lock(&self.sign_in)
            .as_ref()
            .is_some_and(|tx| !tx.subscribe().same_channel(mine))
    }
}

/// Whether the running sign-in is the one `mine` belongs to.
fn is_mine(running: Option<&watch::Sender<bool>>, mine: &watch::Receiver<bool>) -> bool {
    running.is_some_and(|tx| tx.subscribe().same_channel(mine))
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn accounts(app: &AppHandle) -> Accounts {
    app.state::<Settings>().read(Partition::Accounts)
}

/// Changes the accounts list and saves it if `f` returns true.
pub fn update_accounts(app: &AppHandle, f: impl FnOnce(&mut Accounts) -> bool) -> Result<(), String> {
    app.state::<Settings>().update(app, Partition::Accounts, f)
}

pub fn snapshot(app: &AppHandle) -> AuthSnapshot {
    let auth = app.state::<Auth>();
    #[allow(unused_mut)]
    let mut accounts = views(&accounts(app), &auth.vault, &auth.seventv, &auth.cyextv, unix_now());
    // V116-SG Mocks builds with the subs mock: every account shows the Subscribe and Gift buttons.
    #[cfg(feature = "mocks")]
    if crate::subs::shop::mock_on(app) {
        for a in &mut accounts {
            if !a.features.contains(&cyex_auth::caps::Feature::Wallet) {
                a.features.push(cyex_auth::caps::Feature::Wallet);
            }
        }
    }
    AuthSnapshot { accounts }
}

pub fn notify(app: &AppHandle) {
    let _ = app.emit(CHANGED_EVENT, snapshot(app));
    crate::connections::notify(app);
    crate::chat::retry_refused(app);
    crate::tabs::on_accounts_changed(app);
    crate::moderation::feeds::sync(app);
    crate::chat::roles::emit(app); // S1 own channels are always the broadcaster's
    if app.try_state::<crate::streammanager::State>().is_some() {
        crate::streammanager::accounts_changed(app);
    }
    crate::whispers::accounts_changed(app);
    crate::tabs::live::nudge(app); // V106-17 own channel joins the live check
    crate::bell::accounts_changed(app);
    if app.try_state::<crate::chat::rules::RuleState>().is_some() {
        crate::chat::rules::load_blocked(app.clone());
    }
}

/// The account's usable GQL token and the client ID it was issued to.
pub fn gql_token(app: &AppHandle, user_id: &str) -> Option<(String, String)> {
    token(app, user_id, TokenKind::Gql)
}

/// The account's usable Helix token and the client ID it was issued to.
pub fn helix_token(app: &AppHandle, user_id: &str) -> Option<(String, String)> {
    token(app, user_id, TokenKind::Helix)
}

/// The Helix token, only if it was granted `scope`.
pub fn helix_scoped(app: &AppHandle, user_id: &str, scope: &str) -> Option<(String, String)> {
    let scoped = accounts(app)
        .get(user_id)
        .and_then(|a| a.helix.as_ref())
        .is_some_and(|m| m.scopes.iter().any(|s| s == scope));
    scoped.then(|| helix_token(app, user_id)).flatten()
}

fn token(app: &AppHandle, user_id: &str, kind: TokenKind) -> Option<(String, String)> {
    let auth = app.state::<Auth>();
    let expires_at = accounts(app).get(user_id).and_then(|a| kind.meta(a)).and_then(|m| m.expires_at);
    handed_out(auth.vault.state(user_id, kind), expires_at, unix_now())
        .then(|| auth.vault.secret(user_id, kind))
        .flatten()
        .map(|s| (s.access, s.client_id))
}

/// V116-29 A token is used while it's usable and not past its end: one that ran out a moment
/// ago (the keeper checks it within a minute) isn't sent, so no read goes out with it and fails.
fn handed_out(state: TokenState, expires_at: Option<i64>, now: i64) -> bool {
    state.usable() && expires_at.is_none_or(|t| t > now)
}

/// V116-29 Why the account has no usable token of `kind`, for a log line ("not added", "ran out",
/// "refused by Twitch", "not in the Credential Manager" / Linux "not in the keyring"). Never the
/// token itself.
pub fn why_not(app: &AppHandle, user_id: &str, kind: TokenKind) -> &'static str {
    let Some(meta) = accounts(app).get(user_id).and_then(|a| kind.meta(a)).cloned() else {
        return "not added";
    };
    why_text(app.state::<Auth>().vault.state(user_id, kind), meta.expires_at, unix_now(), cfg!(windows))
}

/// `why_not`'s words for a token that was added. `windows`: the store is the Credential Manager,
/// else the desktop's keyring (Secret Service).
fn why_text(state: TokenState, expires_at: Option<i64>, now: i64, windows: bool) -> &'static str {
    match state {
        TokenState::Invalid => "refused by Twitch or ran out",
        TokenState::Missing if windows => "not in the Credential Manager",
        TokenState::Missing => "not in the keyring",
        s if !handed_out(s, expires_at, now) => "ran out",
        _ => "usable",
    }
}

/// After settings were restored from a backup: re-read tokens for the restored list.
pub fn reload(app: &AppHandle) {
    for e in app.state::<Auth>().vault.load(&accounts(app)) {
        eprintln!("auth: couldn't read a token: {e}");
    }
    notify(app);
}

pub fn unix_now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v119_26_only_its_own_attempt_is_touched() {
        let ((old, mine), (new, theirs)) = (watch::channel(false), watch::channel(false));
        assert!(is_mine(Some(&old), &mine) && is_mine(Some(&new), &theirs));
        assert!(!is_mine(Some(&new), &mine), "a sign-in started since");
        assert!(!is_mine(None, &mine), "none runs");
    }

    #[test]
    fn v116_29_a_token_past_its_end_isnt_sent() {
        assert!(handed_out(TokenState::Valid, None, 100));
        assert!(handed_out(TokenState::Valid, Some(101), 100));
        assert!(!handed_out(TokenState::Valid, Some(100), 100), "ran out this second");
        assert!(!handed_out(TokenState::Checking, Some(50), 100));
        assert!(handed_out(TokenState::Offline, Some(200), 100));
        assert!(!handed_out(TokenState::Invalid, Some(200), 100));
        assert!(!handed_out(TokenState::Missing, None, 100));
    }

    #[test]
    fn v116_29_why_names_the_systems_store() {
        assert_eq!(why_text(TokenState::Missing, None, 100, true), "not in the Credential Manager");
        assert_eq!(why_text(TokenState::Missing, None, 100, false), "not in the keyring");
        assert_eq!(why_text(TokenState::Invalid, None, 100, false), "refused by Twitch or ran out");
        assert_eq!(why_text(TokenState::Valid, Some(100), 100, false), "ran out");
        assert_eq!(why_text(TokenState::Valid, Some(200), 100, true), "usable");
    }
}
