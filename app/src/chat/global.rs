//! V104-02 Global mentions. logs.cyex.app's firehose (refs 5.16) is read only while the
//! switch is on and a global mention has something to find. Every line is matched here
//! (`cyex_chat::mentions`); the list never leaves the app. Lines are peeked at without
//! parsing, the compiled list is swapped in without locking per line, and only a match
//! is parsed in full. Matches go to the Mentions tab and/or a custom feed (V107-H16, per
//! row) marked global, with the same alerts as a chat's own mentions.
//! V111-12 The same list also runs on every live line of the open chats and of the
//! background reads of channels where the account has a role (`role_reads`), so those come
//! straight from Twitch, not through logs.cyex.app (which lags a little, and gets Twitch's
//! chat delay where you'd skip it). Whichever copy of a message comes first counts; later
//! ones are dropped by id, and one alert gap covers every path.
//! V117-16 Every match lands where global mentions go, whatever channel it came from (a tabbed
//! one too) and whether the chat's own Mentions has it as well; one ping per message.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cyex_chat::build::{self, Colors, Ctx, Incoming};
use cyex_chat::irc::Line;
use cyex_chat::mentions::{self, MentionSet};
use cyex_chat::model::{ChatMessage, Flag, Highlight, HighlightKind, ModRole, Sender};
use cyex_chat::rules::{Outcome, Rules};
use cyex_chat::tokenize::Emotes;
use cyex_settings::Partition;
use cyex_settings::schema::Highlights;
use cyex_twitch::firehose::{self, Status};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::watch;
use ts_rs::TS;

use super::overlap::Overlap;
use crate::settings::Settings;

const EVENT: &str = "mentions:global";
/// V108-GM The feed behind the Global mentions tab in the title bar.
pub const TAB_FEED: &str = "Global mentions";
/// More matches than this in a second are dropped: a pattern that broad would bury the
/// Mentions tab.
const MAX_PER_SECOND: u32 = 20;
/// Sounds, flashes and pop-ups from global mentions at most this often.
const ALERT_GAP: Duration = Duration::from_secs(3);

/// The firehose connection, for the settings page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "state", rename_all = "camelCase")]
#[ts(export, rename = "GlobalStatus")]
pub enum GlobalStatus {
    /// Switched off, or nothing to look for.
    #[default]
    Off,
    Connecting,
    Connected,
    Offline {
        #[serde(rename = "retrySecs")]
        retry_secs: u32,
    },
}

#[derive(Default)]
pub struct Global {
    inner: Mutex<Inner>,
    shared: Arc<Shared>,
}

/// What the reader reads: the newest list, picked up when the generation moves, so no
/// line takes a lock.
#[derive(Default)]
struct Shared {
    set: Mutex<Arc<MentionSet>>,
    /// V108-GM Where a row's "tab" choice goes: the Global mentions tab or the chosen feed.
    dest: Mutex<Option<Arc<str>>>,
    generation: AtomicU64,
    /// V111-12 The list has something to find: chat lines skip everything else when not.
    active: AtomicBool,
    /// V111-12 Messages already taken and the last alert, for every path at once.
    gate: Mutex<Gate>,
    /// V111-12 The reader for chat lines (open chats and role reads), made on first use.
    irc: Mutex<Option<Reader>>,
    /// V117-16 Messages a chat's own highlight pinged, so the global copy doesn't ping again.
    overlap: Mutex<Overlap>,
}

/// V111-12 One message counts once, whichever path brings it first (the firehose, an open
/// chat, a role read); alerts at most every [`ALERT_GAP`] across all of them.
#[derive(Default)]
struct Gate {
    seen: VecDeque<(String, Instant)>,
    last_alert: Option<Instant>,
}

impl Gate {
    /// False when this message id was taken already.
    fn first(&mut self, id: &str, now: Instant) -> bool {
        super::mention::remember(&mut self.seen, id, now)
    }

    /// Whether an alert may go now; if so, it counts as the last one.
    fn alert(&mut self, now: Instant) -> bool {
        if self.last_alert.is_some_and(|t| now.saturating_duration_since(t) < ALERT_GAP) {
            return false;
        }
        self.last_alert = Some(now);
        true
    }
}

#[derive(Default)]
struct Inner {
    stop: Option<watch::Sender<bool>>,
    /// Which reader may report its status: an old one still closing doesn't.
    run: u64,
    status: GlobalStatus,
    /// V108-GM The switch at the last sync: turning it on adds your name as a row.
    was_on: Option<bool>,
}

