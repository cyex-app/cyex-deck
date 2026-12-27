//! V109-B02 cyex badges in chat. The snapshot of everyone (`badges::cyex::ask`) is asked a few
//! seconds after start and every 30 minutes with its ETag, kept as one map (Twitch id → badges)
//! and handed to `Cosmetics` as the `cyex` set. The switch (Chat → Emotes and badges) off: nothing
//! is asked and the set goes. An account's own equip change shows in its chat at once.
//! V109-B10 Badge kinds come from the catalog; a held id it doesn't name yet asks for the
//! catalog again, once per id per session.
//! V119-27 A server that says when to come back (`Retry-After`) isn't asked before that.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cyex_emotes::badges::BadgeSet;
use cyex_emotes::badges::cyex::{self, Bases, Held, Kinds, OneTime, Source, Tagged};
use cyex_twitch::Http;
use cyex_settings::Partition;
use cyex_settings::schema::Chat as ChatSettings;
use tauri::{AppHandle, Manager};

use super::Emotes;

/// Startup settles first.
const FIRST: Duration = Duration::from_secs(4);
/// After a failed ask (the spec asks for 5 minutes at least).
const RETRY: Duration = Duration::from_secs(5 * 60);
/// The longest `Retry-After` taken at its word.
const HOLD_MAX: Duration = Duration::from_secs(24 * 60 * 60);
/// An own change wins over the snapshot until the snapshot agrees, or this long.
const OWN_KEEP: Duration = Duration::from_secs(60 * 60);

#[derive(Default)]
struct Book {
    /// The running task; a newer number replaces an older one.
    run: Option<u64>,
    next: u64,
    tag: Tagged,
    kinds: Option<Kinds>,
    users: HashMap<String, Vec<Held>>,
    /// Own accounts' badges after an equip change or a `/me` read.
    own: HashMap<String, (Instant, Vec<Held>)>,
    /// V109-B10 Ids the catalog was asked again for, this session.
    asked: HashSet<String>,
    /// V119-27 Nothing is asked before this (`Retry-After`).
    hold: Option<Instant>,
}

/// V119-27 When to ask next: the usual wait, later when the server said so.
fn next_ask(ok: bool, hold: Option<Duration>) -> Duration {
    let usual = if ok { cyex::REFRESH } else { RETRY };
    usual.max(hold.unwrap_or_default().min(HOLD_MAX))
}

impl Book {
    /// How long the server still wants quiet.
    fn held(&self) -> Option<Duration> {
        self.hold.map(|until| until.saturating_duration_since(Instant::now())).filter(|left| !left.is_zero())
    }

    /// V119-27 Keeps how long the server wants quiet: a 429 at least `RETRY`, whatever it says.
    fn keep_hold(&mut self, limited: bool, hold: Option<Duration>) {
        self.set_hold(if limited { Some(next_ask(false, hold)) } else { hold });
    }

    /// An own change that is an hour old no longer wins, also when the list didn't change since.
    /// `true` when one went.
    fn expire_own(&mut self, now: Instant) -> bool {
        let n = self.own.len();
        self.own.retain(|_, (at, _)| now.duration_since(*at) <= OWN_KEEP);
        n != self.own.len()
    }

    fn set_hold(&mut self, hold: Option<Duration>) {
        if let Some(h) = hold {
            self.hold = self.hold.max(Some(Instant::now() + h.min(HOLD_MAX)));
        }
    }

    /// Ids not named by the catalog and not asked for yet; marks them asked.
    fn ask_for<'a>(&mut self, held: impl IntoIterator<Item = &'a Held>) -> bool {
        if self.held().is_some() {
            return false;
        }
        let new: Vec<String> = cyex::unknown(self.kinds.as_ref(), held)
            .into_iter()
            .filter(|id| !self.asked.contains(id))
            .collect();
        let any = !new.is_empty();
        self.asked.extend(new);
        any
    }
}

#[derive(Default)]
struct State(Mutex<Book>);

impl State {
    fn lock(&self) -> MutexGuard<'_, Book> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

pub(super) fn init(app: &AppHandle) {
    app.manage(State::default());
    sync(app);
}

pub(crate) fn wanted(app: &AppHandle) -> bool {
    app.state::<crate::settings::Settings>()
        .read::<ChatSettings>(Partition::Chat)
        .badges
        .cyex
}

/// The switch changed (or the app started).
pub(super) fn sync(app: &AppHandle) {
    let Some(st) = app.try_state::<State>() else {
        return;
    };
    let want = wanted(app);
    let (start, stop) = {
        let mut b = st.lock();
        match (want, b.run) {
            (true, None) => {
                b.next += 1;
                b.run = Some(b.next);
                (b.run, false)
            }
            (false, Some(_)) => {
                b.run = None;
                b.tag.reset();
                b.users.clear();
                b.kinds = None;
                (None, true)
            }
            _ => (None, false),
        }
    };
    if stop {
        let changed = app.state::<Emotes>().lock().cosmetics.replace_extra(BadgeSet::Cyex, None);
        super::looks::changed(app, changed);
    }
    if let Some(run) = start {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { keep(app, run).await });
    }
}

