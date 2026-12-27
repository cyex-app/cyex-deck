//! One place for Hermes (D14): anonymous connections for channel topics, shared by chat
//! (pins, redemptions, polls, predictions, celebrations) and the miner, and one signed-in
//! connection per account for its own topics (points, bets, whispers, the bell). Topics are counted, so two
//! features can follow the same one. Events go to whoever handles their kind.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use cyex_twitch::hermes::{Event, Hermes, Kind, Topic};
use cyex_twitch::ws::Pool;
use tauri::{AppHandle, Manager};
use tokio::sync::mpsc;

pub struct Hub {
    anon: Pool<Hermes>,
    /// By account id.
    users: Mutex<HashMap<String, Pool<Hermes>>>,
    events: mpsc::UnboundedSender<Event>,
}

pub fn init(app: &AppHandle) {
    let (tx, rx) = mpsc::unbounded_channel();
    app.manage(Hub {
        anon: Pool::new(
            {
                let app = app.clone();
                move || Hermes::anonymous().on_resync(resync(&app, None))
            },
            tx.clone(),
            spawn,
        ),
        users: Mutex::default(),
        events: tx,
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move { pump(app, rx).await });
}

fn spawn(task: Pin<Box<dyn Future<Output = ()> + Send>>) {
    tauri::async_runtime::spawn(task);
}

/// Follows a channel topic.
pub fn add(app: &AppHandle, kind: Kind, channel_id: &str) {
    if let Some(hub) = app.try_state::<Hub>() {
        hub.anon.add(Topic::new(kind, channel_id));
    }
}

pub fn remove(app: &AppHandle, kind: Kind, channel_id: &str) {
    if let Some(hub) = app.try_state::<Hub>() {
        hub.anon.remove(&Topic::new(kind, channel_id));
    }
}

/// Whether anything still follows the channel topic (the topic is counted).
pub fn held(app: &AppHandle, kind: Kind, channel_id: &str) -> bool {
    app.try_state::<Hub>().is_some_and(|hub| hub.anon.has(&Topic::new(kind, channel_id)))
}

/// Follows one of an account's own topics, signed in with its GQL token.
pub fn add_user(app: &AppHandle, account: &str, kind: Kind) {
    add_user_topic(app, account, kind, account);
}

/// Like `add_user`, for a topic with its own id, e.g. V103-15's `<user>.<channel>`.
pub fn add_user_topic(app: &AppHandle, account: &str, kind: Kind, id: &str) {
    let Some(hub) = app.try_state::<Hub>() else { return };
    let mut users = hub.users.lock().unwrap_or_else(|p| p.into_inner());
    let pool = users.entry(account.to_owned()).or_insert_with(|| {
        let (app, id) = (app.clone(), account.to_owned());
        let make = move || {
            let (app, id) = (app.clone(), id.clone());
            let on_resync = resync(&app, Some(id.clone()));
            Hermes::signed_in(Box::new(move || {
                crate::auth::gql_token(&app, &id).map(|(token, _)| token)
            }))
            .on_resync(on_resync)
        };
        Pool::new(make, hub.events.clone(), spawn)
    });
    pool.add(Topic::new(kind, id));
}

pub fn remove_user(app: &AppHandle, account: &str, kind: Kind) {
    remove_user_topic(app, account, kind, account);
}

pub fn remove_user_topic(app: &AppHandle, account: &str, kind: Kind, id: &str) {
    let Some(hub) = app.try_state::<Hub>() else { return };
    let mut users = hub.users.lock().unwrap_or_else(|p| p.into_inner());
    let Some(pool) = users.get(account) else { return };
    pool.remove(&Topic::new(kind, id));
    // V108-F56e An account with no topics left lets its connection go (the pool's handles
    // close their tasks); the next `add_user` opens a fresh one.
    if pool.is_empty() {
        users.remove(account);
    }
}

/// Least time between two reads after reconnects for one connection owner.
pub(crate) const RESYNC_GAP: Duration = Duration::from_secs(30);

/// When each owner last read after a reconnect; a socket that flaps doesn't hammer the APIs.
static RESYNCED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);

/// Whether `key` may read again now (and notes that it did).
fn due(last: &mut HashMap<String, Instant>, key: &str, gap: Duration, now: Instant) -> bool {
    if wait(last, key, gap, now).is_some() {
        return false;
    }
    last.insert(key.to_owned(), now);
    true
}

/// V110-F57 How long until `key` may read again, `None` when it may now.
fn wait(last: &HashMap<String, Instant>, key: &str, gap: Duration, now: Instant) -> Option<Duration> {
    let since = now.saturating_duration_since(*last.get(key)?);
    gap.checked_sub(since).filter(|d| !d.is_zero())
}

