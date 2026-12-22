//! V117-03 Helix's points bucket, shared by every call with the same sign-in. Twitch gives a
//! client and user 800 points a minute and says what is left after each call
//! (`Ratelimit-Remaining`, `Ratelimit-Reset`). Calls wait for the reset when the bucket is nearly
//! empty, a 429 from an empty bucket waits for the reset and goes again, and the same GET asked
//! twice at once is sent once. A 429 with points left is something else (an EventSub cap):
//! that one comes back as it is, never retried.
//!
//! V117-18 A user's action (any write, or a read inside [`as_user`]) that waits longer than
//! [`BUSY_AFTER`] for room tells the app (`on_busy`), which shows a small note until it goes.
//!
//! Every Helix request goes through [`crate::http`]'s `limited_to`, which hands them here.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::sync::watch;

use crate::http::{RateLimit, once};
use crate::{Error, Result};

/// Points kept back for what the user does by hand.
const RESERVE: u32 = 10;
/// Calls at once while the bucket's state is unknown (before the first answer).
const FIRST_IN_FLIGHT: u32 = 20;
/// The longest wait for a reset (Twitch's bucket is full again within a minute).
const MAX_WAIT: Duration = Duration::from_secs(60);
/// The least wait after a 429 whose reset time has passed already.
const MIN_WAIT: Duration = Duration::from_millis(250);
/// A 429 from an empty bucket goes again at most this often.
const RETRIES: u32 = 3;
/// How often a call waiting for room looks again.
const POLL: Duration = Duration::from_millis(100);
/// V117-18 A user's call that waits this long for room is reported as busy.
const BUSY_AFTER: Duration = Duration::from_secs(2);

tokio::task_local! {
    /// V117-18 The call in this task is the user's own.
    static USER: bool;
}

/// V117-18 Runs `f` as the user's own action: a wait for room inside it is reported ([`on_busy`]).
/// Writes (ban, follow, timeout...) count without this; reads a user asked for need it.
pub async fn as_user<F: Future>(f: F) -> F::Output {
    USER.scope(true, f).await
}

/// V117-18 Called with `true` when the first user's call has waited past [`BUSY_AFTER`], with
/// `false` when none waits any more.
pub fn on_busy(f: impl Fn(bool) + Send + Sync + 'static) {
    *locked(&LIMITER.on_busy) = Some(Arc::new(f));
}

/// Which bucket a request draws on: the host, the client id and the sign-in, hashed (the token
/// itself is never kept). `None`: not a Helix request.
pub(crate) fn key_of(req: &reqwest::Request) -> Option<u64> {
    let url = req.url();
    if !url.path().starts_with("/helix/") {
        return None;
    }
    let client = req.headers().get("client-id")?;
    let mut h = DefaultHasher::new();
    (url.host_str(), url.port_or_known_default()).hash(&mut h);
    client.as_bytes().hash(&mut h);
    req.headers().get("authorization").map(|v| v.as_bytes()).hash(&mut h);
    Some(h.finish())
}

/// One bucket as last reported, and the calls out against it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Bucket {
    /// Points left after the newest answer; `None` before any.
    remaining: Option<u32>,
    /// When the bucket is full again.
    reset_at: Option<Instant>,
    in_flight: u32,
}

impl Bucket {
    /// `None`: start now (counted in flight). Else ask again at that time.
    fn admit(&mut self, now: Instant) -> Option<Instant> {
        if self.reset_at.is_some_and(|r| r <= now) {
            // Full again: what we knew is stale.
            self.remaining = None;
            self.reset_at = None;
        }
        match (self.remaining, self.reset_at) {
            (Some(left), Some(reset)) if left.saturating_sub(self.in_flight) <= RESERVE => return Some(reset),
            (None, _) if self.in_flight >= FIRST_IN_FLIGHT => return Some(now + POLL),
            _ => {}
        }
        self.in_flight += 1;
        None
    }

