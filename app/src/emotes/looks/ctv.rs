//! V112-10..11 cyex.tv cosmetics of the people a window draws: the catalog of paints and badges
//! (read when first needed, then every 5 minutes) and, in batches of at most 100, what each
//! chatter wears. Someone missing from an answer wears nothing. The live socket
//! (`apply_user_cosmetics`) keeps people current after that: it follows `cosmetics` and the
//! `user:twitch:<id>` of the last `MAX_FOLLOWED` people drawn or heard (the one quiet the longest
//! goes when another comes, so the count stays bounded), and none while the setting is off.
//! V119-16 Windows ask about a person once, so whoever isn't followed any more is looked up again
//! when they write (`spoke`), at most every `STALE`.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use cyex_emotes::cyextv::api::MAX_LOOKUP;
use cyex_emotes::cyextv::cosmetics::{self as api, Wear};
use cyex_settings::Partition;
use cyex_settings::schema::Chat as ChatSettings;
use cyex_twitch::pace::Lane;
use tauri::{AppHandle, Manager};
use tokio::sync::Notify;

use super::super::Emotes;
use crate::auth::Auth;
use crate::settings::Settings;

/// Wait for more people to gather before one lookup.
const GATHER: Duration = Duration::from_millis(400);
/// After a failed read nothing is asked for this long.
const COOL_OFF: Duration = Duration::from_secs(30);
/// V119-16 What someone unfollowed wore is good for this long.
const STALE: Duration = Duration::from_secs(120);
/// People remembered as asked; past this only the followed stay.
const MAX_ASKED: usize = 20_000;
/// People waiting for a lookup at most (the rest are asked when drawn again).
const MAX_QUEUE: usize = 2_000;
/// People whose live topic is held (the 500 a socket takes also hold channels and sets; more
/// sockets open past that, but this keeps the count small).
const MAX_FOLLOWED: usize = 300;

#[derive(Default)]
struct Queue {
    state: Mutex<State>,
    wake: Notify,
    /// The catalog should be read now (first need, or a person wears something it lacks).
    catalog: Notify,
}

#[derive(Default)]
struct State {
    /// Everyone windows asked about, and since when what we know may be old: `None` it is (never
    /// read, a failed read, a resync), else the last lookup or the moment their topic went.
    asked: HashMap<String, Option<Instant>>,
    /// V119-16 A lookup is out; who got a live change since: its answer is older for them.
    looking: bool,
    newer: HashSet<String>,
    waiting: Vec<String>,
    cool_until: Option<Instant>,
    /// The catalog was read at least once.
    have_catalog: bool,
    /// V112-13 Whose `user:` topic is held, with when they were last drawn (a counter).
    following: HashMap<String, u64>,
    seq: u64,
    /// V112-13 The `cosmetics` topic is held.
    catalog_topic: bool,
}

/// Topics to take and to let go.
#[derive(Default, Debug, PartialEq, Eq)]
struct Topics {
    add: Vec<String>,
    drop: Vec<String>,
}

impl State {
    /// Holds the topic of `user`, drawn or heard just now.
    fn follow(&mut self, user: &str, now: Instant, topics: &mut Topics) {
        self.seq += 1;
        let seq = self.seq;
        if let Some(at) = self.following.get_mut(user) {
            *at = seq;
            return;
        }
        self.following.insert(user.to_owned(), seq);
        topics.add.push(user.to_owned());
        while self.following.len() > MAX_FOLLOWED {
            let Some(old) = self.following.iter().min_by_key(|(_, seq)| **seq).map(|(u, _)| u.clone()) else { break };
            self.following.remove(&old);
            // Known up to now, unless a read is still owed.
            if let Some(at) = self.asked.get_mut(&old).filter(|at| at.is_some()) {
                *at = Some(now);
            }
            topics.drop.push(old);
        }
    }

