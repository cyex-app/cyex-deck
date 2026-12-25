//! V118-93 Gives a global mention's line the looks of its chat. The line goes out first, as it came;
//! then its channel is read when no chat has it: the emotes of 7TV, BTTV, FFZ and cyex.tv
//! (`emotes::guest`) and, for a line with sub or Bits badges or cheers, Twitch's pictures of them. The
//! feeds' lines are updated in place as answers come. What the sender wears is `emotes::worn`'s.
//! One channel at a time, [`BURST`] in a row and then one per [`REFILL`]; past [`QUEUE`] waiting the
//! oldest are dropped and those lines stay plain, so a storm of matches is no storm of requests.
//! Only channels with a match: no joins, and nothing for channels the miner sits in.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cyex_chat::model::{ChatMessage, Fragment};
use cyex_twitch::gql::ChannelChat;
use tauri::{AppHandle, Manager};
use tokio::sync::Notify;

use super::catalog::{self, ChannelCatalog};
use super::feeds::{self, Reread};
use super::global::Global;

/// Channels waiting at most.
const QUEUE: usize = 8;
/// Channels read without a pause between them but [`GAP`]; then one per [`REFILL`] (360 an hour).
const BURST: u32 = 10;
const REFILL: Duration = Duration::from_secs(10);
const GAP: Duration = Duration::from_secs(1);
/// Twitch badge catalogs kept, the oldest read out first.
const KEEP: usize = 100;
/// A catalog is read again after this, a failed one sooner.
const FRESH: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Visit {
    id: String,
    login: String,
    /// Twitch's badges and cheers too.
    catalog: bool,
}

/// Reads that may start now, refilled over time.
struct Bucket {
    left: u32,
    since: Instant,
}

impl Bucket {
    fn new(now: Instant) -> Self {
        Self { left: BURST, since: now }
    }

    /// Takes one, or says how long until there is one.
    fn take(&mut self, now: Instant) -> Result<(), Duration> {
        while self.left < BURST && now.saturating_duration_since(self.since) >= REFILL {
            self.left += 1;
            self.since += REFILL;
        }
        if self.left == 0 {
            return Err(REFILL.saturating_sub(now.saturating_duration_since(self.since)));
        }
        if self.left == BURST {
            self.since = now;
        }
        self.left -= 1;
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Next {
    Go(Visit),
    Wait(Duration),
    Idle,
}

struct State {
    waiting: VecDeque<Visit>,
    busy: Option<Visit>,
    bucket: Bucket,
    /// By login: when it was read, and the answer (`None`: failed, or no such channel).
    catalogs: HashMap<String, (Instant, Option<Arc<ChannelChat>>)>,
}

impl State {
    fn new(now: Instant) -> Self {
        Self { waiting: VecDeque::new(), busy: None, bucket: Bucket::new(now), catalogs: HashMap::new() }
    }

    fn catalog_due(&self, login: &str, now: Instant) -> bool {
        self.catalogs.get(login).is_none_or(|(at, c)| {
            now.saturating_duration_since(*at) >= if c.is_some() { FRESH } else { RETRY }
        })
    }

    /// Queues a channel once, however many of its lines come. True when it now waits.
    fn ask(&mut self, v: Visit) -> bool {
        // The one being read brings its emotes to this line as well.
        if self.busy.as_ref().is_some_and(|b| b.id == v.id && (b.catalog || !v.catalog)) {
            return false;
        }
        if let Some(w) = self.waiting.iter_mut().find(|w| w.id == v.id) {
            w.catalog |= v.catalog;
            return false;
        }
        if self.waiting.len() >= QUEUE {
            self.waiting.pop_front();
        }
        self.waiting.push_back(v);
        true
    }

    fn next(&mut self, now: Instant) -> Next {
        if self.waiting.is_empty() {
            return Next::Idle;
        }
        if let Err(wait) = self.bucket.take(now) {
            return Next::Wait(wait);
        }
        self.busy = self.waiting.pop_front();
        self.busy.clone().map_or(Next::Idle, Next::Go)
    }

    fn keep(&mut self, login: String, c: Option<Arc<ChannelChat>>, now: Instant) {
        // A failed read again keeps the pictures there were.
        let c = c.or_else(|| self.catalogs.remove(&login).and_then(|(_, old)| old));
        if self.catalogs.len() >= KEEP
            && !self.catalogs.contains_key(&login)
            && let Some(old) = self.catalogs.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone())
        {
            self.catalogs.remove(&old);
        }
        self.catalogs.insert(login, (now, c));
    }
}

struct Desk {
    state: Mutex<State>,
    wake: Notify,
}

impl Desk {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }
}

