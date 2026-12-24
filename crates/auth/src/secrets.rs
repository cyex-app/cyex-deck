//! Token storage. Real tokens go to the Windows Credential Manager (Linux: the Secret Service,
//! through keyring), one entry per account and token kind. Tests use the in-memory store.
//! Entries saved under the app's old name are copied to the new one the first time they're
//! read (V102-02; Windows only).
//!
//! L5 Linux with no Secret Service (no daemon, or it can't be reached): said once, then every
//! token stays in memory for the session. Never in a file.
//!
//! L110 Linux: every Secret Service call runs on its own thread and is given up on after
//! `ANSWER_WITHIN` (a locked keyring waits on its unlock prompt for as long as the prompt is
//! open). Until the prompt is answered the session's memory answers; once it's unlocked what
//! was missed goes over and `on_back` runs (the app reads the tokens again). A dismissed
//! prompt gets one more try (the keyring may have been unlocked elsewhere); a second one
//! leaves memory for the rest of the run, as with no keyring at all.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, mpsc};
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
static SHARED: LazyLock<Guarded<Timed<Service>>> = LazyLock::new(|| {
    let name = SERVICE_NAME.get().copied().unwrap_or(SLUG);
    Guarded::new(Timed::new(Service(name), ANSWER_WITHIN, poke_shared))
});

/// L111 The Secret Service name off Windows, if not the app's own (a mocks build's test copy).
static SERVICE_NAME: OnceLock<&'static str> = OnceLock::new();

/// L110 How long a Secret Service call may take before the session's memory answers instead.
/// An unlocked keyring answers in milliseconds; this covers a daemon that's still starting.
const ANSWER_WITHIN: Duration = Duration::from_secs(3);

/// L110 The key read to find out whether the store answers. Never written.
const PROBE: &str = "keyring-probe";

/// L110 A call given up on has ended: one read lets the store come back (or stay in memory).
fn poke_shared() {
    let _ = SHARED.load(PROBE);
}

/// L5 True once tokens are kept in memory only because there's no Secret Service.
pub fn memory_only() -> bool {
    SHARED.down.load(Ordering::Relaxed)
}

/// L110 True while tokens are in memory because the keyring hasn't answered yet (locked, its
/// unlock prompt open). A first read finds out.
pub fn waiting_on_keyring() -> bool {
    let _ = SHARED.load(PROBE);
    SHARED.down.load(Ordering::Relaxed) && SHARED.slow.load(Ordering::Relaxed)
}

/// L110 Runs once each time the keyring answers again after keeping the app waiting.
/// Off Windows only; set once.
pub fn on_back(f: impl Fn() + Send + Sync + 'static) {
    let _ = SHARED.back.set(Box::new(f));
}

/// L111 Off Windows: the Secret Service name to use instead of the app's own. Must run before
/// any token is read; later calls change nothing. A mocks build gives each test data folder its
/// own, so a test copy never reads or overwrites the real sign-ins.
pub fn use_service_name(name: String) {
    let _ = SERVICE_NAME.set(Box::leak(name.into_boxed_str()));
}

/// L111 A stable name for a test data folder: `<app>-test-<16 hex>` (FNV-1a of the path).
pub fn test_service_name(data_dir: &str) -> String {
    let hash = data_dir
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{SLUG}-test-{hash:016x}")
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
    /// L110 The store didn't answer in time; the call may still be running.
    slow: bool,
}

impl Failure {
    fn of(e: &keyring::Error) -> Failure {
        let no_backend = matches!(
            e,
            keyring::Error::NoDefaultStore | keyring::Error::NoStorageAccess(_) | keyring::Error::PlatformFailure(_)
        );
        Failure { text: e.to_string(), no_backend, slow: false }
    }

    /// L110 A call given up on after `ANSWER_WITHIN`.
    fn slow() -> Failure {
        Failure { text: "the keyring didn't answer in time (locked?)".into(), no_backend: true, slow: true }
    }
}

/// L110 What became of calls the caller stopped waiting for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Late {
    /// Nothing is running late, or all of it ended well.
    Done,
    /// At least one is still running (an unlock prompt is open).
    Running,
    /// One ended in a failure (the prompt was dismissed).
    Failed,
}

