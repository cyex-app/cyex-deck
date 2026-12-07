//! L131 Test builds only: a mock Twitch sign-in, so the signed-in GUI scripts run without a real
//! one (Linux, WSL, the VM: a test copy has its own empty keyring item there, L111).
//! `CYEX_TWITCH_TEST_TOKEN=cyex-test-<anything>` on a test data folder gives every account in
//! accounts.json that token, in memory only: no keyring or Credential Manager read or write, and
//! the token keeper doesn't run (it would ask id.twitch.tv). The token never reaches Twitch:
//! Helix, GQL, id.twitch.tv and Hermes refuse it on the wire (`cyex_twitch::is_test_token`),
//! and the accounts' IRC connections go to the chat mock (`chat::chat_mock::irc`), or nowhere.

use std::sync::{Arc, OnceLock};

use cyex_auth::secrets::MemoryStore;
use cyex_auth::{Secret, TokenKind, Vault};
use cyex_settings::schema::Accounts;
use cyex_twitch::is_test_token;
use tauri::AppHandle;

pub const VAR: &str = "CYEX_TWITCH_TEST_TOKEN";
const CLIENT: &str = "cyex-test-client";

static ON: OnceLock<bool> = OnceLock::new();

/// Whether the mock sign-in is on (set once, in `auth::init`).
pub fn on() -> bool {
    ON.get().copied().unwrap_or(false)
}

/// The vault with the mock sign-in, when `CYEX_TWITCH_TEST_TOKEN` is set on a test data folder.
pub fn vault(app: &AppHandle, accounts: &Accounts) -> Option<Vault> {
    let raw = std::env::var(VAR).ok();
    let token = pick(raw.as_deref(), crate::paths::webview(app).is_some());
    let _ = ON.set(token.is_some());
    if raw.is_some() && token.is_none() {
        eprintln!("auth: {VAR} refused (test data folder and a cyex-test- token only)");
    }
    let token = token?;
    eprintln!("auth: mock Twitch sign-in for {} account(s)", accounts.list.len());
    Some(seeded(accounts, &token))
}

/// The token to use: only a `cyex-test-` one, only on a test data folder.
fn pick(raw: Option<&str>, test_data: bool) -> Option<String> {
    raw.map(str::trim).filter(|t| test_data && is_test_token(t) && t.len() > 10).map(str::to_owned)
}

/// Every token kind each account has metadata for, with `token`, in memory.
fn seeded(accounts: &Accounts, token: &str) -> Vault {
    let vault = Vault::new(Arc::new(MemoryStore::default()));
    for account in &accounts.list {
        for kind in TokenKind::ALL.into_iter().filter(|k| k.meta(account).is_some()) {
            let secret = Secret {
                access: token.to_owned(),
                refresh: None,
                client_id: CLIENT.to_owned(),
            };
            let _ = vault.put(&account.user_id, kind, secret);
        }
    }
    vault
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyex_settings::schema::{Account, TokenMeta};

    #[test]
    fn only_a_test_token_on_a_test_folder() {
        assert_eq!(pick(Some("cyex-test-abc"), true).as_deref(), Some("cyex-test-abc"));
        assert_eq!(pick(Some("cyex-test-abc"), false), None, "real data: never");
        assert_eq!(pick(Some("abc123realtoken"), true), None, "anything else could be real: refused");
        assert_eq!(pick(Some("cyex-test-"), true), None);
        assert_eq!(pick(None, true), None);
    }

    #[test]
    fn every_account_gets_it_in_memory() {
        let meta = Some(TokenMeta::default());
        let accounts = Accounts {
            list: vec![
                Account { user_id: "1".into(), helix: meta.clone(), gql: meta.clone(), ..Default::default() },
                Account { user_id: "2".into(), gql: meta, ..Default::default() },
            ],
            default_id: Some("1".into()),
        };
        let v = seeded(&accounts, "cyex-test-abc");
        for (id, kind) in [("1", TokenKind::Helix), ("1", TokenKind::Gql), ("2", TokenKind::Gql)] {
            assert_eq!(v.secret(id, kind).map(|s| s.access).as_deref(), Some("cyex-test-abc"));
            assert!(v.state(id, kind).usable());
        }
        assert!(v.secret("2", TokenKind::Helix).is_none(), "no metadata, no token");
    }

    #[test]
    fn release_refuses_the_hook() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for f in ["tools/release.ps1", "tools/release.mjs"] {
            let text = std::fs::read_to_string(root.join(f)).unwrap();
            assert!(text.contains(&format!("'{VAR}'")), "{VAR} missing from {f}'s refused list");
        }
    }
}