fn current(app: &AppHandle, run: u64) -> bool {
    app.try_state::<State>().is_some_and(|s| s.lock().run == Some(run))
}

async fn keep(app: AppHandle, run: u64) {
    let mut wait = FIRST;
    loop {
        tokio::time::sleep(wait).await;
        if !current(&app, run) {
            return;
        }
        let http = app.state::<crate::auth::Auth>().http.clone();
        let at = crate::cyex::badge_bases(&app);
        let st = app.state::<State>();
        if let Some(left) = st.lock().held() {
            wait = left;
            continue;
        }
        let need_kinds = st.lock().kinds.is_none();
        let kinds = if need_kinds { ask_kinds(&app, &http, &at).await } else { None };
        // cyex.tv just asked for quiet: the list of people comes from where the kinds did, or waits.
        let hold = st.lock().held();
        let from = if hold.is_some() { Source::First } else { Source::Deck };
        if hold.is_some() && kinds.is_none() {
            wait = next_ask(false, hold);
            continue;
        }
        let mut tag = {
            let mut b = st.lock();
            // The switch went off (or off and on) meanwhile.
            if b.run != Some(run) {
                return;
            }
            std::mem::take(&mut b.tag)
        };
        let cyex::Asked { got, hold } = cyex::fetch_users(&http, &at, from, &mut tag).await;
        let new_kinds = {
            let mut b = st.lock();
            // Also when the switch went off meanwhile: the next run mustn't ask before that.
            b.keep_hold(got.as_ref().is_err_and(|e| e.is_rate_limited()), hold);
            if b.run != Some(run) {
                return;
            }
            b.tag = tag;
            let new = kinds.is_some();
            if kinds.is_some() {
                b.kinds = kinds;
            }
            new
        };
        wait = next_ask(got.is_ok(), hold);
        match got {
            Ok(Some(snap)) => {
                let people = snap.users.len();
                // A kind the catalog doesn't name yet: ask for the catalog once more.
                let again = st.lock().ask_for(snap.users.values().flatten());
                let named = if again { ask_kinds(&app, &http, &at).await } else { None };
                {
                    let mut b = st.lock();
                    if b.run != Some(run) {
                        return;
                    }
                    if named.is_some() {
                        b.kinds = named;
                    }
                    b.users = snap.users;
                    let users = &b.users;
                    let now = Instant::now();
                    let agreed: Vec<String> = b
                        .own
                        .iter()
                        .filter(|(id, (at, list))| now.duration_since(*at) > OWN_KEEP || same(users.get(*id), list))
                        .map(|(id, _)| id.clone())
                        .collect();
                    for id in agreed {
                        b.own.remove(&id);
                    }
                }
                eprintln!("emotes: cyex badges for {people} people");
                apply(&app);
            }
            Ok(None) => {
                let expired = {
                    let mut b = st.lock();
                    b.run == Some(run) && b.expire_own(Instant::now())
                };
                if new_kinds || expired {
                    apply(&app);
                }
            }
            Err(e) => {
                eprintln!("emotes: no cyex badges: {}", e.describe("cyex"));
            }
        }
    }
}

/// The kinds, unless the server asked for quiet; its next `Retry-After` is kept.
async fn ask_kinds(app: &AppHandle, http: &Http, at: &Bases) -> Option<Kinds> {
    let st = app.state::<State>();
    if st.lock().held().is_some() {
        return None;
    }
    let a = cyex::fetch_kinds(http, at).await;
    st.lock().keep_hold(a.got.as_ref().is_err_and(|e| e.is_rate_limited()), a.hold);
    a.got.ok()
}

/// Whether the snapshot shows what the own change shows.
fn same(snap: Option<&Vec<Held>>, own: &[Held]) -> bool {
    let a: Vec<&Held> = snap.map(|l| cyex::shown(l)).unwrap_or_default();
    a == cyex::shown(own)
}

/// Hands everyone's badges (own changes on top) to chat.
fn apply(app: &AppHandle) {
    let Some(st) = app.try_state::<State>() else {
        return;
    };
    let base = crate::cyex::base(app);
    let loaded = {
        let b = st.lock();
        if b.run.is_none() {
            return;
        }
        let mut all: HashMap<&String, &Vec<Held>> = b.users.iter().collect();
        for (id, (_, list)) in &b.own {
            all.insert(id, list);
        }
        cyex::build(b.kinds.as_ref(), &base, all)
    };
    let changed = app.state::<Emotes>().lock().cosmetics.replace_extra(BadgeSet::Cyex, Some(loaded));
    super::looks::changed(app, changed);
}