/// The store behind `Guarded`: like `SecretStore`, with a failure that says what kind it is.
trait Backend: Send + Sync {
    fn load(&self, key: &str) -> Result<Option<String>, Failure>;
    fn save(&self, key: &str, value: &str) -> Result<(), Failure>;
    fn delete(&self, key: &str) -> Result<(), Failure>;
    /// L110 Takes what became of calls given up on (`Timed`); other stores never give up.
    fn late(&self) -> Late {
        Late::Done
    }
}

/// L110 A store whose calls each run on their own thread; the caller waits at most `within`
/// (then `Failure::slow`). When a call that was given up on ends, `poke` runs.
struct Timed<B> {
    inner: Arc<B>,
    within: Duration,
    /// Calls that haven't ended, given up on or not.
    running: Arc<AtomicUsize>,
    /// 0 nothing late, 1 a late call ended well, 2 a late call failed (sticky until taken).
    late: Arc<AtomicU8>,
    poke: fn(),
}

impl<B: Backend + 'static> Timed<B> {
    fn new(inner: B, within: Duration, poke: fn()) -> Self {
        Timed {
            inner: Arc::new(inner),
            within,
            running: Arc::default(),
            late: Arc::default(),
            poke,
        }
    }

    fn call<T: Send + 'static>(&self, op: impl FnOnce(&B) -> Result<T, Failure> + Send + 'static) -> Result<T, Failure> {
        let (tx, rx) = mpsc::channel();
        // Whoever takes the sender first decides: the thread (it answers) or the caller (it gave up).
        let slot = Arc::new(Mutex::new(Some(tx)));
        let theirs = slot.clone();
        let (inner, running, late, poke) = (self.inner.clone(), self.running.clone(), self.late.clone(), self.poke);
        running.fetch_add(1, Ordering::SeqCst);
        let spawned = std::thread::Builder::new().name("keyring".into()).spawn(move || {
            let result = op(&inner);
            let ok = result.is_ok();
            let tx = theirs.lock().unwrap_or_else(|p| p.into_inner()).take();
            let given_up = tx.is_none();
            match tx {
                Some(tx) => {
                    let _ = tx.send(result);
                }
                None => {
                    late.fetch_max(if ok { 1 } else { 2 }, Ordering::SeqCst);
                }
            }
            running.fetch_sub(1, Ordering::SeqCst);
            if given_up {
                poke();
            }
        });
        if let Err(e) = spawned {
            self.running.fetch_sub(1, Ordering::SeqCst);
            return Err(Failure { text: e.to_string(), no_backend: false, slow: false });
        }
        match rx.recv_timeout(self.within) {
            Ok(result) => result,
            Err(_) if slot.lock().unwrap_or_else(|p| p.into_inner()).take().is_some() => Err(Failure::slow()),
            // The answer came just as the wait ran out: it's on its way.
            Err(_) => rx.recv().unwrap_or_else(|_| Err(Failure::slow())),
        }
    }
}

impl<B: Backend + 'static> Backend for Timed<B> {
    fn load(&self, key: &str) -> Result<Option<String>, Failure> {
        let key = key.to_owned();
        self.call(move |b| b.load(&key))
    }

    fn save(&self, key: &str, value: &str) -> Result<(), Failure> {
        let (key, value) = (key.to_owned(), value.to_owned());
        self.call(move |b| b.save(&key, &value))
    }

    fn delete(&self, key: &str) -> Result<(), Failure> {
        let key = key.to_owned();
        self.call(move |b| b.delete(&key))
    }

    fn late(&self) -> Late {
        if self.running.load(Ordering::SeqCst) > 0 {
            return Late::Running;
        }
        match self.late.swap(0, Ordering::SeqCst) {
            2 => Late::Failed,
            _ => Late::Done,
        }
    }
}

/// L7 A store that was down is tried once more after this long, in case it was a D-Bus hiccup.
const RETRY_AFTER: Duration = Duration::from_secs(30);