impl Global {
    /// V118-93 Switched on, with something to find.
    pub(super) fn is_active(&self) -> bool {
        self.shared.active.load(Ordering::Acquire)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }
}

pub fn init(app: &AppHandle) {
    app.manage(Global::default());
    super::role_reads::init(app);
    sync(app);
}

/// V111-12 A raw line off a chat connection (an open chat's or a role read's): matched
/// like a firehose line. Anything but a chat message costs a peek.
pub fn irc_line(app: &AppHandle, raw: &str) {
    let Some(global) = app.try_state::<Global>() else { return };
    let shared = &global.shared;
    if !shared.active.load(Ordering::Acquire) {
        return;
    }
    let mut irc = shared.irc.lock().unwrap_or_else(|p| p.into_inner());
    irc.get_or_insert_with(|| Reader::new(app.clone())).line(shared, raw);
}

/// V119-25 The global mentions in a chat's history lines, with their feeds, matched as a live line is.
/// Nothing pings, and live lines don't wait: this takes neither their reader nor their limits.
pub(super) fn in_history(app: &AppHandle, channel: &str, raw: &[String]) -> Vec<(Arc<ChatMessage>, Vec<String>)> {
    let Some(global) = app.try_state::<Global>().filter(|g| g.is_active()) else { return Vec::new() };
    let set = global.shared.set.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let dest = global.shared.dest.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let hits = Hits { set: &set, dest: dest.as_deref() };
    let mut scratch = String::new();
    if !raw.iter().any(|l| hits.routes(l, &mut scratch).is_some()) {
        return Vec::new();
    }
    let accounts = crate::auth::accounts(app);
    let rules = super::rules::current(app);
    let role = super::roles::best(app, channel);
    let emotes = crate::emotes::feed_room(app, channel);
    hits.messages(raw, &emotes, |id| accounts.get(id).is_some(), |s| skips(&rules, s, channel, || role))
}

/// The global list and where its tab choice goes.
struct Hits<'a> {
    set: &'a MentionSet,
    dest: Option<&'a str>,
}

impl Hits<'_> {
    /// The colour and feeds of a matching chat line; none when it goes nowhere.
    fn routes(&self, raw: &str, scratch: &mut String) -> Option<(String, Vec<String>)> {
        let (color, out) = outcome(self.set, mentions::peek(raw)?.text, scratch)?;
        let routes = place(out.routes, self.dest);
        (!routes.is_empty()).then_some((color, routes))
    }

    /// Only a match is parsed. A deletion or timeout further down marks the ones it is about.
    fn messages(
        &self,
        raw: &[String],
        emotes: &dyn Emotes,
        own: impl Fn(&str) -> bool,
        skip: impl Fn(&Sender) -> bool,
    ) -> Vec<(Arc<ChatMessage>, Vec<String>)> {
        let (mut found, mut routes) = (Vec::new(), Vec::new());
        let (mut scratch, mut colors) = (String::new(), Colors::default());
        for line in raw {
            if let Some((color, to)) = self.routes(line, &mut scratch) {
                if let Some((m, _)) = mention_of(line, color, &mut colors, emotes, &own, &skip) {
                    found.push(m);
                    routes.push(to);
                }
            } else if !found.is_empty() && mentions::peek(line).is_none() {
                let mut ctx = Ctx::new(None, &mut colors, super::now_ms());
                match Line::parse(line).and_then(|l| build::build(&l, &mut ctx)) {
                    Some(Incoming::Delete { id }) => cyex_chat::old_deleted(&id, found.iter_mut()),
                    Some(Incoming::ClearUser { user_id, secs, .. }) => {
                        cyex_chat::old_cleared(&user_id, secs, found.iter_mut());
                    }
                    _ => {}
                }
            }
        }
        found.into_iter().map(Arc::new).zip(routes).collect()
    }
}

/// V117-16 A chat's own highlight pinged this message: its global copy (shown all the same)
/// doesn't ping again.
pub fn chat_pinged(app: &AppHandle, id: &str) {
    let Some(global) = app.try_state::<Global>() else { return };
    let shared = &global.shared;
    if shared.active.load(Ordering::Acquire) {
        shared.overlap.lock().unwrap_or_else(|p| p.into_inner()).chat_pinged(id, Instant::now());
    }
}