/// V109-B10 The one-time badges of the catalog, for the cosmetics editor. `ids` the account
/// holds that the catalog doesn't name yet ask for it again first (once per id per session);
/// without a catalog at all it's asked for now.
pub async fn catalog(app: &AppHandle, ids: &[String]) -> Vec<OneTime> {
    let base = crate::cyex::base(app);
    let Some(st) = app.try_state::<State>() else {
        return Vec::new();
    };
    let ask = {
        let mut b = st.lock();
        let held: Vec<Held> = ids
            .iter()
            .map(|id| Held {
                id: id.clone(),
                number: None,
                images: None,
            })
            .collect();
        let first = b.kinds.is_none() && b.held().is_none() && b.asked.insert(String::new());
        b.ask_for(&held) || first
    };
    if ask {
        let http = app.state::<crate::auth::Auth>().http.clone();
        if let Some(k) = ask_kinds(app, &http, &crate::cyex::badge_bases(app)).await {
            st.lock().kinds = Some(k);
            apply(app);
        }
    }
    let b = st.lock();
    match b.kinds.as_ref() {
        Some(k) => k.one_time(&base),
        // Offline: the two built-in ones, with their documented pictures.
        None => [cyex::FOUNDER, cyex::SUPPORTER]
            .iter()
            .map(|id| OneTime {
                id: (*id).to_owned(),
                title: cyex::title(id, None, None),
                images: cyex::pictures(None, &base, id),
                still: None,
            })
            .collect(),
    }
}

/// An own account's badges as cyex says now (`None`: the account is gone).
pub fn set_own(app: &AppHandle, account: &str, list: Option<Vec<Held>>) {
    let Some(st) = app.try_state::<State>() else {
        return;
    };
    let changed = {
        let mut b = st.lock();
        match list {
            Some(l) => {
                let old = b.own.get(account).map(|(_, o)| o.clone());
                let shown_now = b.users.get(account);
                let differs = old.as_ref() != Some(&l) && !(old.is_none() && same(shown_now, &l));
                if differs {
                    b.own.insert(account.to_owned(), (Instant::now(), l));
                }
                differs
            }
            None => b.own.remove(account).is_some(),
        }
    };
    if changed {
        apply(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(id: &str) -> Held {
        Held {
            id: id.into(),
            number: (id == "founder").then_some(1),
            images: None,
        }
    }

    #[test]
    fn unknown_kinds_are_asked_for_once() {
        let mut b = Book::default();
        assert!(b.ask_for(&[held("streak-1y")]), "no catalog: ask");
        assert!(!b.ask_for(&[held("streak-1y")]), "asked already this session");
        assert!(b.ask_for(&[held("gold"), held("custom")]));
        assert!(!b.ask_for(&[held("custom"), held("Bad Id")]), "custom and junk never ask");
    }

    #[test]
    fn v119_27_the_next_ask_waits_as_long_as_the_server_says() {
        let s = Duration::from_secs;
        assert_eq!(next_ask(true, None), s(1800), "every 30 minutes");
        assert_eq!(next_ask(true, Some(s(60))), s(1800));
        assert_eq!(next_ask(false, None), s(300));
        assert_eq!(next_ask(false, Some(s(60))), s(300), "never under 5 minutes");
        assert_eq!(next_ask(false, Some(s(900))), s(900));
        assert_eq!(next_ask(true, Some(s(7200))), s(7200), "the first API answered, cyex.tv's still wants quiet");
        assert_eq!(next_ask(false, Some(s(u64::MAX))), HOLD_MAX);
        let mut b = Book::default();
        assert_eq!(b.held(), None);
        b.set_hold(Some(s(900)));
        b.set_hold(None);
        assert!(b.held().is_some_and(|l| l > s(890)));
        assert!(!b.ask_for(&[held("streak-1y")]), "not now");
        b.hold = None;
        assert!(b.ask_for(&[held("streak-1y")]), "and asked for later");
    }

    #[test]
    fn v119_27_a_429_without_a_time_still_means_five_minutes() {
        for hold in [None, Some(Duration::ZERO), Some(Duration::from_secs(5))] {
            let mut b = Book::default();
            b.keep_hold(true, hold);
            assert!(b.held().is_some_and(|l| l > Duration::from_secs(290)), "{hold:?}");
        }
        let mut b = Book::default();
        b.keep_hold(false, None);
        assert_eq!(b.held(), None);
    }

    #[test]
    fn v119_27_an_own_change_ends_after_an_hour_on_an_unchanged_list() {
        let now = Instant::now() + OWN_KEEP * 2;
        let mut b = Book::default();
        b.own.insert("1".into(), (now - OWN_KEEP / 2, vec![held("founder")]));
        b.own.insert("2".into(), (now - OWN_KEEP - Duration::from_secs(1), vec![held("founder")]));
        assert!(b.expire_own(now));
        assert!(b.own.contains_key("1") && !b.own.contains_key("2"));
        assert!(!b.expire_own(now), "nothing more to do");
    }

    #[test]
    fn own_changes_match_the_snapshot_by_what_shows() {
        let snap = vec![held("founder"), held("supporter")];
        assert!(same(Some(&snap), &[held("founder")]), "the rule shows founder only");
        assert!(!same(Some(&snap), &[held("supporter")]));
        assert!(same(None, &[]), "nothing on both sides");
        assert!(!same(None, &[held("supporter")]));
    }
}