/// V110-F57 Keys with a trailing resync waiting for its gap to pass.
static TRAILING: LazyLock<Mutex<std::collections::HashSet<String>>> = LazyLock::new(Mutex::default);

/// Called when a connection is back after a drop: what happened meanwhile is read again.
/// Anonymous (`None`): polls and predictions of the open chats. An account: its whispers,
/// bell count and the miner's channels.
fn resync(app: &AppHandle, account: Option<String>) -> cyex_twitch::hermes::Resync {
    let app = app.clone();
    Arc::new(move || {
        let key = format!("hermes:{}", account.as_deref().unwrap_or(""));
        let (app, account) = (app.clone(), account.clone());
        resync_now_or_later(key, RESYNC_GAP, move || read_again(&app, account.as_deref()));
    })
}

/// Runs `read` now, or once `key`'s gap is over. V110-F57 A drop inside the gap still gets its read:
/// what came meanwhile was missed by the earlier one. However many drops, one read waits.
pub(crate) fn resync_now_or_later(key: String, gap: Duration, read: impl FnOnce() + Send + 'static) {
    let left = {
        let mut last = RESYNCED.lock().unwrap_or_else(|p| p.into_inner());
        if due(&mut last, &key, gap, Instant::now()) { None } else { wait(&last, &key, gap, Instant::now()) }
    };
    let Some(left) = left else { return read() };
    if TRAILING.lock().unwrap_or_else(|p| p.into_inner()).insert(key.clone()) {
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(left).await;
            TRAILING.lock().unwrap_or_else(|p| p.into_inner()).remove(&key);
            if due(&mut RESYNCED.lock().unwrap_or_else(|p| p.into_inner()), &key, gap, Instant::now()) {
                read();
            }
        });
    }
}

fn read_again(app: &AppHandle, account: Option<&str>) {
    match account {
        None => crate::chat::votes::resync(app),
        Some(id) => {
            crate::whispers::resync(app, id);
            crate::bell::resync(app, id);
            crate::miner::resync(app, id);
        }
    }
}

async fn pump(app: AppHandle, mut rx: mpsc::UnboundedReceiver<Event>) {
    while let Some(e) = rx.recv().await {
        // V111-17 A refused subscription has no payload: only the mod feed acts on it (it logged).
        if e.refusal.is_some() && !matches!(e.topic.kind, Kind::ModActions | Kind::AutomodQueue) {
            continue;
        }
        match e.topic.kind {
            Kind::Polls | Kind::Celebrations => crate::chat::votes::on_event(&app, &e),
            Kind::Predictions => {
                crate::chat::votes::on_event(&app, &e);
                crate::miner::on_channel_event(&app, &e);
            }
            Kind::Pins => crate::chat::live::on_event(&app, &e),
            Kind::Points => {
                crate::chat::live::on_event(&app, &e);
                crate::miner::on_channel_event(&app, &e);
            }
            Kind::Playback => {
                crate::miner::on_channel_event(&app, &e);
                crate::streammanager::on_hermes(&app, &e);
            }
            Kind::Raid => {
                crate::miner::on_channel_event(&app, &e);
                crate::streammanager::on_hermes(&app, &e);
                // V110-U43 The raid banner over the channel's chats.
                crate::chat::raid::on_event(&app, &e);
            }
            Kind::Moments => crate::miner::on_channel_event(&app, &e),
            Kind::UserPoints => {
                crate::miner::on_user_event(&app, &e);
                // V108-N23 A WATCH_STREAK gain: the streak prompt reads again.
                crate::subs::on_points(&app, &e);
            }
            Kind::UserPredictions => crate::miner::on_user_event(&app, &e),
            Kind::Whispers => crate::whispers::on_hermes(&app, &e),
            Kind::Onsite => crate::bell::on_event(&app, &e),
            Kind::ActivityAlerts
            | Kind::ActivityFeed
            | Kind::BroadcastSettings
            | Kind::AdsManager
            | Kind::GuestStarUser => crate::streammanager::on_hermes(&app, &e),
            Kind::ModActions | Kind::AutomodQueue => crate::moderation::feeds::on_hermes(&app, &e),
            // V108-N23 The streak prompt reads again.
            Kind::ViewerMilestones => crate::subs::on_milestones(&app, &e),
            // V108-N04 The hype train bar reads and merges it.
            Kind::HypeTrain => crate::chat::hypetrain::on_event(&app, &e),
            // V108-C35 The unlock card and a fresh emote list.
            Kind::HypeRewards => crate::chat::hype_unlock::on_user_event(&app, &e),
            // V108-C40 The locked chat box reads again, or shows the warning.
            Kind::ChatroomsUser => crate::chat::standing::on_event(&app, &e),
        }
    }
}