pub fn status(app: &AppHandle) -> GlobalStatus {
    app.try_state::<Global>()
        .map(|g| g.lock().status)
        .unwrap_or_default()
}

/// After the mentions changed: a new list, and the connection opened or closed.
pub fn sync(app: &AppHandle) {
    let Some(global) = app.try_state::<Global>() else {
        return;
    };
    let h: Highlights = app.state::<Settings>().read(Partition::Highlights);
    if name_row(app, &global, &h) {
        return; // saved: the change syncs again
    }
    let set = MentionSet::new(&h.global_rules());
    *global.shared.dest.lock().unwrap_or_else(|p| p.into_inner()) = destination(&h);
    // Patterns that don't compile find nothing, so they don't keep it connected either.
    let active = !set.is_empty();
    *global.shared.set.lock().unwrap_or_else(|p| p.into_inner()) = Arc::new(set);
    global.shared.generation.fetch_add(1, Ordering::Release);
    global.shared.active.store(active, Ordering::Release);
    // V111-12 Role channels are read while there is something to find.
    super::role_reads::sync(app, active);
    let mut inner = global.lock();
    match (active, inner.stop.is_some()) {
        (true, false) => {
            let (tx, rx) = watch::channel(false);
            inner.stop = Some(tx);
            inner.run += 1;
            let run = inner.run;
            drop(inner);
            start(app.clone(), global.shared.clone(), rx, run);
        }
        (false, true) => {
            if let Some(stop) = inner.stop.take() {
                let _ = stop.send(true);
            }
            inner.run += 1;
            let run = inner.run;
            drop(inner);
            set_status(app, run, GlobalStatus::Off);
        }
        _ => {}
    }
}

/// V108-GM Switched on (or an older file, once): the default account's name becomes a row
/// of the list, which people can see and remove. True when that was saved.
fn name_row(app: &AppHandle, global: &Global, h: &Highlights) -> bool {
    let turned_on = {
        let mut inner = global.lock();
        let was = inner.was_on.replace(h.global);
        h.global && was == Some(false)
    };
    if !h.global || (h.global_named && !turned_on) {
        return false;
    }
    let accounts = crate::auth::accounts(app);
    // Nobody signed in yet: the next account change tries again.
    let Some(login) = accounts.default_account().map(|a| a.login.clone()) else { return false };
    // Only a real save syncs again: switched back on with the row still there, nothing is.
    let mut saved = false;
    let ok = app
        .state::<Settings>()
        .update::<Highlights>(app, Partition::Highlights, |h| {
            let added = h.add_global_name(&login);
            let named = !std::mem::replace(&mut h.global_named, true);
            saved = added || named;
            saved
        })
        .is_ok();
    ok && saved
}

/// V108-GM The tab when it's on, else the feed picked for them (none: rows' own feeds only).
fn destination(h: &Highlights) -> Option<Arc<str>> {
    if h.global_tab {
        Some(TAB_FEED.into())
    } else {
        Some(h.global_feed.trim()).filter(|f| !f.is_empty()).map(Arc::from)
    }
}

/// A row's "Mentions" choice becomes `dest`; feeds of its own stay.
fn place(routes: Vec<String>, dest: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in routes {
        let r = if r.trim().eq_ignore_ascii_case(mentions::FEED) {
            match dest {
                Some(d) => d.to_owned(),
                None => continue,
            }
        } else {
            r
        };
        if !out.iter().any(|x| x.trim().eq_ignore_ascii_case(r.trim())) {
            out.push(r);
        }
    }
    out
}

fn set_status(app: &AppHandle, run: u64, status: GlobalStatus) {
    let Some(global) = app.try_state::<Global>() else {
        return;
    };
    {
        let mut inner = global.lock();
        if inner.run != run || inner.status == status {
            return;
        }
        inner.status = status;
    }
    let _ = app.emit(EVENT, status);
}

fn start(app: AppHandle, shared: Arc<Shared>, stop: watch::Receiver<bool>, run: u64) {
    let mut reader = Reader::new(app.clone());
    tauri::async_runtime::spawn(async move {
        firehose::run(
            firehose::URL,
            stop,
            |line| reader.line(&shared, line),
            |s| {
                let status = match s {
                    Status::Connecting => GlobalStatus::Connecting,
                    Status::Connected => GlobalStatus::Connected,
                    Status::Offline(secs) => GlobalStatus::Offline {
                        retry_secs: u32::try_from(secs).unwrap_or(u32::MAX),
                    },
                };
                set_status(&app, run, status);
            },
        )
        .await;
    });
}