    /// In line for the next lookup; whether there was room.
    fn queue(&mut self, user: &str, now: Instant) -> bool {
        if self.waiting.len() >= MAX_QUEUE {
            return false;
        }
        if self.asked.len() >= MAX_ASKED && !self.asked.contains_key(user) {
            let following = &self.following;
            self.asked.retain(|u, _| following.contains_key(u));
        }
        self.asked.insert(user.to_owned(), Some(now));
        if !self.waiting.iter().any(|w| w == user) {
            self.waiting.push(user.to_owned());
        }
        true
    }

    /// A window draws these people: for its first time, or it asks for all of them again.
    fn drawn(&mut self, users: &[String], now: Instant) -> Topics {
        let mut topics = Topics::default();
        for u in users.iter().take(500).filter(|u| numeric(u)) {
            // Another window, or all of them again: who isn't followed any more may be old here.
            let known = self.asked.get(u).copied().flatten();
            let old = |t| !self.following.contains_key(u) && now.saturating_duration_since(t) >= STALE;
            if known.is_none_or(old) {
                self.queue(u, now);
            }
        }
        for u in users.iter().take(MAX_FOLLOWED).filter(|u| numeric(u)) {
            // V119-22 Let go of a moment ago and back already: a change in between was missed, and
            // from now on they count as followed. The read is owed and done when they write.
            if !self.following.contains_key(u)
                && !self.waiting.contains(u)
                && let Some(at) = self.asked.get_mut(u)
            {
                *at = None;
            }
            self.follow(u, now, &mut topics);
        }
        topics
    }

    /// V119-16 Someone wrote. A person some window has drawn is followed again, and looked up when
    /// what we know may be old. `None`: nothing to do, as for almost every message.
    fn spoke(&mut self, user: &str, now: Instant) -> Option<Topics> {
        let since = *self.asked.get(user)?;
        if let Some(at) = self.following.get_mut(user) {
            self.seq += 1;
            *at = self.seq;
            if since.is_some() {
                return None;
            }
        } else if since.is_some_and(|t| now.saturating_duration_since(t) < STALE) {
            return None;
        }
        let mut topics = Topics::default();
        self.queue(user, now).then(|| self.follow(user, now, &mut topics))?;
        Some(topics)
    }

    /// Anything may have changed: the followed are read now, the others when they write next.
    fn doubt(&mut self, now: Instant) {
        for at in self.asked.values_mut() {
            *at = None;
        }
        let users: Vec<String> = self.following.keys().cloned().collect();
        for u in users {
            self.queue(&u, now);
        }
    }

    /// The lookup's answer is in or it failed; who it may still speak for.
    fn answered(&mut self, batch: &[String], failed: bool, now: Instant) -> Vec<String> {
        self.looking = false;
        let newer = std::mem::take(&mut self.newer);
        if failed {
            for u in batch.iter().filter(|u| !newer.contains(*u)) {
                self.asked.insert(u.clone(), None);
            }
            self.cool_until = Some(now + COOL_OFF);
            return Vec::new();
        }
        batch.iter().filter(|u| !newer.contains(*u)).cloned().collect()
    }
}

pub fn spawn(app: AppHandle) {
    app.manage(Queue::default());
    let catalog_app = app.clone();
    tauri::async_runtime::spawn(async move {
        let queue = catalog_app.state::<Queue>();
        loop {
            queue.catalog.notified().await;
            if !on(&catalog_app) {
                continue;
            }
            loop {
                read_catalog(&catalog_app, &queue).await;
                // Asked for again right away: not more often than this.
                tokio::time::sleep(Duration::from_secs(15)).await;
                // Again in 5 minutes, or sooner when asked to; switched off, back to waiting.
                tokio::select! {
                    () = tokio::time::sleep(Duration::from_secs(api::REFRESH_SECS)) => {}
                    () = queue.catalog.notified() => {}
                }
                if !on(&catalog_app) {
                    break;
                }
            }
        }
    });
    tauri::async_runtime::spawn(async move {
        loop {
            let queue = app.state::<Queue>();
            queue.wake.notified().await;
            tokio::time::sleep(GATHER).await;
            loop {
                let (batch, wait) = take(&queue);
                if let Some(wait) = wait {
                    tokio::time::sleep(wait).await;
                    continue;
                }
                if batch.is_empty() {
                    break;
                }
                look_up(&app, &queue, batch).await;
            }
        }
    });
}

