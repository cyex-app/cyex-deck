//! V118-93 What the people in Global mentions wear, and their personal emotes. 7TV pushes both only to
//! sockets that listen in the chat, so for a channel without one the profiles are read (public, no
//! token): a few people per request, one request every [`GAP`], each person once per [`EVERY`].
//! In a storm of matches only the last [`QUEUE`] people wait; the others stay plain. cyex.tv's
//! personal sets have their own batches (`cyextv`), its paints and badges come when drawn (`looks`);
//! BTTV's and FFZ's badges and the extra sets are lists the app has anyway.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cyex_emotes::seventv::account::query::MAX_WORN;
use cyex_emotes::seventv::account::wearing::Worn as Profile;
use cyex_emotes::seventv::api;
use cyex_settings::Partition;
use cyex_settings::schema::Chat as ChatSettings;
use cyex_twitch::pace::Lane;
use tauri::{AppHandle, Manager};
use tokio::sync::Notify;

use super::guest::Cool;
use super::looks::{self, Worn};
use super::{live, load};
use crate::settings::Settings;

/// Wait for more people to gather before a request.
const GATHER: Duration = Duration::from_millis(400);
/// Least time between two requests: 30 a minute, 150 people.
const GAP: Duration = Duration::from_secs(2);
/// A person is read again after this.
const EVERY: Duration = Duration::from_secs(30 * 60);
/// People waiting at most, the longest waiting out first.
const QUEUE: usize = 40;
/// People remembered as read; past it the list starts over.
const MAX_ASKED: usize = 2_000;

#[derive(Default)]
struct Queue {
    state: Mutex<State>,
    wake: Notify,
}

#[derive(Default)]
struct State {
    waiting: VecDeque<String>,
    asked: HashMap<String, Instant>,
    cool: Cool,
}

impl State {
    /// True when `user` waits for a read now.
    fn ask(&mut self, user: &str, now: Instant) -> bool {
        let known = self.asked.get(user).is_some_and(|t| now.saturating_duration_since(*t) < EVERY);
        if known || self.cool.cooling(now) || self.waiting.iter().any(|u| u == user) {
            return false;
        }
        if self.waiting.len() >= QUEUE {
            self.waiting.pop_front();
        }
        self.waiting.push_back(user.to_owned());
        true
    }

    /// The next few people, the newest first: their lines are the ones in view.
    fn take(&mut self, now: Instant) -> Vec<String> {
        let mut batch = Vec::new();
        while batch.len() < MAX_WORN
            && let Some(u) = self.waiting.pop_back()
        {
            if self.asked.len() >= MAX_ASKED {
                self.asked.clear();
            }
            self.asked.insert(u.clone(), now);
            batch.push(u);
        }
        batch
    }

    /// The read failed: nobody is asked about for a while, these people can be again then.
    fn failed(&mut self, batch: &[String], now: Instant) {
        self.cool.failed(now);
        self.waiting.clear();
        for u in batch {
            self.asked.remove(u);
        }
    }
}

impl Queue {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// Whether anything 7TV knows of a person would be drawn.
fn wanted(c: &ChatSettings) -> bool {
    c.seventv_emotes || c.badges.seventv || c.paints.seventv
}

fn on(app: &AppHandle) -> bool {
    wanted(&app.state::<Settings>().read_arc::<ChatSettings>(Partition::Chat))
}

pub fn spawn(app: AppHandle) {
    app.manage(Queue::default());
    tauri::async_runtime::spawn(async move {
        let queue = app.state::<Queue>();
        loop {
            queue.wake.notified().await;
            tokio::time::sleep(GATHER).await;
            loop {
                let batch = queue.lock().take(Instant::now());
                if batch.is_empty() {
                    break;
                }
                // Switched off while they waited.
                if on(&app) {
                    read(&app, &queue, batch).await;
                }
                tokio::time::sleep(GAP).await;
            }
        }
    });
}

/// The sender of a global mention in a channel without a chat.
pub fn want(app: &AppHandle, user: &str) {
    if user.is_empty() || user.len() > 20 || !user.bytes().all(|b| b.is_ascii_digit()) {
        return;
    }
    super::cyextv::want(app, &[user.to_owned()]);
    let Some(queue) = app.try_state::<Queue>() else { return };
    if on(app) && queue.lock().ask(user, Instant::now()) {
        queue.wake.notify_one();
    }
}

async fn read(app: &AppHandle, queue: &Queue, batch: Vec<String>) {
    match api::worn(&load::http(app), &batch, Lane::Back).await {
        Ok(people) => {
            queue.lock().cool.worked();
            dress(app, people).await;
        }
        Err(e) => {
            eprintln!("emotes: no 7TV looks for global mentions: {}", e.describe("7TV"));
            queue.lock().failed(&batch, Instant::now());
        }
    }
}

/// Puts what was read in, like the socket's events would. Only what someone wears: a socket may
/// have said more meanwhile.
async fn dress(app: &AppHandle, people: Vec<(String, Profile)>) {
    let mut grants = Vec::new();
    for (user, p) in people {
        if p.wearing.paint.is_some() {
            looks::wear(app, &user, Worn::Paint(p.wearing.paint));
        }
        if p.wearing.badge.is_some() {
            looks::wear(app, &user, Worn::Badge(p.wearing.badge));
        }
        grants.extend(p.sets.into_iter().map(|s| (user.clone(), s)));
    }
    live::grant(app, grants).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v118_93_a_person_is_read_once_in_a_while() {
        let (mut s, t) = (State::default(), Instant::now());
        assert!(s.ask("1", t));
        assert!(!s.ask("1", t), "waiting already");
        assert_eq!(s.take(t), ["1"]);
        assert!(!s.ask("1", t + EVERY - Duration::from_secs(1)));
        assert!(s.ask("1", t + EVERY));
    }

    #[test]
    fn v118_93_a_storm_of_people_keeps_the_last_few_waiting() {
        let (mut s, t) = (State::default(), Instant::now());
        for i in 0..1_200 {
            s.ask(&i.to_string(), t);
            assert!(s.waiting.len() <= QUEUE);
        }
        let first = s.take(t);
        assert_eq!(first.len(), MAX_WORN);
        assert_eq!(first[0], "1199", "the newest first");
        let mut requests = 1;
        while !s.take(t).is_empty() {
            requests += 1;
        }
        assert_eq!(requests, QUEUE / MAX_WORN);
        // One that was pushed out can be asked for again.
        assert!(s.ask("3", t));
    }

    #[test]
    fn v118_93_a_failed_read_stops_all_for_a_while() {
        let (mut s, t) = (State::default(), Instant::now());
        s.ask("1", t);
        let batch = s.take(t);
        s.ask("2", t);
        s.failed(&batch, t);
        assert!(s.waiting.is_empty());
        assert!(!s.ask("1", t + Duration::from_secs(299)));
        assert!(s.ask("1", t + Duration::from_secs(300)));
    }

    #[test]
    fn v118_93_nothing_is_asked_when_7tv_is_off() {
        let mut c = ChatSettings::default();
        assert!(wanted(&c));
        c.seventv_emotes = false;
        c.badges.seventv = false;
        assert!(wanted(&c), "paints");
        c.paints.seventv = false;
        assert!(!wanted(&c));
    }
}