/// V107-H16 What a line's matches ask for: the first match's color, every match's alerts
/// and tabs (`show` the Mentions tab, `route` a custom feed). None: no match, or one that
/// goes nowhere and pings nothing, so the line isn't parsed.
fn outcome(set: &MentionSet, text: &str, scratch: &mut String) -> Option<(String, Outcome)> {
    let mut out = Outcome::default();
    let mut color: Option<&str> = None;
    set.each_match(text, scratch, |r| {
        color.get_or_insert(r.alert.color.as_str());
        out.add(&r.alert);
    });
    let color = color?.to_owned();
    (!out.routes.is_empty() || out.pings()).then_some((color, out))
}

/// A matched line as a message, marked as a mention in `color`, with its channel's id
/// (`room-id`) when the line has one. None: not a chat message, your own (`own` sender id),
/// or from someone it isn't for (`skip`: ignored highlights, hidden or blocked people).
/// V118-93 `emotes`: those of its channel, as far as they are here; the rest comes after
/// (`feed_looks`).
fn mention_of(
    raw: &str,
    color: String,
    colors: &mut Colors,
    emotes: &dyn Emotes,
    own: impl Fn(&str) -> bool,
    skip: impl Fn(&Sender) -> bool,
) -> Option<(ChatMessage, Option<String>)> {
    let line = Line::parse(raw)?;
    let room = line.tag_nonempty("room-id").map(str::to_owned);
    let mut ctx = Ctx { emotes, ..Ctx::new(None, colors, super::now_ms()) };
    let Some(Incoming::Message(mut m)) = build::build(&line, &mut ctx) else {
        return None;
    };
    // Your own messages aren't mentions of you.
    if m.sender_id().is_some_and(&own) {
        return None;
    }
    // V107-Mq Ignored highlights, V118-31 hidden and blocked people hold here too.
    if m.sender.as_ref().is_some_and(|s| skip(s)) {
        return None;
    }
    m.set(Flag::Mention);
    m.meta.highlight = Some(Box::new(Highlight {
        kind: HighlightKind::Mention,
        color: (!color.is_empty()).then_some(color),
        words: None,
    }));
    Some((m, room))
}

/// V118-30, V118-31 Whose lines are no global mention: people with ignored highlights, hidden for
/// you (everywhere or in `channel`) or blocked on Twitch. `role`: ours there, when known.
fn skips(rules: &Rules, s: &Sender, channel: &str, role: impl FnOnce() -> Option<ModRole>) -> bool {
    rules.never(s) || rules.hides_person(&s.id, channel, role)
}

/// V117-16 Where a match goes and whether it may ping. The row's tab choice lands in `dest`
/// (V108-GM) whatever channel the line came from, a tabbed one too (V116-11 left those out),
/// and whether the chat's own Mentions has it or not (V114-44 left those out). It pings
/// unless the chat's own highlight pinged this message already.
fn settle(routes: Vec<String>, dest: Option<&str>, overlap: &mut Overlap, id: &str, now: Instant) -> (Vec<String>, bool) {
    (place(routes, dest), overlap.may_ping(id, now))
}

/// What a reader keeps between lines: one for the firehose, one for chat lines.
struct Reader {
    app: AppHandle,
    set: Arc<MentionSet>,
    dest: Option<Arc<str>>,
    generation: u64,
    scratch: String,
    colors: Colors,
    second: Instant,
    in_second: u32,
}

impl Reader {
    fn new(app: AppHandle) -> Self {
        Self {
            app,
            set: Arc::default(),
            dest: None,
            generation: u64::MAX,
            scratch: String::new(),
            colors: Colors::default(),
            second: Instant::now(),
            in_second: 0,
        }
    }

    /// Runs for every line: no allocation unless something matches.
    fn line(&mut self, shared: &Shared, raw: &str) {
        let generation = shared.generation.load(Ordering::Acquire);
        if generation != self.generation {
            self.set = shared.set.lock().unwrap_or_else(|p| p.into_inner()).clone();
            self.dest = shared.dest.lock().unwrap_or_else(|p| p.into_inner()).clone();
            self.generation = generation;
        }
        let Some(peek) = mentions::peek(raw) else { return };
        let Some((color, out)) = outcome(&self.set, peek.text, &mut self.scratch) else {
            return;
        };
        if !self.room_for_one_more() {
            return;
        }
        self.matched(shared, raw, peek.channel, color, out);
    }

