//! Token storage. Real tokens go to the Windows Credential Manager (Linux: the Secret Service,
//! through keyring), one entry per account and token kind. Tests use the in-memory store.
//! Entries saved under the app's old name are copied to the new one the first time they're
//! read (V102-02; Windows only).
//!
//! L5 Linux with no Secret Service (no daemon, or it can't be reached): said once, then every
//! token stays in memory for the session. Never in a file.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use cyex_core::app::{OLD_SLUG, SLUG};
use serde::{Deserialize, Serialize};

/// What's kept in the credential store for one token.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Secret {
    pub access: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh: Option<String>,
    /// The client the token was issued to. Helix and GQL calls must send it.
    pub client_id: String,
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret { .. }")
    }
}

pub trait SecretStore: Send + Sync {
    fn load(&self, key: &str) -> Result<Option<String>, String>;
    fn save(&self, key: &str, value: &str) -> Result<(), String>;
    fn delete(&self, key: &str) -> Result<(), String>;
}

/// The system's credential store under the app's name. Windows: reads fall back to the old
/// name once (V102-02). Elsewhere: the Secret Service, or L5 the session's memory without one.
pub struct KeyringStore;

/// L5 The one store every `KeyringStore` goes through off Windows, so a missing Secret Service
/// is noticed once and all callers move to memory together.
static SHARED: LazyLock<Guarded<Service>> = LazyLock::new(|| Guarded::new(Service(SLUG)));

/// L5 True once tokens are kept in memory only because there's no Secret Service.
pub fn memory_only() -> bool {
    SHARED.down.load(Ordering::Relaxed)
}

impl SecretStore for KeyringStore {
    fn load(&self, key: &str) -> Result<Option<String>, String> {
        if cfg!(windows) {
            return load_or_copy(&Service(SLUG), &Service(OLD_SLUG), key);
        }
        SHARED.load(key)
    }

    fn save(&self, key: &str, value: &str) -> Result<(), String> {
        if cfg!(windows) {
            return SecretStore::save(&Service(SLUG), key, value);
        }
        SHARED.save(key, value)
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        if cfg!(windows) {
            return delete_both(&Service(SLUG), &Service(OLD_SLUG), key);
        }
        SHARED.delete(key)
    }
}

/// Why a credential call failed: its text, and whether it means there's no store to talk to
/// (no default store, or the platform couldn't be reached) rather than a problem with one entry.
struct Failure {
    text: String,
    no_backend: bool,
}

impl Failure {
    fn of(e: &keyring::Error) -> Failure {
        let no_backend = matches!(
            e,
            keyring::Error::NoDefaultStore | keyring::Error::NoStorageAccess(_) | keyring::Error::PlatformFailure(_)
        );
        Failure { text: e.to_string(), no_backend }
    }
}

/// The store behind `Guarded`: like `SecretStore`, with a failure that says what kind it is.
trait Backend: Send + Sync {
    fn load(&self, key: &str) -> Result<Option<String>, Failure>;
    fn save(&self, key: &str, value: &str) -> Result<(), Failure>;
    fn delete(&self, key: &str) -> Result<(), Failure>;
}

/// L7 A store that was down is tried once more after this long, in case it was a D-Bus hiccup.
const RETRY_AFTER: Duration = Duration::from_secs(30);

/// L5 A store that falls back to memory the first time the real one has no backend. L7 One
/// retry on the first call 30 s later; if that fails too, memory for good.
struct Guarded<B: Backend> {
    real: B,
    memory: MemoryStore,
    down: AtomicBool,
    said: AtomicBool,
    down_since: Mutex<Option<Instant>>,
    retried: AtomicBool,
    retry_after: Duration,
}

impl<B: Backend> Guarded<B> {
    fn new(real: B) -> Self {
        Guarded::with_retry(real, RETRY_AFTER)
    }

    fn with_retry(real: B, retry_after: Duration) -> Self {
        Guarded {
            real,
            memory: MemoryStore::default(),
            down: AtomicBool::new(false),
            said: AtomicBool::new(false),
            down_since: Mutex::new(None),
            retried: AtomicBool::new(false),
            retry_after,
        }
    }

    /// L7 True once, for the first call after the wait: the real store is asked again.
    fn time_to_retry(&self) -> bool {
        let since = *self.down_since.lock().unwrap_or_else(|p| p.into_inner());
        since.is_some_and(|t| t.elapsed() >= self.retry_after) && !self.retried.swap(true, Ordering::Relaxed)
    }