    /// One call ended with `status` and the headers it had. True: a 429 from an empty bucket,
    /// worth sending again after the reset.
    fn settle(&mut self, now: Instant, now_unix: i64, status: u16, seen: Option<RateLimit>) -> bool {
        self.in_flight = self.in_flight.saturating_sub(1);
        let empty = status == 429 && seen.is_some_and(|l| l.remaining == 0);
        if let Some(l) = seen {
            let wait = (l.reset - now_unix).clamp(0, MAX_WAIT.as_secs() as i64) as u64;
            let mut at = now + Duration::from_secs(wait);
            if empty {
                at = at.max(now + MIN_WAIT);
            }
            // Answers arrive out of order: within one window the lowest count is the newest.
            let same_window = self.reset_at.is_some_and(|r| r + Duration::from_secs(1) >= at);
            self.remaining = Some(match self.remaining {
                Some(prev) if same_window => prev.min(l.remaining),
                _ => l.remaining,
            });
            self.reset_at = Some(match self.reset_at {
                Some(r) if same_window => r.max(at),
                _ => at,
            });
        }
        empty
    }
}

/// What a duplicate GET gets from the one that went: the body, or Twitch's error. A network
/// error isn't shared (the waiting call sends its own).
type Shared = (std::result::Result<Arc<[u8]>, (u16, String)>, Option<RateLimit>);
/// GETs in flight by bucket and URL; waiting copies watch the first one.
type Flying = HashMap<(u64, String), watch::Receiver<Option<Shared>>>;

type BusyFn = Arc<dyn Fn(bool) + Send + Sync>;

pub(crate) struct Limiter {
    buckets: Mutex<HashMap<u64, Bucket>>,
    flying: Mutex<Flying>,
    /// V117-18 How long a user's call may wait before it is reported.
    busy_after: Duration,
    on_busy: Mutex<Option<BusyFn>>,
    /// V117-18 User calls reported as waiting now.
    busy: Mutex<u32>,
}

impl Default for Limiter {
    fn default() -> Self {
        Self {
            buckets: Mutex::default(),
            flying: Mutex::default(),
            busy_after: BUSY_AFTER,
            on_busy: Mutex::default(),
            busy: Mutex::default(),
        }
    }
}

/// V117-18 A user's call reported as waiting; ends the report when dropped.
struct Waiting<'a>(&'a Limiter);

impl Limiter {
    fn waiting(&self) -> Waiting<'_> {
        let first = {
            let mut n = locked(&self.busy);
            *n += 1;
            *n == 1
        };
        if first {
            self.tell(true);
        }
        Waiting(self)
    }

    fn tell(&self, busy: bool) {
        let f = locked(&self.on_busy).clone();
        if let Some(f) = f {
            f(busy);
        }
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        let last = {
            let mut n = locked(&self.0.busy);
            *n = n.saturating_sub(1);
            *n == 0
        };
        if last {
            self.0.tell(false);
        }
    }
}

static LIMITER: std::sync::LazyLock<Limiter> = std::sync::LazyLock::new(Limiter::default);

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn now_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The one copy of a GET in flight: tells the waiting copies when it ends, and frees the slot
/// when dropped (a cancelled call lets them send their own).
struct Lead<'a> {
    limiter: &'a Limiter,
    slot: (u64, String),
    tx: watch::Sender<Option<Shared>>,
}

impl Lead<'_> {
    fn finish(self, out: &(Result<Vec<u8>>, Option<RateLimit>)) {
        let shared = match &out.0 {
            Ok(body) => Ok(Arc::from(body.as_slice())),
            Err(Error::Api { status, message }) => Err((*status, message.clone())),
            Err(_) => return,
        };
        let _ = self.tx.send(Some((shared, out.1)));
    }
}

impl Drop for Lead<'_> {
    fn drop(&mut self) {
        locked(&self.limiter.flying).remove(&self.slot);
    }
}

/// One admitted call's place in its bucket's `in_flight`: settled with the answer, or given
/// back when the call is dropped first (a timeout or an aborted task), so cancelled calls can't
/// fill the bucket for good.
struct Slot<'a> {
    limiter: &'a Limiter,
    key: u64,
    open: bool,
}