/// L5 A store that falls back to memory the first time the real one has no backend. L7 One
/// retry on the first call 30 s later; if that fails too, memory for good. L52 A retry that
/// finds the store back first replays, in order, what was saved and deleted in memory, then
/// drops memory; one that can't replay it all stays in memory. Only that one call asks the
/// real store while the retry runs; the others answer from memory.
struct Guarded<B: Backend> {
    real: B,
    kept: Mutex<Kept>,
    down: AtomicBool,
    said: AtomicBool,
    down_since: Mutex<Option<Instant>>,
    retried: AtomicBool,
    retry_after: Duration,
    /// L110 Down because the store didn't answer in time, not because it isn't there.
    slow: AtomicBool,
    /// L110 Runs after the store came back from `slow`.
    back: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

/// L52 What the session keeps while the store is down, and the changes the store missed.
#[derive(Default)]
struct Kept {
    memory: HashMap<String, String>,
    missed: Vec<Change>,
}

#[derive(Clone, Debug, PartialEq)]
enum Change {
    Save(String, String),
    Delete(String),
}

impl<B: Backend> Guarded<B> {
    fn new(real: B) -> Self {
        Guarded::with_retry(real, RETRY_AFTER)
    }

    fn with_retry(real: B, retry_after: Duration) -> Self {
        Guarded {
            real,
            kept: Mutex::default(),
            down: AtomicBool::new(false),
            said: AtomicBool::new(false),
            down_since: Mutex::new(None),
            retried: AtomicBool::new(false),
            retry_after,
            slow: AtomicBool::new(false),
            back: OnceLock::new(),
        }
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// L7 True once, for the first call after the wait: the real store is asked again.
    fn time_to_retry(&self) -> bool {
        let since = *self.down_since.lock().unwrap_or_else(|p| p.into_inner());
        since.is_some_and(|t| t.elapsed() >= self.retry_after) && !self.retried.swap(true, Ordering::Relaxed)
    }

    /// L52 The retry: the missed changes go to the real store in order (outside the lock, so
    /// the other calls keep answering from memory), then, with none left, memory goes and the
    /// real store answers again. A failed change and those after it stay for memory.
    fn recover(&self) -> bool {
        loop {
            let batch = std::mem::take(&mut self.kept().missed);
            for (i, change) in batch.iter().enumerate() {
                let done = match change {
                    Change::Save(k, v) => self.real.save(k, v),
                    Change::Delete(k) => self.real.delete(k),
                };
                if let Err(f) = done {
                    let mut kept = self.kept();
                    let mut rest = batch[i..].to_vec();
                    rest.append(&mut kept.missed);
                    kept.missed = rest;
                    drop(kept);
                    self.went_down(&f);
                    eprintln!("secrets: the Secret Service is still out ({}). Sign-ins stay in memory.", f.text);
                    return false;
                }
            }
            let mut kept = self.kept();
            if kept.missed.is_empty() {
                *kept = Kept::default();
                self.down.store(false, Ordering::Relaxed);
                eprintln!("secrets: the Secret Service is back; sign-ins are kept again.");
                return true;
            }
        }
    }

    /// Runs on the real store; a "no backend" failure switches to memory (said once) and
    /// `mem` answers instead.
    /// Notes why the store is out: L110 waiting on it (`slow`), or L7 gone (the 30 s retry clock).
    fn went_down(&self, f: &Failure) {
        if f.slow {
            self.slow.store(true, Ordering::Relaxed);
        } else {
            self.down_since.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert_with(Instant::now);
        }
    }

    /// L110 While the store keeps the app waiting: nothing until the late calls end. Then one
    /// caller replays what was missed. After a failure among them (a dismissed prompt) that
    /// happens once more; a second one means memory for good.
    fn after_wait(&self) {
        match self.real.late() {
            Late::Running => {}
            Late::Failed => {
                if !self.slow.swap(false, Ordering::Relaxed) {
                    return;
                }
                // Dismissed, but it may have been unlocked some other way: one more try (one
                // more prompt at most), then memory for the rest of the run.
                if self.retried.swap(true, Ordering::Relaxed) {
                    eprintln!("secrets: the keyring stayed locked. Sign-ins stay in memory until the app closes.");
                } else if self.recover()
                    && let Some(back) = self.back.get()
                {
                    back();
                }
            }
            Late::Done => {
                if self.slow.swap(false, Ordering::Relaxed)
                    && self.recover()
                    && let Some(back) = self.back.get()
                {
                    back();
                }
            }
        }
    }

    fn run<T>(&self, real: impl FnOnce(&B) -> Result<T, Failure>, mem: impl FnOnce(&mut Kept) -> T) -> Result<T, String> {
        if self.down.load(Ordering::Relaxed) {
            if self.slow.load(Ordering::Relaxed) {
                self.after_wait();
            } else if self.time_to_retry() {
                self.recover();
            }
            let mut kept = self.kept();
            if self.down.load(Ordering::Relaxed) {
                return Ok(mem(&mut kept));
            }
        }
        match real(&self.real) {
            Ok(v) => Ok(v),
            Err(f) if f.no_backend => {
                let mut kept = self.kept();
                self.down.store(true, Ordering::Relaxed);
                self.went_down(&f);
                if !self.said.swap(true, Ordering::Relaxed) {
                    eprintln!("secrets: no Secret Service ({}). Sign-ins stay in memory until the app closes.", f.text);
                }
                Ok(mem(&mut kept))
            }
            Err(f) => Err(f.text),
        }
    }
}

impl<B: Backend> SecretStore for Guarded<B> {
    fn load(&self, key: &str) -> Result<Option<String>, String> {
        self.run(|r| r.load(key), |k| k.memory.get(key).cloned())
    }