fn on(app: &AppHandle) -> bool {
    // V115-P4 The settings are read only while cyex.tv is ready.
    cyex_core::CYEXTV_READY
        && wanted(&app.state::<Settings>().read::<ChatSettings>(Partition::Chat), cyex_core::CYEXTV_READY)
}

/// V112-23 The settings (V118-97, V118-98: paints, badges, name fonts) count only while cyex.tv is ready: all off, nothing is looked up or followed.
fn wanted(c: &ChatSettings, cyextv_ready: bool) -> bool {
    cyextv_ready && (c.cyextv_cosmetics || c.cyextv_badges || c.cyextv_fonts)
}

fn take(queue: &Queue) -> (Vec<String>, Option<Duration>) {
    let mut s = queue.state.lock().unwrap_or_else(|p| p.into_inner());
    if s.waiting.is_empty() {
        return (Vec::new(), None);
    }
    if let Some(wait) = s.cool_until.and_then(|t| t.checked_duration_since(Instant::now())) {
        return (Vec::new(), Some(wait));
    }
    let n = s.waiting.len().min(MAX_LOOKUP);
    s.looking = true;
    s.newer.clear();
    (s.waiting.drain(..n).collect(), None)
}

/// These people were drawn: those not asked about yet are looked up soon.
pub fn want(app: &AppHandle, users: &[String]) {
    let Some(queue) = app.try_state::<Queue>() else {
        return;
    };
    if !on(app) {
        return;
    }
    let (topics, waiting, no_catalog, no_topic) = {
        let mut s = queue.state.lock().unwrap_or_else(|p| p.into_inner());
        let topics = s.drawn(users, Instant::now());
        (topics, !s.waiting.is_empty(), !s.have_catalog, !std::mem::replace(&mut s.catalog_topic, true))
    };
    if no_topic {
        app.state::<Emotes>().cyextv_live.follow_catalog(true);
    }
    hold(app, &topics);
    if waiting {
        queue.wake.notify_one();
    }
    if no_catalog {
        queue.catalog.notify_one();
    }
}

/// V119-16 These people wrote in an open chat.
pub fn spoke<'a>(app: &AppHandle, users: impl Iterator<Item = &'a str>) {
    let Some(queue) = app.try_state::<Queue>() else {
        return;
    };
    let mut all = Vec::new();
    {
        let mut s = queue.state.lock().unwrap_or_else(|p| p.into_inner());
        // Switched off, nobody is followed: `sync` let them go.
        if !s.catalog_topic {
            return;
        }
        for u in users {
            all.extend(s.spoke(u, Instant::now()));
        }
    }
    if all.is_empty() {
        return;
    }
    for topics in &all {
        hold(app, topics);
    }
    queue.wake.notify_one();
}

fn hold(app: &AppHandle, topics: &Topics) {
    let live = &app.state::<Emotes>().cyextv_live;
    for u in &topics.add {
        live.follow_user(u, true);
    }
    for u in &topics.drop {
        live.follow_user(u, false);
    }
}

fn numeric(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}