pub fn init(app: &AppHandle) {
    app.manage(Desk { state: Mutex::new(State::new(Instant::now())), wake: Notify::new() });
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let desk = app.state::<Desk>();
        loop {
            desk.wake.notified().await;
            loop {
                let next = desk.lock().next(Instant::now());
                match next {
                    Next::Go(v) => {
                        visit(&app, &desk, &v).await;
                        desk.lock().busy = None;
                        tokio::time::sleep(GAP).await;
                    }
                    Next::Wait(d) => tokio::time::sleep(d).await,
                    Next::Idle => break,
                }
            }
        }
    });
}

/// Sub and Bits badges are the channel's own pictures, and cheers can be; all else is Twitch's.
fn wants_catalog(m: &ChatMessage) -> bool {
    m.sender.as_ref().is_some_and(|s| s.badges.iter().any(|b| matches!(&*b.set, "subscriber" | "bits")))
        || m.body.iter().any(|f| matches!(f, Fragment::Cheer { .. }))
}

/// A global mention went to its feeds (`room`: its channel's id). `drawn`: the channel's emotes
/// were known when the line was made.
pub fn want(app: &AppHandle, login: &str, room: Option<&str>, m: &ChatMessage, drawn: bool) {
    // An open chat brings all of it, by socket and history; its feeds' lines follow (`retokenize_channel`).
    if crate::emotes::is_joined(app, login) {
        return;
    }
    if let Some(user) = m.sender_id() {
        crate::emotes::worn::want(app, user);
    }
    let (Some(desk), Some(id)) = (app.try_state::<Desk>(), room.filter(|r| r.bytes().all(|b| b.is_ascii_digit()))) else {
        return;
    };
    if !drawn && crate::emotes::guest::known(app, login) {
        // Its emotes came between making the line and putting it in.
        feeds::retokenize(app, Reread::Channel(login));
    }
    let emotes = crate::emotes::guest::due(app, id);
    let mut s = desk.lock();
    let catalog = wants_catalog(m) && s.catalog_due(login, Instant::now());
    if (emotes || catalog) && s.ask(Visit { id: id.to_owned(), login: login.to_owned(), catalog }) {
        drop(s);
        desk.wake.notify_one();
    }
}

async fn visit(app: &AppHandle, desk: &Desk, v: &Visit) {
    // Turned off, or its chat opened, while it waited.
    if !app.try_state::<Global>().is_some_and(|g| g.is_active()) || crate::emotes::is_joined(app, &v.login) {
        return;
    }
    let pictures = async {
        if !v.catalog {
            return;
        }
        let c = catalog::channel(app, &v.login, false).await.unwrap_or_else(|e| {
            eprintln!("chat: no badges of {} for global mentions: {e}", v.login);
            None
        });
        desk.lock().keep(v.login.clone(), c.clone(), Instant::now());
        if let Some(c) = c {
            super::badge_refresh::push(app, &v.login, &c);
        }
    };
    tokio::join!(crate::emotes::guest::fetch(app, &v.id, &v.login), pictures);
}