    fn save(&self, key: &str, value: &str) -> Result<(), String> {
        self.run(
            |r| r.save(key, value),
            |k| {
                k.memory.insert(key.to_owned(), value.to_owned());
                k.missed.push(Change::Save(key.to_owned(), value.to_owned()));
            },
        )
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        self.run(
            |r| r.delete(key),
            |k| {
                k.memory.remove(key);
                k.missed.push(Change::Delete(key.to_owned()));
            },
        )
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
            Err(Failure { text: "boom".into(), no_backend: self.no_backend, slow: false })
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

    /// A store that is down until `up` is set, then keeps entries; every call is logged.
    #[derive(Default)]
    struct Flaky {
        up: AtomicBool,
        fail_saves_of: Option<&'static str>,
        entries: Mutex<HashMap<String, String>>,
        log: Mutex<Vec<String>>,
    }

    impl Flaky {
        fn gate(&self, what: String) -> Result<(), Failure> {
            self.log.lock().unwrap().push(what);
            if self.up.load(Ordering::Relaxed) {
                Ok(())
            } else {
                Err(Failure { text: "no bus".into(), no_backend: true, slow: false })
            }
        }
    }

    impl Backend for Flaky {
        fn load(&self, k: &str) -> Result<Option<String>, Failure> {
            self.gate(format!("load {k}"))?;
            Ok(self.entries.lock().unwrap().get(k).cloned())
        }
        fn save(&self, k: &str, v: &str) -> Result<(), Failure> {
            self.gate(format!("save {k}"))?;
            if self.fail_saves_of == Some(k) {
                return Err(Failure { text: "locked".into(), no_backend: true, slow: false });
            }
            self.entries.lock().unwrap().insert(k.into(), v.into());
            Ok(())
        }
        fn delete(&self, k: &str) -> Result<(), Failure> {
            self.gate(format!("delete {k}"))?;
            self.entries.lock().unwrap().remove(k);
            Ok(())
        }
    }

    #[test]
    fn l52_a_recovered_store_gets_what_happened_while_it_was_down() {
        let real = Flaky::default();
        // A token from before the outage, signed out during it.
        real.entries.lock().unwrap().insert("old.helix".into(), "gone".into());
        let mut g = Guarded::new(real);
        g.save("1.helix", "first").unwrap();
        assert!(g.down.load(Ordering::Relaxed));
        g.delete("old.helix").unwrap();
        g.save("1.helix", "refreshed").unwrap();
        g.save("tmp", "x").unwrap();
        g.delete("tmp").unwrap();
        g.real.up.store(true, Ordering::Relaxed);
        g.real.log.lock().unwrap().clear();
        g.retry_after = Duration::ZERO;
        // The next call is the retry: the changes go over in order, then it reads the store.
        assert_eq!(g.load("1.helix").unwrap().as_deref(), Some("refreshed"));
        assert_eq!(
            *g.real.log.lock().unwrap(),
            ["save 1.helix", "delete old.helix", "save 1.helix", "save tmp", "delete tmp", "load 1.helix"]
        );
        assert!(!g.down.load(Ordering::Relaxed));
        assert!(g.kept().memory.is_empty() && g.kept().missed.is_empty());
        let entries = g.real.entries.lock().unwrap().clone();
        assert_eq!(entries, HashMap::from([("1.helix".to_owned(), "refreshed".to_owned())]));
        // From now on the real store answers.
        g.save("2.gql", "t").unwrap();
        assert_eq!(g.real.entries.lock().unwrap().get("2.gql").map(String::as_str), Some("t"));
    }

    #[test]
    fn l52_a_replay_that_fails_stays_in_memory() {
        let real = Flaky { fail_saves_of: Some("b"), ..Flaky::default() };
        let mut g = Guarded::new(real);
        g.save("a", "1").unwrap();
        g.save("b", "2").unwrap();
        g.save("c", "3").unwrap();
        g.real.up.store(true, Ordering::Relaxed);
        g.retry_after = Duration::ZERO;
        // "a" goes over, "b" fails: memory answers, with all three, for good.
        assert_eq!(g.load("c").unwrap().as_deref(), Some("3"));
        assert!(g.down.load(Ordering::Relaxed));
        assert_eq!(g.kept().missed, [Change::Save("b".into(), "2".into()), Change::Save("c".into(), "3".into())]);
        assert_eq!(g.load("a").unwrap().as_deref(), Some("1"));
        assert_eq!(g.load("b").unwrap().as_deref(), Some("2"));
        assert_eq!(*g.real.log.lock().unwrap().last().unwrap(), "save b");
    }

    #[test]
    fn l52_one_call_retries_the_others_answer_from_memory() {
        let g = std::sync::Arc::new(Guarded::with_retry(Fake { no_backend: true, calls: Mutex::new(0) }, Duration::ZERO));
        g.save("a", "b").unwrap();
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let g = g.clone();
                std::thread::spawn(move || g.load("a").unwrap())
            })
            .collect();
        for t in threads {
            assert_eq!(t.join().unwrap().as_deref(), Some("b"));
        }
        // The first save, then the retry's one replayed save; no thread raced past it.
        assert_eq!(*g.real.calls.lock().unwrap(), 2);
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

