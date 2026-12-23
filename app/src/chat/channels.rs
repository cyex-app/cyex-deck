//! V107-R16 The joined channels, one place: login → channel id, join generation and how
//! many rooms (one per identity) and views use it. Joins and leaves go through here; other
//! modules hook in instead of pruning their own per-channel maps.
//!
//! Interface:
//! - [`Registry::room_opened`] gives the join's generation. An async load captures it and
//!   reports the channel id with [`Registry::known`], which says no once the channel was left
//!   (or left and joined again), so a late result is dropped instead of undone.
//! - Hooks get every [`Event`] once: `Known` (first id of a generation), `Gone` (last room
//!   left), `Shown` (first view), `Hidden` (last view), and V118-21 `Read` / `Unread`: the id is
//!   known and a tab keeps the chat or a view shows it. A room only the miner sits in is never
//!   `Read`, so whatever serves a reader (emotes, live topics) follows these, not `Known`. Events are fired one at a time, in
//!   order, after the state changed: a hook that checks [`Registry::joined`] sees the new
//!   state. Hooks must not call the mutating methods here, nor take the chat lock (leaves fire
//!   under it).

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, RwLock};

pub enum Event<'a> {
    Known { login: &'a str, id: &'a str, generation: u64 },
    Gone { login: &'a str },
    Shown { login: &'a str, account: Option<&'a str> },
    Hidden { login: &'a str },
    /// V118-21 Someone reads it from now on: a tab or a view. After `Known`.
    Read { login: &'a str, id: &'a str, generation: u64 },
    /// V118-21 Nobody reads it any more, whether a room stays (the miner's) or not. Before `Gone`.
    Unread { login: &'a str, id: &'a str, generation: u64 },
}

pub type Hook<C> = fn(&C, &Event);

pub struct Registry<C> {
    state: Mutex<State>,
    /// Held while a change fires its hooks, so two changes' events never interleave.
    dispatch: Mutex<()>,
    hooks: RwLock<Vec<Hook<C>>>,
}

#[derive(Default)]
struct State {
    next_gen: u64,
    /// V118-21 Logins (lower case) whose chat a tab keeps joined.
    tabs: HashSet<String>,
    by_login: HashMap<String, Joined>,
}

#[derive(Default)]
struct Joined {
    generation: u64,
    id: Option<String>,
    rooms: usize,
    views: usize,
    /// V118-21 `Read` was fired and `Unread` not yet.
    read: bool,
}

impl<C> Default for Registry<C> {
    fn default() -> Self {
        Self {
            state: Mutex::default(),
            dispatch: Mutex::new(()),
            hooks: RwLock::default(),
        }
    }
}

impl<C> Registry<C> {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn dispatch(&self) -> MutexGuard<'_, ()> {
        self.dispatch.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn fire(&self, ctx: &C, e: &Event) {
        for h in self.hooks.read().unwrap_or_else(|p| p.into_inner()).iter() {
            h(ctx, e);
        }
    }

    pub fn hook(&self, f: Hook<C>) {
        self.hooks.write().unwrap_or_else(|p| p.into_inner()).push(f);
    }

    /// V118-21 Fires `Read` or `Unread` when whether `login` is read changed. Call it with
    /// `dispatch` held and the state let go.
    fn settle(&self, ctx: &C, login: &str) {
        let (read, id, generation) = {
            let mut s = self.state();
            let tab = s.tabs.contains(&login.to_ascii_lowercase());
            let Some(j) = s.by_login.get_mut(login) else { return };
            let Some(id) = &j.id else { return };
            let read = j.rooms > 0 && (tab || j.views > 0);
            if read == j.read {
                return;
            }
            j.read = read;
            (read, id.clone(), j.generation)
        };
        let id = id.as_str();
        self.fire(ctx, &if read { Event::Read { login, id, generation } } else { Event::Unread { login, id, generation } });
    }

    /// V118-21 The logins (lower case) whose chat a tab keeps joined. Say so before joining or
    /// leaving their rooms.
    pub fn set_tabs(&self, ctx: &C, tabs: HashSet<String>) {
        let _d = self.dispatch();
        let logins: Vec<String> = {
            let mut s = self.state();
            if s.tabs == tabs {
                return;
            }
            s.tabs = tabs;
            s.by_login.keys().cloned().collect()
        };
        for l in &logins {
            self.settle(ctx, l);
        }
    }

    /// A room of `login` opened. The channel's join generation (a new one for its first room).
    pub fn room_opened(&self, login: &str) -> u64 {
        let _d = self.dispatch();
        let mut s = self.state();
        let fresh = s.by_login.get(login).is_none_or(|j| j.rooms == 0);
        if fresh {
            s.next_gen += 1;
        }
        let next = s.next_gen;
        let j = s.by_login.entry(login.to_owned()).or_default();
        if fresh {
            j.generation = next;
            j.id = None;
            j.read = false;
        }
        j.rooms += 1;
        j.generation
    }

    /// A room of `login` closed; its last one fires `Gone`.
    pub fn room_closed(&self, ctx: &C, login: &str) {
        let _d = self.dispatch();
        let gone = {
            let mut s = self.state();
            let Some(j) = s.by_login.get_mut(login) else { return };
            if j.rooms == 0 {
                return;
            }
            j.rooms -= 1;
            if j.rooms > 0 {
                return;
            }
            let gone = (j.generation, j.id.take(), std::mem::take(&mut j.read));
            if j.views == 0 {
                s.by_login.remove(login);
            }
            gone
        };
        if gone.2 && let Some(id) = gone.1.as_deref() {
            self.fire(ctx, &Event::Unread { login, id, generation: gone.0 });
        }
        self.fire(ctx, &Event::Gone { login });
    }

    /// A load for join `generation` found the channel id. `false`: that join is over, drop
    /// the result. The first id of a join fires `Known`.
    pub fn known(&self, ctx: &C, login: &str, generation: u64, id: &str) -> bool {
        let _d = self.dispatch();
        {
            let mut s = self.state();
            let Some(j) = s.by_login.get_mut(login).filter(|j| j.rooms > 0 && j.generation == generation) else {
                return false;
            };
            if j.id.is_some() {
                return true;
            }
            j.id = Some(id.to_owned());
        }
        self.fire(ctx, &Event::Known { login, id, generation });
        self.settle(ctx, login);
        true
    }

    /// Something shows `login` (a chat view, the stream manager); the first fires `Shown`.
    pub fn view_opened(&self, ctx: &C, login: &str, account: Option<&str>) {
        let _d = self.dispatch();
        let first = {
            let mut s = self.state();
            let j = s.by_login.entry(login.to_owned()).or_default();
            j.views += 1;
            j.views == 1
        };
        if first {
            self.fire(ctx, &Event::Shown { login, account });
            self.settle(ctx, login);
        }
    }

    /// The last view of `login` closing fires `Hidden`.
    pub fn view_closed(&self, ctx: &C, login: &str) {
        let _d = self.dispatch();
        {
            let mut s = self.state();
            let Some(j) = s.by_login.get_mut(login) else { return };
            if j.views == 0 {
                return;
            }
            j.views -= 1;
            if j.views > 0 {
                return;
            }
            if j.rooms == 0 {
                s.by_login.remove(login);
            }
        }
        self.fire(ctx, &Event::Hidden { login });
        self.settle(ctx, login);
    }

    /// Join `generation` of `login` is still on.
    pub fn current(&self, login: &str, generation: u64) -> bool {
        self.state()
            .by_login
            .get(login)
            .is_some_and(|j| j.rooms > 0 && j.generation == generation)
    }

    /// V118-21 Join `generation` of `login` is on and someone reads it.
    pub fn reading(&self, login: &str, generation: u64) -> bool {
        self.state().by_login.get(login).is_some_and(|j| j.read && j.generation == generation)
    }

    /// The join `login` is in now.
    pub fn generation(&self, login: &str) -> Option<u64> {
        self.state().by_login.get(login).filter(|j| j.rooms > 0).map(|j| j.generation)
    }

    /// Some room has `login` joined.
    pub fn joined(&self, login: &str) -> bool {
        self.state().by_login.get(login).is_some_and(|j| j.rooms > 0)
    }

    /// The channel id of a joined channel, once a load found it.
    pub fn id(&self, login: &str) -> Option<String> {
        self.state().by_login.get(login).and_then(|j| j.id.clone())
    }

    /// The joined channel with this id.
    pub fn login_of(&self, id: &str) -> Option<String> {
        self.state()
            .by_login
            .iter()
            .find(|(_, j)| j.id.as_deref() == Some(id))
            .map(|(l, _)| l.clone())
    }

    /// Channels with a room or a view, for the memory probe.
    #[cfg(any(test, feature = "mocks"))]
    pub fn count(&self) -> usize {
        self.state().by_login.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Log = Mutex<Vec<String>>;

    fn log(ctx: &Log, e: &Event) {
        let line = match e {
            Event::Known { login, id, generation } => format!("known {login} {id} {generation}"),
            Event::Gone { login } => format!("gone {login}"),
            Event::Shown { login, account } => format!("shown {login} {account:?}"),
            Event::Hidden { login } => format!("hidden {login}"),
            Event::Read { login, id, generation } => format!("read {login} {id} {generation}"),
            Event::Unread { login, id, generation } => format!("unread {login} {id} {generation}"),
        };
        ctx.lock().unwrap().push(line);
    }

    fn reg() -> (Registry<Log>, Log) {
        let r = Registry::default();
        r.hook(log);
        (r, Log::default())
    }

    #[test]
    fn v107_r16_a_late_load_after_leave_is_dropped() {
        let (r, ctx) = reg();
        let g = r.room_opened("a");
        r.room_closed(&ctx, "a");
        assert!(!r.known(&ctx, "a", g, "1"));
        assert_eq!(r.id("a"), None);
        assert_eq!(*ctx.lock().unwrap(), ["gone a"]);
        assert_eq!(r.count(), 0);
    }

    #[test]
    fn v107_r16_rejoin_gets_a_new_generation() {
        let (r, ctx) = reg();
        let g1 = r.room_opened("a");
        assert!(r.known(&ctx, "a", g1, "1"));
        r.room_closed(&ctx, "a");
        let g2 = r.room_opened("a");
        assert_ne!(g1, g2);
        assert!(!r.current("a", g1) && r.current("a", g2));
        assert!(!r.known(&ctx, "a", g1, "1"), "the first join's load is stale");
        assert_eq!(r.id("a"), None);
        assert!(r.known(&ctx, "a", g2, "1"));
        assert_eq!(r.login_of("1").as_deref(), Some("a"));
    }

    #[test]
    fn v107_r16_every_hook_fires_once() {
        let (r, ctx) = reg();
        let g = r.room_opened("a");
        assert_eq!(r.room_opened("a"), g, "a second identity shares the join");
        assert!(r.known(&ctx, "a", g, "1") && r.known(&ctx, "a", g, "1"));
        r.view_opened(&ctx, "a", Some("me"));
        r.view_opened(&ctx, "a", None);
        r.view_closed(&ctx, "a");
        r.room_closed(&ctx, "a");
        r.view_closed(&ctx, "a");
        r.view_closed(&ctx, "a");
        r.room_closed(&ctx, "a");
        r.room_closed(&ctx, "a");
        assert_eq!(
            *ctx.lock().unwrap(),
            ["known a 1 1", "shown a Some(\"me\")", "read a 1 1", "hidden a", "unread a 1 1", "gone a"]
        );
        assert_eq!(r.count(), 0);
    }

    #[test]
    fn v107_r16_a_view_without_a_room_is_not_joined() {
        let (r, ctx) = reg();
        r.view_opened(&ctx, "a", None);
        assert!(!r.joined("a"));
        let g = r.room_opened("a");
        assert!(r.known(&ctx, "a", g, "1"));
        r.room_closed(&ctx, "a");
        assert!(!r.joined("a") && r.id("a").is_none() && r.count() == 1);
        r.view_closed(&ctx, "a");
        assert_eq!(r.count(), 0);
    }

    #[test]
    fn v107_r16_a_thousand_joins_and_leaves_leave_nothing() {
        let (r, ctx) = reg();
        r.room_opened("stay");
        for i in 0..1000 {
            let login = format!("c{i}");
            let g = r.room_opened(&login);
            r.view_opened(&ctx, &login, None);
            r.known(&ctx, &login, g, &i.to_string());
            r.view_closed(&ctx, &login);
            r.room_closed(&ctx, &login);
        }
        assert_eq!(r.count(), 1);
        // Known, shown, read, hidden, unread, gone.
        assert_eq!(ctx.lock().unwrap().len(), 6000);
    }

    fn tabs(logins: &[&str]) -> HashSet<String> {
        logins.iter().map(|l| (*l).to_owned()).collect()
    }

    #[test]
    fn v118_21_a_room_only_the_miner_sits_in_is_never_read() {
        let (r, ctx) = reg();
        let g = r.room_opened("a");
        r.known(&ctx, "a", g, "1");
        assert!(!r.reading("a", g));
        r.room_closed(&ctx, "a");
        assert_eq!(*ctx.lock().unwrap(), ["known a 1 1", "gone a"]);
    }

    #[test]
    fn v118_21_a_tab_or_a_view_reads_it_at_that_moment() {
        let (r, ctx) = reg();
        // The miner's room first, then a tab, then a view too; the tab goes, then the view.
        let g = r.room_opened("a");
        r.known(&ctx, "a", g, "1");
        r.set_tabs(&ctx, tabs(&["a", "other"]));
        assert!(r.reading("a", g));
        r.view_opened(&ctx, "a", None);
        r.set_tabs(&ctx, tabs(&["other"]));
        assert!(r.reading("a", g), "the pop-out still shows it");
        r.view_closed(&ctx, "a");
        assert!(!r.reading("a", g) && r.current("a", g), "the miner's room stays");
        r.view_opened(&ctx, "a", None);
        assert_eq!(
            *ctx.lock().unwrap(),
            ["known a 1 1", "read a 1 1", "shown a None", "hidden a", "unread a 1 1", "shown a None", "read a 1 1"]
        );
    }

    #[test]
    fn v118_21_a_tabs_room_is_read_once_its_id_is_known() {
        let (r, ctx) = reg();
        r.set_tabs(&ctx, tabs(&["a"]));
        let g = r.room_opened("a");
        assert!(ctx.lock().unwrap().is_empty());
        r.known(&ctx, "a", g, "1");
        r.set_tabs(&ctx, tabs(&[]));
        r.room_closed(&ctx, "a");
        assert_eq!(*ctx.lock().unwrap(), ["known a 1 1", "read a 1 1", "unread a 1 1", "gone a"]);
    }
}