impl Slot<'_> {
    fn settle(mut self, out: &(Result<Vec<u8>>, Option<RateLimit>)) -> bool {
        self.open = false;
        self.limiter.settle(self.key, out)
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        if self.open
            && let Some(b) = locked(&self.limiter.buckets).get_mut(&self.key)
        {
            b.in_flight = b.in_flight.saturating_sub(1);
        }
    }
}

enum Turn<'a> {
    Lead(Lead<'a>),
    Follow(watch::Receiver<Option<Shared>>),
}

impl Limiter {
    async fn admit(&self, key: u64, user: bool) {
        let started = Instant::now();
        let mut waiting = None;
        loop {
            let at = locked(&self.buckets).entry(key).or_default().admit(Instant::now());
            match at {
                None => return,
                Some(at) => {
                    // V117-18 Waited past the limit: the user's call is reported until it goes.
                    if user && waiting.is_none() && started.elapsed() >= self.busy_after {
                        waiting = Some(self.waiting());
                    }
                    // Looks again now and then: a fresher answer may have made room.
                    let mut wake = at.min(Instant::now() + POLL * 10);
                    if user && waiting.is_none() {
                        wake = wake.min(started + self.busy_after);
                    }
                    tokio::time::sleep_until(wake.into()).await;
                }
            }
        }
    }

    fn settle(&self, key: u64, out: &(Result<Vec<u8>>, Option<RateLimit>)) -> bool {
        let status = match &out.0 {
            Ok(_) => 200,
            Err(e) => e.status().unwrap_or(0),
        };
        locked(&self.buckets).entry(key).or_default().settle(Instant::now(), now_unix(), status, out.1)
    }

    fn turn(&self, slot: (u64, String)) -> Turn<'_> {
        let mut flying = locked(&self.flying);
        if let Some(rx) = flying.get(&slot) {
            return Turn::Follow(rx.clone());
        }
        let (tx, rx) = watch::channel(None);
        flying.insert(slot.clone(), rx);
        Turn::Lead(Lead { limiter: self, slot, tx })
    }

    /// Sends `req` within the bucket, again after the reset on a 429 from an empty bucket.
    async fn run(&self, client: &reqwest::Client, req: reqwest::Request, key: u64, max: usize, user: bool) -> (Result<Vec<u8>>, Option<RateLimit>) {
        let mut tries = 0;
        loop {
            self.admit(key, user).await;
            let slot = Slot { limiter: self, key, open: true };
            let Some(copy) = (tries < RETRIES).then(|| req.try_clone()).flatten() else {
                let out = once(client, req, max).await;
                slot.settle(&out);
                return out;
            };
            let out = once(client, copy, max).await;
            if !slot.settle(&out) || tries >= RETRIES {
                return out;
            }
            tries += 1;
        }
    }

    pub(crate) async fn send(&self, client: &reqwest::Client, req: reqwest::Request, key: u64, max: usize) -> (Result<Vec<u8>>, Option<RateLimit>) {
        // V117-18 Writes are the user's actions; reads only inside `as_user`.
        let user = req.method() != reqwest::Method::GET || USER.try_with(|u| *u).unwrap_or(false);
        if req.method() != reqwest::Method::GET {
            return self.run(client, req, key, max, user).await;
        }
        let lead = match self.turn((key, req.url().to_string())) {
            Turn::Lead(lead) => lead,
            Turn::Follow(mut rx) => {
                if let Ok(seen) = rx.wait_for(Option::is_some).await
                    && let Some((body, limit)) = seen.clone()
                {
                    let body = body.map(|b| b.to_vec()).map_err(|(status, message)| Error::Api { status, message });
                    return (body, limit);
                }
                // The first copy failed on the network or was dropped: this one goes itself.
                return self.run(client, req, key, max, user).await;
            }
        };
        let out = self.run(client, req, key, max, user).await;
        lead.finish(&out);
        out
    }
}

/// The shared limiter every Helix call goes through.
pub(crate) async fn send(client: &reqwest::Client, req: reqwest::Request, key: u64, max: usize) -> (Result<Vec<u8>>, Option<RateLimit>) {
    LIMITER.send(client, req, key, max).await
}

#[cfg(test)]
#[path = "limit_tests.rs"]
mod tests;