/// Badge and cheer pictures of the channels a feed draws, as far as they are here (an open chat's or
/// a global mention's). Never asks Twitch: a feed can have lines of hundreds of channels.
pub fn catalogs(app: &AppHandle, logins: &[String]) -> Vec<(String, ChannelCatalog)> {
    let kept = |login: &str| {
        app.try_state::<Desk>().and_then(|d| d.lock().catalogs.get(login).and_then(|(_, c)| c.clone()))
    };
    logins
        .iter()
        .take(feeds::LINES)
        .filter_map(|l| Some((l.clone(), catalog::channel_view(&*catalog::cached(app, l).or_else(|| kept(l))?))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visit(n: usize, catalog: bool) -> Visit {
        Visit { id: n.to_string(), login: format!("c{n}"), catalog }
    }

    /// The storm: 20 matches a second for a minute, each in another channel.
    #[test]
    fn v118_93_a_storm_of_channels_is_dropped_not_queued() {
        let t = Instant::now();
        let mut s = State::new(t);
        let mut read = 0;
        for i in 0..1_200usize {
            let now = t + Duration::from_millis(50 * i as u64);
            s.ask(visit(i, true));
            assert!(s.waiting.len() <= QUEUE);
            // The worker looks in once a second (GAP).
            if i % 20 == 19 {
                read += usize::from(matches!(s.next(now), Next::Go(_)));
                s.busy = None;
            }
        }
        assert!(read <= BURST as usize + 6, "{read} channels in a minute");
        assert!(read >= BURST as usize);
        assert_eq!(s.waiting.back().unwrap().login, "c1199", "the newest is still wanted");
    }

    #[test]
    fn v118_93_lines_of_one_channel_share_one_read() {
        let t = Instant::now();
        let mut s = State::new(t);
        assert!(s.ask(visit(1, false)));
        assert!(!s.ask(visit(1, true)));
        assert_eq!(s.waiting.len(), 1);
        assert_eq!(s.next(t), Next::Go(visit(1, true)), "with the badges one of them needs");
        assert!(!s.ask(visit(1, true)), "being read");
        assert!(s.waiting.is_empty());
        // Being read without the badges this line needs: another turn.
        s.busy = Some(visit(1, false));
        assert!(s.ask(visit(1, true)));
    }

    #[test]
    fn v118_93_reads_go_in_a_burst_and_then_slowly() {
        let t = Instant::now();
        let mut b = Bucket::new(t);
        for _ in 0..BURST {
            assert_eq!(b.take(t), Ok(()));
        }
        assert_eq!(b.take(t + Duration::from_secs(4)), Err(Duration::from_secs(6)));
        assert_eq!(b.take(t + REFILL), Ok(()));
        assert!(b.take(t + REFILL).is_err());
        // An hour later the burst is back, and no more than that.
        let later = t + Duration::from_secs(3_600);
        assert_eq!((0..BURST * 2).filter(|_| b.take(later).is_ok()).count(), BURST as usize);
    }

    #[test]
    fn v118_93_badge_catalogs_are_kept_capped_and_read_again_later() {
        let t = Instant::now();
        let mut s = State::new(t);
        let chat = || {
            Some(Arc::new(ChannelChat { channel_id: "1".into(), badges: vec![], cheermotes: vec![], points: None }))
        };
        assert!(s.catalog_due("a", t));
        s.keep("a".into(), None, t);
        assert!(!s.catalog_due("a", t + Duration::from_secs(60)), "failed: not at once again");
        assert!(s.catalog_due("a", t + RETRY));
        s.keep("a".into(), chat(), t + RETRY);
        assert!(!s.catalog_due("a", t + RETRY * 2));
        assert!(s.catalog_due("a", t + RETRY + FRESH));
        s.keep("a".into(), None, t + RETRY + FRESH);
        assert!(s.catalogs["a"].1.is_some(), "a failed re-read keeps what there was");
        for i in 0..KEEP * 2 {
            s.keep(format!("c{i}"), chat(), t + FRESH * 2 + Duration::from_secs(i as u64));
        }
        assert_eq!(s.catalogs.len(), KEEP);
        assert!(!s.catalogs.contains_key("a") && !s.catalogs.contains_key("c0"));
    }
}