    /// Runs on the real store; a "no backend" failure switches to memory (said once) and
    /// `mem` answers instead.
    fn run<T>(
        &self,
        real: impl FnOnce(&B) -> Result<T, Failure>,
        mem: impl FnOnce(&MemoryStore) -> Result<T, String>,
    ) -> Result<T, String> {
        if self.down.load(Ordering::Relaxed) && self.time_to_retry() {
            self.down.store(false, Ordering::Relaxed);
        }
        if !self.down.load(Ordering::Relaxed) {
            match real(&self.real) {
                Ok(v) => return Ok(v),
                Err(f) if f.no_backend => {
                    self.down.store(true, Ordering::Relaxed);
                    self.down_since.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert_with(Instant::now);
                    if !self.said.swap(true, Ordering::Relaxed) {
                        eprintln!(
                            "secrets: no Secret Service ({}). Sign-ins stay in memory until the app closes.",
                            f.text
                        );
                    }
                }
                Err(f) => return Err(f.text),
            }
        }
        mem(&self.memory)
    }
}

impl<B: Backend> SecretStore for Guarded<B> {
    fn load(&self, key: &str) -> Result<Option<String>, String> {
        self.run(|r| r.load(key), |m| m.load(key))
    }

    fn save(&self, key: &str, value: &str) -> Result<(), String> {
        self.run(|r| r.save(key, value), |m| m.save(key, value))
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        self.run(|r| r.delete(key), |m| m.delete(key))
    }
}