    /// A keyring behind an unlock prompt: every call waits until `answer` is set, then works
    /// (unlocked) or fails (dismissed).
    #[derive(Default)]
    struct Locked {
        answer: Mutex<Option<bool>>,
        turned: std::sync::Condvar,
        entries: Mutex<HashMap<String, String>>,
    }

    impl Locked {
        fn wait(&self) -> Result<(), Failure> {
            let mut a = self.answer.lock().unwrap();
            while a.is_none() {
                a = self.turned.wait(a).unwrap();
            }
            if a.unwrap() { Ok(()) } else { Err(Failure { text: "dismissed".into(), no_backend: true, slow: false }) }
        }
        fn answer(&self, unlocked: bool) {
            *self.answer.lock().unwrap() = Some(unlocked);
            self.turned.notify_all();
        }
    }

    impl Backend for Arc<Locked> {
        fn load(&self, k: &str) -> Result<Option<String>, Failure> {
            self.wait()?;
            Ok(self.entries.lock().unwrap().get(k).cloned())
        }
        fn save(&self, k: &str, v: &str) -> Result<(), Failure> {
            self.wait()?;
            self.entries.lock().unwrap().insert(k.into(), v.into());
            Ok(())
        }
        fn delete(&self, k: &str) -> Result<(), Failure> {
            self.wait()?;
            self.entries.lock().unwrap().remove(k);
            Ok(())
        }
    }