/// V108-N04/N23 A topic a window's page follows, so it's let go when the page goes away
/// without its own cleanup (a popout closed, a reload).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Held {
    Channel(Kind, String),
    User(String, Kind),
}

/// What each window's page follows, by window label; one entry per `on`.
static BY_WINDOW: LazyLock<Mutex<HashMap<String, Vec<Held>>>> = LazyLock::new(Mutex::default);

/// Notes one `on` or `off` of `label`. False for an `off` the window never asked for (it was
/// released already), which then must not let go of anyone else's count.
fn note(by: &mut HashMap<String, Vec<Held>>, label: &str, held: Held, on: bool) -> bool {
    if on {
        by.entry(label.to_owned()).or_default().push(held);
        return true;
    }
    let Some(list) = by.get_mut(label) else { return false };
    let Some(i) = list.iter().position(|h| *h == held) else { return false };
    list.swap_remove(i);
    if list.is_empty() {
        by.remove(label);
    }
    true
}

/// Follows (or stops following) a topic for a window's page. False when nothing changed.
pub fn hold(app: &AppHandle, label: &str, held: Held, on: bool) -> bool {
    if !note(&mut BY_WINDOW.lock().unwrap_or_else(|p| p.into_inner()), label, held.clone(), on) {
        return false;
    }
    match (held, on) {
        (Held::Channel(kind, id), true) => add(app, kind, &id),
        (Held::Channel(kind, id), false) => remove(app, kind, &id),
        (Held::User(account, kind), true) => add_user(app, &account, kind),
        (Held::User(account, kind), false) => remove_user(app, &account, kind),
    }
    true
}

/// Drops one of the window's notes without letting go of the topic, for a caller that does
/// more than `remove` (the hype train's level). False when the window didn't hold it.
pub fn forget(label: &str, held: &Held) -> bool {
    note(&mut BY_WINDOW.lock().unwrap_or_else(|p| p.into_inner()), label, held.clone(), false)
}

/// Lets go of everything a window's page followed: it closed or loads again.
pub fn release(app: &AppHandle, label: &str) {
    let gone = BY_WINDOW.lock().unwrap_or_else(|p| p.into_inner()).remove(label).unwrap_or_default();
    for held in gone {
        match held {
            Held::Channel(Kind::HypeTrain, id) => crate::chat::hypetrain::unwatched(app, &id),
            Held::Channel(kind, id) => remove(app, kind, &id),
            Held::User(account, kind) => remove_user(app, &account, kind),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resyncs_wait_out_the_gap() {
        let mut last = HashMap::new();
        let t = Instant::now();
        assert!(due(&mut last, "a", RESYNC_GAP, t));
        assert!(!due(&mut last, "a", RESYNC_GAP, t + Duration::from_secs(5)));
        assert!(due(&mut last, "b", RESYNC_GAP, t + Duration::from_secs(5)));
        assert!(due(&mut last, "a", RESYNC_GAP, t + RESYNC_GAP));
    }

    #[test]
    fn v110_f57_a_blocked_resync_knows_how_long_to_wait() {
        let mut last = HashMap::new();
        let t = Instant::now();
        assert_eq!(wait(&last, "a", RESYNC_GAP, t), None);
        due(&mut last, "a", RESYNC_GAP, t);
        assert_eq!(wait(&last, "a", RESYNC_GAP, t + Duration::from_secs(5)), Some(Duration::from_secs(25)));
        assert_eq!(wait(&last, "a", RESYNC_GAP, t + RESYNC_GAP), None);
    }

    /// V119-16 Two drops inside the gap: one read now, one after the gap, not a third.
    #[test]
    fn v119_16_a_drop_inside_the_gap_is_read_after_it() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let reads = Arc::new(AtomicUsize::new(0));
        let gap = Duration::from_millis(400);
        for _ in 0..3 {
            let reads = reads.clone();
            resync_now_or_later("v119-16".into(), gap, move || {
                reads.fetch_add(1, Ordering::SeqCst);
            });
        }
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        let until = Instant::now() + Duration::from_secs(10);
        while reads.load(Ordering::SeqCst) < 2 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(reads.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn released_windows_dont_let_go_twice() {
        let mut by = HashMap::new();
        let h = || Held::Channel(Kind::HypeTrain, "1".to_owned());
        assert!(note(&mut by, "a", h(), true));
        assert!(note(&mut by, "a", h(), true));
        assert!(note(&mut by, "a", h(), false));
        assert_eq!(by["a"].len(), 1);
        // Another window's off never takes this one's count.
        assert!(!note(&mut by, "b", h(), false));
        by.remove("a");
        assert!(!note(&mut by, "a", h(), false));
        assert!(by.is_empty());
    }
}