/// One credential-store service name. On Windows the entries' target names hold it.
struct Service(&'static str);

impl Backend for Service {
    fn load(&self, key: &str) -> Result<Option<String>, Failure> {
        match keyring::Entry::new(self.0, key).and_then(|e| e.get_password()) {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(Failure::of(&e)),
        }
    }

    fn save(&self, key: &str, value: &str) -> Result<(), Failure> {
        keyring::Entry::new(self.0, key)
            .and_then(|e| e.set_password(value))
            .map_err(|e| Failure::of(&e))
    }

    fn delete(&self, key: &str) -> Result<(), Failure> {
        match keyring::Entry::new(self.0, key).and_then(|e| e.delete_credential()) {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(Failure::of(&e)),
        }
    }
}

impl SecretStore for Service {
    fn load(&self, key: &str) -> Result<Option<String>, String> {
        Backend::load(self, key).map_err(|f| f.text)
    }

    fn save(&self, key: &str, value: &str) -> Result<(), String> {
        Backend::save(self, key, value).map_err(|f| f.text)
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        Backend::delete(self, key).map_err(|f| f.text)
    }
}

/// V102-02 The entry under the new name, else the old name's, copied over the first time
/// it's needed. The old entry stays.
fn load_or_copy(new: &dyn SecretStore, old: &dyn SecretStore, key: &str) -> Result<Option<String>, String> {
    if let Some(value) = new.load(key)? {
        return Ok(Some(value));
    }
    let Some(value) = old.load(key)? else {
        return Ok(None);
    };
    new.save(key, &value)?;
    Ok(Some(value))
}

/// A token (or the proxy) removed in the app goes under the old name too, so the next
/// read doesn't copy it back.
fn delete_both(new: &dyn SecretStore, old: &dyn SecretStore, key: &str) -> Result<(), String> {
    new.delete(key)?;
    old.delete(key)
}

#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl MemoryStore {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl SecretStore for MemoryStore {
    fn load(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.map().get(key).cloned())
    }

    fn save(&self, key: &str, value: &str) -> Result<(), String> {
        self.map().insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        self.map().remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_never_show_in_debug_output() {
        let s = Secret {
            access: "topsecret".into(),
            refresh: None,
            client_id: "c".into(),
        };
        assert!(!format!("{s:?}").contains("topsecret"));
    }

    /// Touches the real Credential Manager: `cargo test -p cyex-auth -- --ignored`.
    #[test]
    #[ignore]
    fn keyring_round_trip() {
        let store = KeyringStore;
        let key = "selftest.helix";
        store.save(key, "value").unwrap();
        assert_eq!(store.load(key).unwrap().as_deref(), Some("value"));
        store.delete(key).unwrap();
        assert_eq!(store.load(key).unwrap(), None);
        store.delete(key).unwrap();
    }

    #[test]
    fn old_entries_are_copied_once_and_go_when_deleted() {
        let (new, old) = (MemoryStore::default(), MemoryStore::default());
        old.save("1.gql", "from before").unwrap();
        assert_eq!(load_or_copy(&new, &old, "1.gql").unwrap().as_deref(), Some("from before"));
        // Copied, and the old entry stays.
        assert_eq!(new.load("1.gql").unwrap().as_deref(), Some("from before"));
        assert_eq!(old.load("1.gql").unwrap().as_deref(), Some("from before"));
        // Once there's a new entry, it wins.
        new.save("1.gql", "refreshed").unwrap();
        assert_eq!(load_or_copy(&new, &old, "1.gql").unwrap().as_deref(), Some("refreshed"));
        // A removed token doesn't come back from the old name.
        delete_both(&new, &old, "1.gql").unwrap();
        assert_eq!(load_or_copy(&new, &old, "1.gql").unwrap(), None);
        assert_eq!(load_or_copy(&new, &old, "2.helix").unwrap(), None);
    }

    /// A store that is never there, or fails on one entry, for the L5 tests.
    struct Fake {
        no_backend: bool,
        calls: Mutex<u32>,
    }

    impl Fake {
        fn fail<T>(&self) -> Result<T, Failure> {
            *self.calls.lock().unwrap() += 1;
            Err(Failure { text: "boom".into(), no_backend: self.no_backend })
        }
    }

    impl Backend for Fake {
        fn load(&self, _: &str) -> Result<Option<String>, Failure> {
            self.fail()
        }
        fn save(&self, _: &str, _: &str) -> Result<(), Failure> {
            self.fail()
        }
        fn delete(&self, _: &str) -> Result<(), Failure> {
            self.fail()
        }
    }

    #[test]
    fn l5_without_a_secret_service_tokens_stay_in_memory() {
        let g = Guarded::new(Fake { no_backend: true, calls: Mutex::new(0) });
        // The first call finds out; its save lands in memory.
        g.save("1.helix", "tok").unwrap();
        assert!(g.down.load(Ordering::Relaxed));
        assert_eq!(g.load("1.helix").unwrap().as_deref(), Some("tok"));
        g.delete("1.helix").unwrap();
        assert_eq!(g.load("1.helix").unwrap(), None);
        // After that the real store isn't asked again.
        assert_eq!(*g.real.calls.lock().unwrap(), 1);
    }

    #[test]
    fn l7_one_retry_after_the_wait_then_memory_for_good() {
        let g = Guarded::with_retry(Fake { no_backend: true, calls: Mutex::new(0) }, Duration::ZERO);
        g.save("1.helix", "tok").unwrap();
        assert_eq!(*g.real.calls.lock().unwrap(), 1);
        // The next call is the retry; it fails again, so it is the last.
        g.save("1.helix", "tok").unwrap();
        assert_eq!(*g.real.calls.lock().unwrap(), 2);
        g.load("1.helix").unwrap();
        g.load("1.helix").unwrap();
        assert!(g.down.load(Ordering::Relaxed));
        assert_eq!(*g.real.calls.lock().unwrap(), 2);
    }

    #[test]
    fn l7_no_retry_before_the_wait() {
        let g = Guarded::new(Fake { no_backend: true, calls: Mutex::new(0) });
        g.save("a", "b").unwrap();
        g.load("a").unwrap();
        assert_eq!(*g.real.calls.lock().unwrap(), 1);
    }

    #[test]
    fn l5_a_failure_on_one_entry_is_still_an_error() {
        let g = Guarded::new(Fake { no_backend: false, calls: Mutex::new(0) });
        assert_eq!(g.save("1.helix", "tok").unwrap_err(), "boom");
        assert!(!g.down.load(Ordering::Relaxed));
        assert!(g.load("1.helix").is_err());
    }

    #[test]
    fn l5_only_a_missing_store_counts_as_down() {
        assert!(Failure::of(&keyring::Error::PlatformFailure("no bus".into())).no_backend);
        assert!(Failure::of(&keyring::Error::NoDefaultStore).no_backend);
        assert!(Failure::of(&keyring::Error::NoStorageAccess("locked".into())).no_backend);
        assert!(!Failure::of(&keyring::Error::BadEncoding(vec![])).no_backend);
        assert!(!Failure::of(&keyring::Error::TooLong("x".into(), 1)).no_backend);
    }

    #[test]
    fn stored_form_is_small_enough_for_the_credential_manager() {
        // The Windows limit is 2560 bytes of UTF-16, so 1280 characters. (The Secret Service has none.)
        let s = Secret {
            access: "a".repeat(30),
            refresh: Some("r".repeat(50)),
            client_id: "c".repeat(30),
        };
        assert!(serde_json::to_string(&s).unwrap().len() < 400);
    }
}