    fn until(what: impl Fn() -> bool) {
        let start = Instant::now();
        while !what() {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn no_poke() {}

    #[test]
    fn l110_a_locked_keyring_doesnt_hold_the_caller_and_comes_back_once_unlocked() {
        let locked = Arc::new(Locked::default());
        locked.entries.lock().unwrap().insert("1.helix".into(), "stored".into());
        let g = Guarded::new(Timed::new(locked.clone(), Duration::from_millis(50), no_poke));
        let backs = Arc::new(AtomicUsize::new(0));
        let b = backs.clone();
        let _ = g.back.set(Box::new(move || {
            b.fetch_add(1, Ordering::SeqCst);
        }));
        let start = Instant::now();
        // The prompt is open: the read gives up and memory answers (nothing there yet).
        assert_eq!(g.load("1.helix").unwrap(), None);
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(g.down.load(Ordering::Relaxed) && g.slow.load(Ordering::Relaxed));
        // A sign-in meanwhile lands in memory; later calls don't wait at all.
        let start = Instant::now();
        g.save("2.gql", "new").unwrap();
        assert_eq!(g.load("2.gql").unwrap().as_deref(), Some("new"));
        assert!(start.elapsed() < Duration::from_millis(40));
        // Unlocked: the next call replays the sign-in, then the store answers again.
        locked.answer(true);
        until(|| g.real.running.load(Ordering::SeqCst) == 0);
        assert_eq!(g.load("1.helix").unwrap().as_deref(), Some("stored"));
        assert!(!g.down.load(Ordering::Relaxed));
        assert_eq!(locked.entries.lock().unwrap().get("2.gql").map(String::as_str), Some("new"));
        assert_eq!(backs.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn l110_a_dismissed_prompt_gets_one_more_try_then_memory_for_the_run() {
        let locked = Arc::new(Locked::default());
        let g = Guarded::with_retry(Timed::new(locked.clone(), Duration::from_millis(50), no_poke), Duration::ZERO);
        g.save("1.helix", "tok").unwrap();
        assert!(g.slow.load(Ordering::Relaxed));
        locked.answer(false);
        until(|| g.real.running.load(Ordering::SeqCst) == 0);
        // The one more try fails at once (dismissed again): memory from now on.
        assert_eq!(g.load("1.helix").unwrap().as_deref(), Some("tok"));
        assert!(g.down.load(Ordering::Relaxed) && !g.slow.load(Ordering::Relaxed));
        assert!(g.retried.load(Ordering::Relaxed));
        // No more prompts: the store isn't asked again, even after the L7 wait.
        g.load("1.helix").unwrap();
        assert!(locked.entries.lock().unwrap().is_empty());
        // The second try's thread answers first and counts itself out after.
        until(|| g.real.running.load(Ordering::SeqCst) == 0);
    }

    #[test]
    fn l110_dismissed_but_unlocked_elsewhere_comes_back() {
        let locked = Arc::new(Locked::default());
        let g = Guarded::new(Timed::new(locked.clone(), Duration::from_millis(50), no_poke));
        g.save("1.helix", "tok").unwrap();
        // The prompt is dismissed, then the keyring is unlocked from somewhere else.
        locked.answer(false);
        until(|| g.real.running.load(Ordering::SeqCst) == 0);
        locked.answer(true);
        assert_eq!(g.load("1.helix").unwrap().as_deref(), Some("tok"));
        assert!(!g.down.load(Ordering::Relaxed));
        assert_eq!(locked.entries.lock().unwrap().get("1.helix").map(String::as_str), Some("tok"));
    }

    static POKED: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn l110_a_late_answer_pokes_the_store() {
        let locked = Arc::new(Locked::default());
        let t = Timed::new(locked.clone(), Duration::from_millis(20), || {
            POKED.fetch_add(1, Ordering::SeqCst);
        });
        assert!(Backend::load(&t, "a").unwrap_err().slow);
        assert_eq!(t.late(), Late::Running);
        locked.answer(true);
        until(|| POKED.load(Ordering::SeqCst) == 1);
        assert_eq!(t.late(), Late::Done);
        // In time: answered directly, no poke.
        assert!(matches!(Backend::load(&t, "a"), Ok(None)));
        assert_eq!(POKED.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn l111_test_service_names_are_stable_and_per_folder() {
        let a = test_service_name("/home/yx/cyex-test/t1");
        assert_eq!(a, test_service_name("/home/yx/cyex-test/t1"));
        assert_ne!(a, test_service_name("/home/yx/cyex-test/t2"));
        assert!(a.starts_with(&format!("{SLUG}-test-")) && a.len() == SLUG.len() + 6 + 16);
        assert_eq!(test_service_name(""), format!("{SLUG}-test-cbf29ce484222325"));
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