    fn room_for_one_more(&mut self) -> bool {
        if self.second.elapsed() >= Duration::from_secs(1) {
            self.second = Instant::now();
            self.in_second = 0;
        }
        self.in_second += 1;
        self.in_second <= MAX_PER_SECOND
    }

    fn matched(&mut self, shared: &Shared, raw: &str, channel: &str, color: String, mut out: Outcome) {
        let accounts = crate::auth::accounts(&self.app);
        let rules = super::rules::current(&self.app);
        let own = |id: &str| accounts.get(id).is_some();
        let drawn = crate::emotes::is_joined(&self.app, channel) || crate::emotes::guest::known(&self.app, channel);
        let emotes = crate::emotes::feed_room(&self.app, channel);
        let Some((m, room)) = mention_of(raw, color, &mut self.colors, &emotes, own, |s| skips(&rules, s, channel, || super::roles::best(&self.app, channel))) else {
            return;
        };
        // V111-12 The first copy of a message counts: the firehose's, an open chat's or a role read's.
        if !shared.gate.lock().unwrap_or_else(|p| p.into_inner()).first(&m.id, Instant::now()) {
            return;
        }
        let m = Arc::new(m);
        // V107-H16 V108-GM The global tab (or its feed) when the row asks for it, plus any feed of its own.
        // V117-16 Tabbed channel or not, in Mentions too or not; one ping per message.
        let (routes, may_ping) = {
            let mut lap = shared.overlap.lock().unwrap_or_else(|p| p.into_inner());
            settle(std::mem::take(&mut out.routes), self.dest.as_deref(), &mut lap, &m.id, Instant::now())
        };
        out.routes = routes;
        super::feeds::route_global(&self.app, channel, &m, &out.routes);
        let routed = !out.routes.is_empty();
        // C27 Silent chats stay silent here too; pings come at most every few seconds.
        // V117-04 A row going only to a feed without a tab pings nothing.
        if may_ping
            && out.pings()
            && !rules.muted(channel)
            && super::ping::visible(&self.app, channel, room.as_deref(), &out.routes)
            && shared.gate.lock().unwrap_or_else(|p| p.into_inner()).alert(Instant::now())
        {
            out.routes.clear();
            // V111-12 A chat that is open pops up as that chat; any other as its #channel window.
            let global = !super::is_open(&self.app, channel);
            super::mention::notify(&self.app, channel, &m, &out, global);
        }
        // V118-93 Last, so nothing above waits for it.
        if routed {
            super::feed_looks::want(&self.app, channel, room.as_deref(), &m, drawn);
        }
    }
}

#[cfg(test)]
mod tests {
    use cyex_chat::tokenize::NoEmotes;
    use cyex_settings::schema::{Alert, PhraseRule};

    use super::*;

    fn row(pattern: &str, show: bool, route: &str) -> PhraseRule {
        PhraseRule {
            pattern: pattern.into(),
            alert: Alert {
                show,
                route: route.into(),
                ..Alert::default()
            },
            ..PhraseRule::default()
        }
    }

    fn routes(rows: &[PhraseRule], text: &str) -> Option<Vec<String>> {
        let h = Highlights {
            global: true,
            global_list: rows.to_vec(),
            ..Highlights::default()
        };
        let set = MentionSet::new(&h.global_rules());
        outcome(&set, text, &mut String::new()).map(|(_, o)| o.routes)
    }

    // V107-H16 Mentions on, off, a custom feed, a feed plus a copy in Mentions.
    #[test]
    fn global_rows_route_where_they_ask() {
        assert_eq!(routes(&[row("deck", true, "")], "cyex deck").unwrap(), ["Mentions"]);
        assert_eq!(routes(&[row("deck", false, "Deck")], "cyex deck").unwrap(), ["Deck"]);
        assert_eq!(routes(&[row("deck", true, "Deck")], "cyex deck").unwrap(), ["Mentions", "Deck"]);
        assert_eq!(routes(&[row("deck", true, "")], "nothing here"), None);
    }