/// V112-13 The setting changed: switched off, every live topic of ours goes. (Switched on, they
/// come back with the next people drawn.)
pub fn sync(app: &AppHandle) {
    if on(app) {
        return;
    }
    let Some(queue) = app.try_state::<Queue>() else {
        return;
    };
    let (users, catalog) = {
        let mut s = queue.state.lock().unwrap_or_else(|p| p.into_inner());
        let users: Vec<String> = s.following.drain().map(|(u, _)| u).collect();
        // V119-16 Switched on again, what they wear is read again.
        s.doubt(Instant::now());
        (users, std::mem::take(&mut s.catalog_topic))
    };
    let live = &app.state::<Emotes>().cyextv_live;
    if catalog {
        live.follow_catalog(false);
    }
    for u in &users {
        live.follow_user(u, false);
    }
}

/// V112-13 The server says anything may have changed: the catalog and everyone followed are read
/// again, V119-16 and the others drawn once they write.
pub fn resync(app: &AppHandle) {
    if !on(app) {
        return;
    }
    let Some(queue) = app.try_state::<Queue>() else {
        return;
    };
    queue.state.lock().unwrap_or_else(|p| p.into_inner()).doubt(Instant::now());
    queue.wake.notify_one();
    refresh_catalog(app);
}

/// V112-11 Read the catalog now (a socket event named a paint or badge it doesn't have, or the
/// socket was down); it is read again every 5 minutes after that.
pub fn refresh_catalog(app: &AppHandle) {
    if !on(app) {
        return;
    }
    if let Some(queue) = app.try_state::<Queue>() {
        queue.catalog.notify_one();
    }
}

async fn read_catalog(app: &AppHandle, queue: &Queue) {
    let http = app.state::<Auth>().http.clone();
    let got = api::catalog_raw(&http, Lane::Back)
        .await
        .map_err(|e| e.describe("cyex.tv"))
        .and_then(|v| api::parse_catalog(&v).map_err(|e| format!("unexpected answer ({e})")));
    match got {
        Ok(c) => {
            let (users, unknown) = {
                let state = app.state::<Emotes>();
                let mut inner = state.lock();
                let users = inner.cosmetics.replace_cyextv_catalog(c.paints, c.badges, c.fonts);
                (users, inner.cosmetics.take_cyextv_unknown())
            };
            // V114-01 Worn but not in the catalog: cyex.tv sent an id it doesn't list.
            if !unknown.is_empty() {
                eprintln!("emotes: cyex.tv catalog lacks worn {}", unknown.join(", "));
            }
            queue.state.lock().unwrap_or_else(|p| p.into_inner()).have_catalog = true;
            if !users.is_empty() {
                super::changed(app, users);
            }
        }
        Err(e) => eprintln!("emotes: no cyex.tv cosmetics: {e}"),
    }
}

async fn look_up(app: &AppHandle, queue: &Queue, batch: Vec<String>) {
    let http = app.state::<Auth>().http.clone();
    let got = api::users_raw(&http, &batch, Lane::Back)
        .await
        .map_err(|e| e.describe("cyex.tv"))
        .and_then(|v| api::parse_users(&v).map_err(|e| format!("unexpected answer ({e})")));
    // Held until the answer is written: a live change comes before it and is seen here, or after it.
    let mut s = queue.state.lock().unwrap_or_else(|p| p.into_inner());
    let still = s.answered(&batch, got.is_err(), Instant::now());
    match got {
        Ok(wears) => {
            let (changed, missing) = put(app, &still, wears.into_iter().filter(|w| still.contains(&w.user)).collect());
            drop(s);
            if !changed.is_empty() {
                super::changed(app, changed);
            }
            // Someone wears what the catalog lacks: it is read again (the new definitions redraw them).
            if missing {
                refresh_catalog(app);
            }
        }
        Err(e) => eprintln!("emotes: no cyex.tv cosmetics for chatters: {e}"),
    }
}

/// The answer in: everyone asked about is set, those not listed to nothing. Whose look changed, and
/// whether the catalog lacks something they wear.
fn put(app: &AppHandle, asked: &[String], wears: Vec<Wear>) -> (Vec<String>, bool) {
    let mut changed = Vec::new();
    let mut missing_catalog = false;
    {
        let state = app.state::<Emotes>();
        let mut inner = state.lock();
        let listed: HashSet<&str> = wears.iter().map(|w| w.user.as_str()).collect();
        for u in asked.iter().filter(|u| !listed.contains(u.as_str())) {
            if inner.cosmetics.set_cyextv_user(u, None, None, None) {
                changed.push(u.clone());
            }
        }
        for w in &wears {
            if inner.cosmetics.set_cyextv_user(&w.user, w.badge.as_deref(), w.paint.as_deref(), w.font.as_deref()) {
                changed.push(w.user.clone());
            }
            missing_catalog |= inner.cosmetics.cyextv_unknown(&w.user);
        }
    }
    (changed, missing_catalog)
}

/// V112-11 A live change: what this Twitch user now wears (catalog ids; `None` takes it off).
/// For the cyex.tv socket's `user.cosmetics_updated`.
pub fn apply_user_cosmetics(
    app: &AppHandle,
    user_id: &str,
    badge_id: Option<&str>,
    paint_id: Option<&str>,
    font_id: Option<&str>,
) {
    if !on(app) {
        return;
    }
    if let Some(queue) = app.try_state::<Queue>() {
        let mut s = queue.state.lock().unwrap_or_else(|p| p.into_inner());
        if s.looking {
            s.newer.insert(user_id.to_owned());
        }
    }
    let (changed, unknown) = {
        let state = app.state::<Emotes>();
        let mut inner = state.lock();
        let changed = inner.cosmetics.set_cyextv_user(user_id, badge_id, paint_id, font_id);
        let unknown = inner.cosmetics.cyextv_unknown(user_id);
        (changed, unknown)
    };
    if changed {
        super::changed(app, [user_id.to_owned()]);
    }
    if unknown {
        refresh_catalog(app);
    }
}

#[cfg(test)]
mod tests {
    use cyex_settings::schema::Chat;

    use super::*;

    fn people(from: usize, n: usize) -> Vec<String> {
        (from..from + n).map(|i| i.to_string()).collect()
    }

    /// V119-16 (handoff 2026-12-27-01) Pushed out by 300 others, a change made meanwhile was never
    /// seen: windows ask about a person once. Now their next message looks them up.
    #[test]
    fn v119_16_someone_pushed_out_is_read_again_when_they_write() {
        let (mut s, t) = (State::default(), Instant::now());
        assert_eq!(s.drawn(&people(7, 1), t).add, ["7"]);
        assert_eq!(std::mem::take(&mut s.waiting), ["7"]);
        assert_eq!(s.spoke("7", t + STALE * 9), None, "followed: the socket says what changes");
        let out = s.drawn(&people(1000, MAX_FOLLOWED), t + STALE * 10);
        assert_eq!(out.drop, ["7"]);
        s.waiting.clear();
        let gone = t + STALE * 10;
        assert_eq!(s.spoke("7", gone + STALE / 2), None, "not on every message");
        let back = s.spoke("7", gone + STALE).unwrap();
        assert_eq!((back.add.as_slice(), back.drop.len()), (["7".to_owned()].as_slice(), 1));
        assert_eq!(s.waiting, ["7"]);
        assert_eq!(s.spoke("7", gone + STALE), None, "once");
        assert_eq!(s.spoke("5", gone), None, "no window has drawn them");
        assert_eq!(s.following.len(), MAX_FOLLOWED);
    }

    /// Pushed out, then drawn by another window: followed again, and read again too.
    #[test]
    fn v119_16_someone_pushed_out_is_read_again_when_drawn_anew() {
        let (mut s, t) = (State::default(), Instant::now());
        s.drawn(&people(7, 1), t);
        s.drawn(&people(1000, MAX_FOLLOWED), t);
        s.waiting.clear();
        s.drawn(&people(1000, 5), t + STALE);
        assert!(s.waiting.is_empty(), "followed all along");
        assert_eq!(s.drawn(&people(7, 1), t + STALE).add, ["7"]);
        assert_eq!(s.waiting, ["7"]);
    }