    #[test]
    fn a_row_going_nowhere_is_dropped_unless_it_pings() {
        assert_eq!(routes(&[row("deck", false, "")], "cyex deck"), None);
        let mut sound = row("deck", false, "");
        sound.alert.sound = true;
        assert_eq!(routes(&[sound], "cyex deck").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn two_rows_on_one_line_add_up_once() {
        let rows = [row("cyex", true, "Deck"), row("deck", true, "deck")];
        assert_eq!(routes(&rows, "cyex deck").unwrap(), ["Mentions", "Deck"]);
    }

    // V108-GM The row's tab choice lands in the global tab or the picked feed; own feeds stay.
    #[test]
    fn the_tab_choice_goes_where_global_mentions_go() {
        let r = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!(place(r(&["Mentions", "Deck"]), Some(TAB_FEED)), [TAB_FEED, "Deck"]);
        assert_eq!(place(r(&["Mentions", "Pings"]), Some("pings")), ["pings"]);
        assert_eq!(place(r(&["Mentions", "Deck"]), None), ["Deck"]);
        let mut h = Highlights { global_tab: false, ..Highlights::default() };
        assert_eq!(destination(&h), None);
        h.global_feed = " Pings ".into();
        assert_eq!(destination(&h).as_deref(), Some("Pings"));
        h.global_tab = true;
        assert_eq!(destination(&h).as_deref(), Some(TAB_FEED));
    }

    const LINE: &str = "@tmi-sent-ts=1792694804267;id=m1;room-id=1;user-id=2;display-name=Ann;badges=;color=;emotes= :ann!ann@ann.tmi.twitch.tv PRIVMSG #somechan :hey seryxx look";

    fn matched(raw: &str, own: &str, never: &str) -> Option<ChatMessage> {
        let set = MentionSet::new(&[row("seryxx", true, "")]);
        let peek = mentions::peek(raw)?;
        let (color, _) = outcome(&set, peek.text, &mut String::new())?;
        mention_of(raw, color, &mut Colors::default(), &NoEmotes, |id| id == own, |s| s.login == never).map(|(m, _)| m)
    }

    // V111-12 A chat line matches like a firehose line; your own and never-highlight senders don't.
    #[test]
    fn v111_12_chat_lines_match_but_not_your_own() {
        let m = matched(LINE, "9", "").unwrap();
        assert_eq!(m.id, "m1");
        assert!(m.has(Flag::Mention));
        assert!(matched(LINE, "2", "").is_none(), "own message");
        assert!(matched(LINE, "9", "ann").is_none(), "never highlight");
        assert!(matched(&LINE.replace("seryxx", "someone"), "9", "").is_none());
    }

    /// The work added for Global mentions while 200 chats of 200 lines load, one line in 40 a match.
    /// `--nocapture` prints it.
    #[test]
    fn v119_25_the_cost_of_history() {
        let rows = [row("seryxx", true, ""), row("cyex deck", true, "Deck"), row("sery", false, "Deck")];
        let set = MentionSet::new(&rows);
        let hits = Hits { set: &set, dest: Some(TAB_FEED) };
        let text = |i: usize| if i.is_multiple_of(40) { "hey seryxx look" } else { "just an ordinary line of chat KEKW about the game" };
        let chats: Vec<Vec<String>> = (0..200)
            .map(|c| {
                (0..200)
                    .map(|i| format!("@badge-info=subscriber/12;badges=subscriber/12;color=#B22222;display-name=Ann;emotes=;historical=1;id=c{c}-{i};room-id={c};tmi-sent-ts={i};user-id=2 :ann!a@a PRIVMSG #c{c} :{}", text(i)))
                    .collect()
            })
            .collect();
        let t = Instant::now();
        let found: usize = chats.iter().map(|raw| hits.messages(raw, &NoEmotes, |_| false, |_| false).len()).sum();
        eprintln!("V119-25 matching 200 x 200 history lines: {:?}", t.elapsed());
        assert_eq!(found, 1_000);
    }

    const HISTORY: [&str; 7] = [
        "@historical=1;id=h1;room-id=1;tmi-sent-ts=1000;user-id=2 :ann!a@a PRIVMSG #chan :hey seryxx",
        "@historical=1;id=h2;room-id=1;tmi-sent-ts=2000;user-id=3 :bob!b@b PRIVMSG #chan :nothing",
        "@historical=1;id=h3;room-id=1;tmi-sent-ts=3000;user-id=3 :bob!b@b PRIVMSG #chan :seryxx seryxx",
        "@historical=1;id=h4;room-id=1;tmi-sent-ts=4000;user-id=9 :me!m@m PRIVMSG #chan :I am seryxx",
        "@historical=1;target-user-id=3;ban-duration=60;tmi-sent-ts=5000 :tmi.twitch.tv CLEARCHAT #chan :bob",
        "@historical=1;id=h5;room-id=1;tmi-sent-ts=6000;user-id=3 :bob!b@b PRIVMSG #chan :sorry seryxx",
        "@historical=1;login=ann;target-msg-id=h1;tmi-sent-ts=7000 :tmi.twitch.tv CLEARMSG #chan :hey",
    ];

    /// Matched like live lines, own and hidden people's not, in the place global mentions go; deleted
    /// and timed-out ones say so.
    #[test]
    fn v119_25_history_has_global_mentions_too() {
        let raw: Vec<String> = HISTORY.iter().map(|l| (*l).to_owned()).collect();
        let set = MentionSet::new(&[row("seryxx", true, "Deck")]);
        let hits = Hits { set: &set, dest: Some(TAB_FEED) };
        let got = |skip: &str| -> Vec<(String, bool)> {
            let found = hits.messages(&raw, &NoEmotes, |id| id == "9", |s| s.id == skip);
            assert!(found.iter().all(|(m, r)| m.has(Flag::Mention) && *r == [TAB_FEED, "Deck"]));
            found.iter().map(|(m, _)| (m.id.clone(), m.has(Flag::Deleted))).collect()
        };
        assert_eq!(got(""), [("h1".into(), true), ("h3".into(), true), ("h5".into(), false)]);
        assert_eq!(got("3"), [("h1".into(), true)], "someone hidden");
        let nowhere = MentionSet::new(&[row("seryxx", true, "")]);
        assert!(Hits { set: &nowhere, dest: None }.messages(&raw, &NoEmotes, |_| false, |_| false).is_empty());
    }

    // V118-30, V118-31 Not from people whose highlights are ignored, who are hidden (everywhere or
    // in that channel) or blocked on Twitch; "Still show them" counts where our role is known.
    #[test]
    fn v118_31_ignored_hidden_and_blocked_people_are_no_global_mentions() {
        use cyex_settings::schema::{Blocked, BlockedShow, HiddenUser};
        let lands = |h: &Highlights, blocked: bool, role: Option<ModRole>| {
            let mut rules = Rules::new(h);
            if blocked {
                rules.set_blocked(["2".to_owned()].into());
            }
            let skip = |s: &Sender| skips(&rules, s, "somechan", || role);
            mention_of(LINE, String::new(), &mut Colors::default(), &NoEmotes, |_| false, skip).is_some()
        };
        let h = Highlights::default;
        assert!(lands(&h(), false, None));
        assert!(!lands(&Highlights { never: vec!["ann".into()], ..h() }, false, None), "by name");
        let renamed = Highlights { never: vec!["old".into()], never_ids: [("old".into(), "2".into())].into(), ..h() };
        assert!(!lands(&renamed, false, None), "by id");
        let hide = |c: &str| Highlights {
            hidden_users: vec![HiddenUser { id: "2".into(), login: "ann".into(), channel: c.into() }],
            ..h()
        };
        assert!(!lands(&hide(""), false, None));
        assert!(!lands(&hide("somechan"), false, None));
        assert!(lands(&hide("other"), false, None));
        let show = |enabled, show| Highlights { blocked: Blocked { enabled, show }, ..h() };
        assert!(!lands(&show(true, BlockedShow::Never), true, Some(ModRole::Broadcaster)));
        assert!(lands(&show(false, BlockedShow::Never), true, None), "the switch is off");
        assert!(!lands(&show(true, BlockedShow::Moderator), true, None), "role not known: hidden");
        assert!(lands(&show(true, BlockedShow::Moderator), true, Some(ModRole::Moderator)));
    }

    // V117-16 The owner's rule (replaces V116-11's test, where a tabbed channel's match was left
    // out of Global mentions, and V114-44's, where Mentions having it left it out): the V116-11
    // case, a global word in a tabbed channel whose own highlight also matched (Mentions). It
    // lands in Global mentions and its own feed, and plays once whichever path comes first.
    #[test]
    fn v117_16_a_tabbed_match_shows_in_both_places_and_pings_once() {
        let rows = [row("cyex", true, ""), row("satorino", true, "Deck")];
        let text = "I just have 7tv satorino and cyex";
        let t = Instant::now();
        // `played`: mention::notify's one sound per message id.
        let chat = |o: &mut Overlap, played: &mut VecDeque<(String, Instant)>| {
            let fresh = super::super::mention::remember(played, "m1", t);
            o.chat_pinged("m1", t);
            u8::from(fresh)
        };
        let global = |o: &mut Overlap, played: &mut VecDeque<(String, Instant)>| {
            let (r, may_ping) = settle(routes(&rows, text).unwrap(), Some(TAB_FEED), o, "m1", t);
            assert_eq!(r, [TAB_FEED, "Deck"], "Global mentions has it, tabbed or not");
            u8::from(may_ping && super::super::mention::remember(played, "m1", t))
        };
        for chat_first in [true, false] {
            let (mut o, mut played) = (Overlap::default(), VecDeque::new());
            let mut plays = 0;
            if chat_first {
                plays += chat(&mut o, &mut played);
            }
            plays += global(&mut o, &mut played);
            if !chat_first {
                plays += chat(&mut o, &mut played);
            }
            assert_eq!(plays, 1, "chat first: {chat_first}");
        }
        // Only the global list matched (no chat ping): it lands and pings.
        let (r, may_ping) = settle(routes(&rows, text).unwrap(), Some(TAB_FEED), &mut Overlap::default(), "m2", t);
        assert_eq!((r.len(), may_ping), (2, true));
    }

    // V118-93 What is known of its channel's emotes is in the line from the start.
    #[test]
    fn v118_93_a_match_has_the_emotes_known_when_it_comes() {
        use cyex_chat::model::{Fragment, Provider};
        use cyex_emotes::{Emote, EmoteSet, Lookup, RoomEmotes, Scope};
        let set = EmoteSet::new("s", Provider::Ffz, Scope::Channel, vec![Emote::new(Provider::Ffz, "9", "look")]);
        let emotes = RoomEmotes { lookup: Arc::new(Lookup::build([&set])), ..RoomEmotes::default() };
        let build = |e: &dyn Emotes| mention_of(LINE, String::new(), &mut Colors::default(), e, |_| false, |_| false).unwrap().0;
        let has = |m: &ChatMessage| m.body.iter().any(|f| matches!(f, Fragment::Emote { provider: Provider::Ffz, .. }));
        assert!(has(&build(&emotes)));
        assert!(!has(&build(&NoEmotes)));
    }

    // V116-11 The channel's id comes along for the open-chat check (V117-04 pings; a renamed channel keeps it).
    #[test]
    fn v116_11_a_match_knows_its_channel_id() {
        let set = MentionSet::new(&[row("seryxx", true, "")]);
        let (color, _) = outcome(&set, mentions::peek(LINE).unwrap().text, &mut String::new()).unwrap();
        let (_, room) = mention_of(LINE, color.clone(), &mut Colors::default(), &NoEmotes, |_| false, |_| false).unwrap();
        assert_eq!(room.as_deref(), Some("1"));
        let bare = LINE.replace("room-id=1;", "");
        let (_, room) = mention_of(&bare, color, &mut Colors::default(), &NoEmotes, |_| false, |_| false).unwrap();
        assert_eq!(room, None);
    }

    // V111-12 The open chat's copy comes first; the firehose's copy of the same id is dropped.
    #[test]
    fn v111_12_the_later_copy_of_a_message_is_dropped() {
        let (mut gate, t) = (Gate::default(), Instant::now());
        assert!(gate.first("m1", t), "chat");
        assert!(!gate.first("m1", t + Duration::from_millis(900)), "firehose");
        assert!(gate.first("m2", t + Duration::from_secs(1)));
    }

    // V111-12 One alert gap for every path: a chat ping right after a firehose ping stays quiet.
    #[test]
    fn v111_12_one_alert_gap_for_every_path() {
        let (mut gate, t) = (Gate::default(), Instant::now());
        assert!(gate.alert(t), "firehose");
        assert!(!gate.alert(t + Duration::from_secs(1)), "chat, within the gap");
        assert!(gate.alert(t + ALERT_GAP), "after the gap");
    }
}