    /// Pushed out and drawn again before what we know counts as old: read when they write.
    #[test]
    fn v119_22_someone_back_at_once_is_owed_a_read() {
        let (mut s, t) = (State::default(), Instant::now());
        s.drawn(&people(7, 1), t);
        s.drawn(&people(1000, MAX_FOLLOWED), t);
        s.waiting.clear();
        assert_eq!(s.drawn(&people(7, 1), t + STALE / 2).add, ["7"]);
        assert!(s.waiting.is_empty(), "not a read for every window at once");
        assert!(s.spoke("7", t + STALE).is_some());
        assert_eq!(std::mem::take(&mut s.waiting), ["7"]);
        assert_eq!(s.spoke("7", t + STALE), None, "once");
    }

    /// Who writes stays followed; the quiet go first.
    #[test]
    fn v119_16_writing_keeps_the_topic() {
        let (mut s, t) = (State::default(), Instant::now());
        s.drawn(&people(1, MAX_FOLLOWED), t);
        s.spoke("1", t);
        assert_eq!(s.drawn(&people(1000, 1), t).drop, ["2"]);
    }

    /// A resync reads the followed at once and everyone else drawn when they write next; a failed
    /// lookup is made up for the same way.
    #[test]
    fn v119_16_a_resync_forgets_nobody() {
        let (mut s, t) = (State::default(), Instant::now());
        s.drawn(&people(7, 1), t);
        s.drawn(&people(1000, MAX_FOLLOWED), t);
        s.waiting.clear();
        s.doubt(t);
        assert_eq!(s.waiting.len(), MAX_FOLLOWED);
        assert!(!s.waiting.iter().any(|u| u == "7"));
        s.waiting.clear();
        assert!(s.spoke("7", t).is_some());
        assert_eq!(std::mem::take(&mut s.waiting), ["7"]);
        assert_eq!(s.answered(&["7".to_owned()], true, t), Vec::<String>::new());
        assert!(s.spoke("7", t).is_some_and(|x| x == Topics::default()), "followed, but still owed a read");
        assert_eq!(s.waiting, ["7"]);
    }

    /// A live change that came while a lookup was out is the newer of the two.
    #[test]
    fn v119_16_a_live_change_beats_a_lookup_sent_before_it() {
        let queue = Queue::default();
        let t = Instant::now();
        queue.state.lock().unwrap().drawn(&people(7, 2), t);
        let (batch, _) = take(&queue);
        assert_eq!(batch, ["7", "8"]);
        let mut s = queue.state.lock().unwrap();
        assert!(s.looking);
        s.newer.insert("8".into());
        assert_eq!(s.answered(&batch, false, t), ["7"]);
        assert!(!s.looking && s.newer.is_empty());
    }

    /// V112-23 cyex.tv coming soon: the saved setting (on by default) starts no lookups, catalog
    /// reads or live topics until the switch flips.
    #[test]
    fn v112_23_cosmetics_wait_for_the_switch() {
        let c = Chat::default();
        assert!(c.cyextv_cosmetics, "the saved default stays on");
        assert!(!wanted(&c, false));
        assert!(wanted(&c, true));
        // V118-97, V118-98 Any one of the three is enough.
        let set = |cyextv_cosmetics, cyextv_badges, cyextv_fonts| Chat { cyextv_cosmetics, cyextv_badges, cyextv_fonts, ..Chat::default() };
        assert!(wanted(&set(true, false, false), true) && wanted(&set(false, true, false), true) && wanted(&set(false, false, true), true));
        assert!(!wanted(&set(false, false, false), true));
        assert_eq!(wanted(&c, cyex_core::CYEXTV_READY), cyex_core::CYEXTV_READY);
    }
}
