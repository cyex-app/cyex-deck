//! Chat (1.8, 1.9) wired to Tauri. One IRC session per identity (an account or
//! anonymous), one room per channel and identity, and views that stream a room's events
//! to a window in 50 ms batches. Tabs keep their rooms joined while no view shows them
//! (1.10); closed rooms stay parked (V108-C01, `park`). Parsing and room logic live in
//! `cyex_chat`.

pub mod badge_refresh;
pub mod blocks;
pub mod catalog;
pub mod channels;
mod colorcycle;
pub mod cheer;
#[cfg(feature = "mocks")]
pub mod chat_mock;
#[cfg(feature = "mocks")]
mod mods_mock;
mod creds;
pub mod feed_looks;
pub mod feed_reply;
pub mod feeds;
mod flush;
pub mod global;
#[cfg(feature = "mocks")]
pub mod hype_mock;
pub mod hype_unlock;
pub mod hypetrain;
pub mod identity;
pub mod link_preview;
pub mod live;
pub mod low_trust;
mod alive;
mod mention;
pub mod missed;
mod overlap;
pub mod moments;
mod park;
pub mod peek;
// V117-04 Pings only for lines the user can find.
mod ping;
pub mod points;
pub mod points_history;
pub mod powerups;
pub mod raid;
#[cfg(feature = "mocks")]
pub mod raid_mock;
pub mod record;
mod refill;
mod role_reads;
pub mod roles;
pub mod standing;
pub mod rules;
pub mod run;
pub mod search;
mod pace;
mod send;
pub mod shared;
pub mod known;
mod session;
pub mod shown;
mod tabbed;
pub mod translate;
pub mod typed;
pub mod usercard;
pub mod unread;
pub mod votes;
mod writer;

use writer::Writer;

pub use send::{retry, send_to, send_to_until};
pub use session::retry_refused;

use unread::{News, Unread};

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use cyex_chat::build::Me;
use cyex_chat::filter::Filter;
use cyex_chat::irc::{Client, Window};
use cyex_chat::model::{ChatMessage, ConnStatus, Gone, NoticeKind, NoticeUser, RoomEvent};
use cyex_chat::{Room, RoomSnapshot};
use cyex_settings::Partition;
use cyex_settings::schema::Chat as ChatSettings;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};
use tokio::sync::Notify;
use ts_rs::TS;

use crate::settings::Settings;

/// Who reads a room: a signed-in account (by user id) or nobody.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Identity {
    Anon,
    Account(String),
}

pub type RoomKey = (Identity, String);
type View = Channel<Vec<RoomEvent>>;

pub struct Chat {
    inner: Mutex<Inner>,
    /// Wakes the flush task when a room has events waiting.
    wake: Arc<Notify>,
    /// C19 How long views hold messages back, in ms.
    delay_ms: AtomicI64,
    /// V101-02 Messages each chat keeps; a view gets as many when it opens.
    scrollback: AtomicUsize,
    /// C37 V108-C02 Joins as lines.
    joins: AtomicBool,
    /// C37 V108-C02 Leaves as lines.
    parts: AtomicBool,
    /// V110-M28 `chat.readWhileBanned`: a chat Twitch keeps from a banned account is read
    /// through the anonymous connection.
    read_banned: AtomicBool,
    /// V107-R16 Joined channels, their ids and generations.
    pub channels: channels::Registry<AppHandle>,
}

#[derive(Default)]
struct Inner {
    sessions: HashMap<Identity, Session>,
    rooms: HashMap<RoomKey, Entry>,
    /// View id → its room and the window showing it.
    views: HashMap<u32, (RoomKey, String)>,
    /// V103-22 Views that are a mod view's or the stream manager's own chat: they follow the
    /// regular chats (`shown`) and don't count as one.
    follows: HashSet<u32>,
    next_view: u32,
    /// Rooms the tabs keep joined even when no view shows them.
    held: HashSet<RoomKey>,
    /// V118-21 The chats the miner sits in, as the mining account. Only joined: without a room of
    /// their own they aren't open to anything here, and their lines go nowhere (`session::line`).
    miner: HashSet<RoomKey>,
    /// V108-C01 Rooms left while the app runs, kept to show again.
    parked: park::Lot,
    /// V108-C01 Counts every join of a room, so a load from an earlier one is dropped.
    next_epoch: u64,
}

struct Session {
    /// The reader: joins every channel and gets every line.
    client: Client,
    /// V105-06 Sends for an account go out here, so the reading connection gets our lines back
    /// from Twitch with every tag. `None` for anonymous reading.
    writer: Option<Arc<Writer>>,
    /// Messages sent in the last 30 s (20, or 100 where we're mod or VIP).
    sends: Window,
}


/// A view and the filters it shows messages through (F3).
struct Sink {
    id: u32,
    view: View,
    filters: Vec<Arc<Filter>>,
    /// V115-P8 Batches kept back while the open's older lines go out (after the lock), so none
    /// reaches the view before them. `None`: sent as they come.
    held: Option<Vec<RoomEvent>>,
    /// V116-01 Its tab is out of sight (asleep, V114-M52, or playing out of sight, V102-15): the
    /// view stays drawn and fed, but nobody sees it, so the room still collects news (U9).
    away: bool,
}

struct Entry {
    room: Room,
    views: Vec<Sink>,
    outbox: Vec<RoomEvent>,
    /// C19 Messages held back until their time, oldest first.
    delayed: VecDeque<(i64, RoomEvent)>,
    /// C21 Last text we sent here, to dodge Twitch's duplicate check.
    last_sent: Option<pace::LastSent>,
    /// V108-C15 When this room's next send may go out.
    pacer: pace::Pacer,
    /// U9 News since a view last showed it.
    unread: News,
    /// V105-05 When our JOIN for this room last went out (ms), to time Twitch's answer.
    join_sent: Option<i64>,
    /// V109-F80 Its unanswered JOIN was sent once more.
    join_retried: bool,
    /// V108-C01 When a view last showed it (ms): the line budget shrinks the oldest first.
    last_shown: i64,
    /// V107-M1 Its first history is in (or failed): a refill won't race it.
    loaded: bool,
    /// V108-C01 Its first history came in, kept when it's parked.
    history: bool,
    /// V108-C01 Which join this is (`Inner::next_epoch`).
    epoch: u64,
    /// V110-M28 Banned here and read through the anonymous connection meanwhile: its lines
    /// are routed into this room (`session::mirror`).
    mirror: bool,
    /// V111-40 Banned while in: IRC still says joined, but the anonymous read starts now,
    /// not after the rejoin's answer. Ends with the account's JOIN echo.
    ban_hold: bool,
    /// V111-08 F5 asked for a real rejoin: its answer says "Chat reloaded." (or that it failed).
    reload: bool,
    /// V111-08 When the app last forced a rejoin here (ms), so it doesn't keep doing it.
    forced_at: i64,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChatOpened {
    pub view: u32,
    /// The account reading this chat, `None` when anonymous.
    pub account: Option<String>,
    pub snapshot: RoomSnapshot,
    /// V114-M33 Older lines that follow as one `History` event on this view, 0 when none: a
    /// jump to a line older than the snapshot waits for them.
    pub older_pending: u32,
}

#[cfg(test)]
impl Entry {
    /// A room no view shows, last shown at `last_shown`.
    fn hidden(room: Room, last_shown: i64) -> Self {
        Entry {
            room,
            views: Vec::new(),
            outbox: Vec::new(),
            delayed: VecDeque::new(),
            last_sent: None,
            pacer: pace::Pacer::default(),
            unread: News::default(),
            join_sent: None,
            join_retried: false,
            last_shown,
            loaded: true,
            history: true,
            epoch: 0,
            mirror: false,
            ban_hold: false,
            reload: false,
            forced_at: 0,
        }
    }
}

impl Entry {
    /// V116-01 Some view shows the room on screen. A view whose tab sleeps doesn't (U9).
    fn on_screen(&self) -> bool {
        self.views.iter().any(|s| !s.away)
    }

    /// A view joins the room. True when the room had news this view now shows (the tab's mark
    /// goes). V118-52 One that starts out of sight (a usercard's) shows nothing.
    fn attach(&mut self, sink: Sink) -> bool {
        let shows = !sink.away;
        self.views.push(sink);
        shows && std::mem::take(&mut self.unread).level != Unread::Seen
    }

    /// U9 What `events` add to the room's news while nobody sees it. `Some(news so far)` when the
    /// tab's mark changes (lit more, one more mention, a newer rule colour), for `unread::emit`.
    fn note_news(&mut self, events: &[RoomEvent]) -> Option<News> {
        if self.on_screen() {
            return None;
        }
        let news = unread::news(events);
        // V107-Mr Each new mention also counts, so the tab's number follows.
        // V108-N11 A newer rule colour repaints a mark that is already lit.
        let lit = news.level > self.unread.level || news.mentions > 0 || news.color.is_some();
        lit.then(|| {
            self.unread = self.unread.add(news);
            self.unread
        })
    }

    /// V116-01 A view went out of sight or came back. True when the room had news that the view
    /// coming back has now shown (the tab's mark goes).
    fn set_away(&mut self, view: u32, away: bool) -> bool {
        let Some(sink) = self.views.iter_mut().find(|s| s.id == view) else { return false };
        sink.away = away;
        !away && std::mem::take(&mut self.unread).level != Unread::Seen
    }
}

pub fn init(app: &AppHandle) {
    let wake = Arc::new(Notify::new());
    app.manage(Chat {
        inner: Mutex::default(),
        wake: wake.clone(),
        delay_ms: AtomicI64::new(0),
        scrollback: AtomicUsize::new(cyex_chat::BUFFER),
        joins: AtomicBool::new(false),
        parts: AtomicBool::new(false),
        read_banned: AtomicBool::new(true),
        channels: channels::Registry::default(),
    });
    app.state::<Chat>().channels.hook(crate::emotes::on_channel);
    // V111-17 A channel id found after our role came: the mod feeds start then.
    app.state::<Chat>().channels.hook(crate::moderation::feeds::on_channel);
    on_settings(app);
    shown::init(app);
    park::init(app);
    alive::init(app);
    search::init(app);
    flush::spawn(app.clone(), wake);
    catalog::init(app);
    live::init(app);
    feeds::init(app);
    missed::init(app);
    feed_looks::init(app);
    rules::init(app);
    global::init(app);
    run::init(app);
    powerups::init(app);
    record::init(app);
    translate::init(app);
    votes::init(app);
    roles::init(app);
    shared::init(app);
}

impl Inner {
    /// V118-21 Joined for the miner alone: no tab, no view, no room.
    fn sits(&self, key: &RoomKey) -> bool {
        self.miner.contains(key) && !self.rooms.contains_key(key)
    }

    /// V118-21 The miner's chats are `next` from now on: (to join, to part). A chat with a room is
    /// its room's to join and leave.
    fn sit_in(&mut self, next: HashSet<RoomKey>) -> (Vec<RoomKey>, Vec<RoomKey>) {
        let old = std::mem::replace(&mut self.miner, next);
        let lone = |k: &&RoomKey| !self.rooms.contains_key(*k);
        (
            self.miner.difference(&old).filter(lone).cloned().collect(),
            old.difference(&self.miner).filter(lone).cloned().collect(),
        )
    }

    /// Something reads through `identity`'s connection. V110-F53 The anonymous one also stays while
    /// a banned chat is read through it, V118-21 an account's while the miner sits in a chat with it.
    fn uses(&self, identity: &Identity) -> bool {
        if matches!(identity, Identity::Anon) {
            return !session::anon_idle(self);
        }
        self.rooms.keys().chain(&self.miner).any(|(i, _)| i == identity)
    }
}

impl Chat {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The room a view shows.
    pub fn view_key(&self, view: u32) -> Option<RoomKey> {
        self.lock().views.get(&view).map(|v| v.0.clone())
    }
}

use cyex_core::login::is_login as valid_login;

fn identity_for(app: &AppHandle, account: Option<&str>) -> (Identity, Option<Me>) {
    let accounts = crate::auth::accounts(app);
    match account.and_then(|id| accounts.get(id)) {
        Some(a) => (
            Identity::Account(a.user_id.clone()),
            Some(Me::new(&a.user_id, &a.login, &a.display_name)),
        ),
        None => (Identity::Anon, None),
    }
}

/// C37 V108-C02 Connections ask Twitch for joins and leaves while either kind is on.
fn membership(chat: &Chat) -> bool {
    chat.joins.load(Ordering::Relaxed) || chat.parts.load(Ordering::Relaxed)
}

/// C37 V108-C02 Whether a JOIN or PART from `channel` becomes a line: its kind is on and the
/// channel has under 1.000 viewers (`tabs::live::crowded`). Other commands always pass.
fn presence_shown(app: &AppHandle, chat: &Chat, command: &str, channel: &str) -> bool {
    let on = match command {
        "JOIN" => chat.joins.load(Ordering::Relaxed),
        "PART" => chat.parts.load(Ordering::Relaxed),
        _ => return true,
    };
    on && !crate::tabs::live::crowded(app, channel)
}

/// After chat or highlight settings changed.
pub fn on_settings(app: &AppHandle) {
    let Some(chat) = app.try_state::<Chat>() else { return };
    let c = app.state::<Settings>().read::<ChatSettings>(Partition::Chat);
    chat.delay_ms.store(i64::from(c.delay_tenths) * 100, Ordering::Relaxed);
    translate::on_settings(app, &c.translate_chats);
    // C37 Connections ask for them when they log in, V108-C02 for either kind. Asked on an
    // open connection, Twitch sent nothing for the chats already joined (V104-04), so open
    // ones log in again. Turning both off keeps the connection: lines are dropped instead.
    let was = membership(&chat);
    chat.joins.store(c.joins, Ordering::Relaxed);
    chat.parts.store(c.parts, Ordering::Relaxed);
    if !was && membership(&chat) {
        for s in chat.lock().sessions.values() {
            s.client.reconnect();
        }
    }
    if chat.read_banned.swap(c.read_while_banned, Ordering::Relaxed) != c.read_while_banned {
        session::resync_mirrors(app);
    }
    let keep = c.scrollback as usize;
    if chat.scrollback.swap(keep, Ordering::Relaxed) != keep {
        for entry in chat.lock().rooms.values_mut() {
            entry.room.set_keep(keep);
        }
    }
    if app.try_state::<rules::RuleState>().is_some() {
        rules::rebuild(app);
    }
}

/// F3 The filters with these ids, ready. Ones that don't read are left out.
fn filters(app: &AppHandle, ids: &[String]) -> Vec<Arc<Filter>> {
    if ids.is_empty() {
        return Vec::new();
    }
    let defs = app.state::<Settings>().read::<cyex_settings::schema::Highlights>(Partition::Highlights).filters;
    defs.iter()
        .filter(|d| ids.contains(&d.id))
        .filter_map(|d| Filter::parse(&d.expr).ok().map(Arc::new))
        .collect()
}

/// Whether a view with these filters shows a message.
fn passes(filters: &[Arc<Filter>], m: &ChatMessage, channel: &str, live: bool) -> bool {
    filters.is_empty() || {
        let facts = cyex_chat::filter::Facts { msg: m, channel, live };
        filters.iter().all(|f| f.matches(&facts))
    }
}

/// What kind of view `open` adds.
#[derive(Clone, Copy, Debug, Default)]
pub struct ViewKind {
    /// A view's own chat panel (V103-22), not a regular chat.
    pub follows: bool,
    /// V118-52 Starts out of sight: the room's news stays unseen.
    pub away: bool,
}

/// Opens a view on a channel's chat, joining it if it isn't joined yet. `filter_ids`
/// pick the F3 filters it shows messages through.
pub fn open(
    app: &AppHandle,
    window: &str,
    login: &str,
    account: Option<&str>,
    filter_ids: &[String],
    kind: ViewKind,
    view: View,
) -> Result<ChatOpened, String> {
    let login = login.trim().trim_start_matches('#').to_ascii_lowercase();
    if !valid_login(&login) {
        return Err("That isn’t a Twitch channel name.".into());
    }
    let (identity, me) = identity_for(app, account);
    let filters = filters(app, filter_ids);
    let live = !filters.is_empty() && crate::tabs::live::is_live(app, &login);
    let chat = app.state::<Chat>();
    let mut inner = chat.lock();
    let key = (identity.clone(), login.clone());
    let joined = ensure_room(app, &mut inner, &key, me);
    let fresh = joined.is_some_and(|j| !j.restored);
    inner.next_view += 1;
    let id = inner.next_view;
    inner.views.insert(id, (key.clone(), window.to_owned()));
    if kind.follows {
        inner.follows.insert(id);
    }
    let entry = inner.rooms.get_mut(&key).expect("inserted above");
    // V107-M1 Shown again after the budget shrank it: the kept lines now, older ones bit by bit.
    let refill = refill::on_open(fresh, entry.loaded, &entry.room);
    entry.room.set_background(false);
    entry.last_shown = now_ms();
    let lines = chat.scrollback.load(Ordering::Relaxed);
    let mut snapshot = entry.room.snapshot_tail(if filters.is_empty() { lines } else { entry.room.keep() });
    if !filters.is_empty() {
        snapshot.messages.retain(|m| passes(&filters, m, &login, live));
        let skip = snapshot.messages.len().saturating_sub(lines);
        snapshot.messages.drain(..skip);
    }
    // V114 The open carries the newest lines only; the older ones follow as history on this
    // view alone, drawn a piece per frame (historyDrip.ts), so a tab switch isn't one big parse.
    let older = split_open(&mut snapshot.messages, OPEN_TAIL);
    let early = (!older.is_empty()).then(|| view.clone());
    entry.attach(Sink {
        id,
        view,
        filters,
        held: early.is_some().then(Vec::new),
        away: kind.away,
    });
    // V107-R16 Polls and predictions follow the first view (`votes`).
    chat.channels.view_opened(app, &login, account_of(&identity));
    let opened = ChatOpened {
        view: id,
        account: match &identity {
            Identity::Account(id) => Some(id.clone()),
            Identity::Anon => None,
        },
        snapshot,
        older_pending: u32::try_from(older.len()).unwrap_or(u32::MAX),
    };
    drop(inner);
    // Before the answer: the view holds batches that come early and applies them after the snapshot.
    // V115-P8 After the lock (turning up to 700 lines into JSON held up every chat); the sink holds
    // the flusher's batches until then, so no history queued for the room can reach this view first
    // (the page takes the first history after an open for these older lines).
    if let Some(early) = early {
        let _ = early.send(vec![RoomEvent::History { messages: older }]);
        release(&chat, &key, id);
    }
    if kind.follows {
        shown::nudge(app);
    } else {
        shown::changed(app);
    }
    // V119-17 Each time a view shows the room, news or not: a tab that missed the last word is put right.
    if !kind.away {
        unread::tell(app, &key);
    }
    if refill {
        refill::start(app, key.clone());
    }
    if let Some(joined) = joined {
        after_join(app, key, joined);
    } else {
        // Pins are only checked for rooms on screen, so this one may be old.
        catalog::refresh_pin_now(app.clone(), key);
    }
    if let Some(a) = &opened.account {
        crate::emotes::refresh_own_look(app, a);
        crate::emotes::presence::touch(app, a, &login, crate::emotes::presence::Why::Opened, &[]);
    }
    Ok(opened)
}

/// V114 Lines a chat_open answer carries; the rest of the scrollback follows as one `History` event.
const OPEN_TAIL: usize = 300;

/// V114 Keeps the newest `tail` of `messages` and returns the older ones, oldest first.
fn split_open(messages: &mut Vec<Arc<ChatMessage>>, tail: usize) -> Vec<Arc<ChatMessage>> {
    let cut = messages.len().saturating_sub(tail);
    messages.drain(..cut).collect()
}

/// A room that was just joined.
#[derive(Clone, Copy)]
struct Joined {
    /// Its channel's join generation.
    generation: u64,
    /// V108-C01 It was parked.
    restored: bool,
    /// V108-C01 Its first history is still to load (a restored room may have it).
    wants_history: bool,
    /// V108-C01 Which join this is: loads for an earlier one are dropped.
    epoch: u64,
}

/// Joins a room unless it's joined already, bringing back a parked one (V108-C01).
fn ensure_room(app: &AppHandle, inner: &mut Inner, key: &RoomKey, me: Option<Me>) -> Option<Joined> {
    if inner.rooms.contains_key(key) {
        return None;
    }
    let (identity, login) = key;
    let now = now_ms();
    let parked = inner.parked.take(key);
    let restored = parked.is_some();
    // V108-C01 One closed before its history landed loads it now.
    let history = parked.as_ref().is_some_and(|p| p.history);
    let mut room = match parked {
        Some(mut p) => {
            p.room.resume(p.at, now);
            p.room.set_me(me);
            p.room
        }
        None => Room::new(login, me),
    };
    inner.next_epoch += 1;
    let epoch = inner.next_epoch;
    room.set_keep(app.state::<Chat>().scrollback.load(Ordering::Relaxed));
    room.set_rules(rules::current(app));
    rules::stream_into(app, &mut room);
    let channel_id = known_channel_id(app, inner, login);
    low_trust::seed(app, &mut room, channel_id.as_deref());
    room.set_hook(crate::plugins::line_hook(app));
    let sits = inner.miner.contains(key);
    let client = &session::ensure(app, inner, identity).client;
    if sits {
        // V118-21 The miner is in already: Twitch answers a JOIN only after a PART.
        client.part(login);
    }
    client.join(login);
    inner.rooms.insert(
        key.clone(),
        Entry {
            room,
            views: Vec::new(),
            outbox: Vec::new(),
            delayed: VecDeque::new(),
            last_sent: None,
            pacer: pace::Pacer::default(),
            unread: News::default(),
            join_sent: None,
            join_retried: false,
            last_shown: now,
            loaded: history,
            history,
            epoch,
            mirror: false,
            ban_hold: false,
            reload: false,
            forced_at: 0,
        },
    );
    Some(Joined {
        generation: app.state::<Chat>().channels.room_opened(login),
        restored,
        wants_history: !history,
        epoch,
    })
}

/// Work for a new room once the lock is released: counter, catalogs, history. A parked
/// room that came back has its history (unless it never landed); the gap fills once
/// it's joined.
fn after_join(app: &AppHandle, key: RoomKey, joined: Joined) {
    crate::connections::notify(app);
    roles::emit(app);
    roles::check_soon(app);
    let c = app.state::<Settings>().read::<ChatSettings>(Partition::Chat);
    let history = (c.history && joined.wants_history).then_some(c.history_lines);
    catalog::load_for_room(app.clone(), key, joined.generation, history, joined.epoch);
}

/// Leaves a room and parks it (V108-C01). Returns true if an account's join count changed.
fn leave(app: &AppHandle, inner: &mut Inner, key: &RoomKey) -> bool {
    let Some(entry) = inner.rooms.remove(key) else { return false };
    // V110-F12 A `/spam` there ends with the chat.
    run::room_left(key);
    if entry.unread.level != Unread::Seen {
        unread::emit(app, key, News::default());
    }
    let (identity, login) = key;
    // V118-21 The miner stays in its chats when the tab goes.
    if let Some(s) = inner.sessions.get(identity)
        && !inner.miner.contains(key)
    {
        // V110-M28 The anonymous connection keeps a channel a banned room still reads through.
        if !(matches!(identity, Identity::Anon) && session::mirrored_here(inner, login)) {
            s.client.part(login);
        }
    }
    if entry.mirror {
        session::release_anon(inner, login);
    }
    end_unused(inner, identity);
    // V107-R16 The last room of the channel fires `Gone` for every per-channel cache.
    app.state::<Chat>().channels.room_closed(app, login);
    park::park(inner, key.clone(), entry.room, entry.history);
    matches!(identity, Identity::Account(_))
}

/// Ends a connection nothing reads through any more.
fn end_unused(inner: &mut Inner, identity: &Identity) {
    if !inner.uses(identity) && let Some(s) = inner.sessions.remove(identity) {
        s.client.stop();
        if let Some(w) = &s.writer {
            w.client.stop();
        }
    }
}

/// V118-21 The chats the miner sits in, as (account, login): joined and nothing more, for bots that
/// reward people in chat. One a tab or a view has too is that room's; when it closes the miner stays.
pub fn sit_in(app: &AppHandle, wanted: &[(Option<String>, String)]) {
    let next: HashSet<RoomKey> = wanted
        .iter()
        .filter(|(_, login)| valid_login(login))
        .map(|(account, login)| (identity_for(app, account.as_deref()).0, login.clone()))
        // Signed out meanwhile: nobody gets rewarded for an anonymous reader.
        .filter(|(identity, _)| matches!(identity, Identity::Account(_)))
        .collect();
    let Some(chat) = app.try_state::<Chat>() else { return };
    let changed = {
        let mut inner = chat.lock();
        let (join, part) = inner.sit_in(next);
        for (identity, login) in &join {
            session::ensure(app, &mut inner, identity).client.join(login);
        }
        for (identity, login) in &part {
            if let Some(s) = inner.sessions.get(identity) {
                s.client.part(login);
            }
            end_unused(&mut inner, identity);
        }
        !join.is_empty() || !part.is_empty()
    };
    if changed {
        crate::connections::notify(app);
    }
}

/// V108-C01 An account signed out: its parked rooms go with it.
pub fn forget_account(app: &AppHandle, user_id: &str) {
    if let Some(chat) = app.try_state::<Chat>() {
        chat.lock().parked.forget(&Identity::Account(user_id.to_owned()));
    }
}

/// After a join's loads came back: whether the room is still open.
fn room_open(app: &AppHandle, key: &RoomKey) -> bool {
    app.try_state::<Chat>().is_some_and(|chat| chat.lock().rooms.contains_key(key))
}

/// V115-P8 The batches a view held while its older lines went out, now. Sent under the lock, so
/// no newer batch passes them (the flusher sends only after it lets go).
fn release(chat: &Chat, key: &RoomKey, view: u32) {
    let mut inner = chat.lock();
    let Some(sink) = inner.rooms.get_mut(key).and_then(|e| e.views.iter_mut().find(|s| s.id == view)) else {
        return;
    };
    if let Some(held) = sink.held.take()
        && !held.is_empty()
    {
        let _ = sink.view.send(held);
    }
}

/// V116-01 The page says a view's tab went out of sight (asleep or playing out of sight) or came
/// back. Out of sight, its room lights the tab again; back, the news counts as seen.
pub fn set_away(app: &AppHandle, view: u32, away: bool) {
    let chat = app.state::<Chat>();
    let mut inner = chat.lock();
    let Some((key, _)) = inner.views.get(&view).cloned() else { return };
    let Some(entry) = inner.rooms.get_mut(&key) else { return };
    entry.set_away(view, away);
    drop(inner);
    if !away {
        unread::tell(app, &key);
    }
}

/// Closes a view. A room no other view shows and no tab holds is left.
pub fn close(app: &AppHandle, view: u32) {
    let chat = app.state::<Chat>();
    let mut inner = chat.lock();
    let Some((key, _)) = inner.views.remove(&view) else { return };
    run::held::forget(view);
    if inner.follows.remove(&view) {
        shown::nudge(app);
    } else {
        shown::changed(app);
    }
    chat.channels.view_closed(app, &key.1);
    let held = inner.held.contains(&key);
    let Some(entry) = inner.rooms.get_mut(&key) else { return };
    entry.views.retain(|s| s.id != view);
    if !entry.views.is_empty() {
        return;
    }
    if held {
        // V108-C01 Hidden, it keeps everything until the line budget says otherwise.
        entry.last_shown = now_ms();
        return;
    }
    let counted = leave(app, &mut inner, &key);
    drop(inner);
    if counted {
        crate::connections::notify(app);
    }
    // A closed channel may end this account's mod feeds (1.46).
    crate::moderation::feeds::sync(app);
    roles::emit(app);
}

/// 1.10 The rooms the tabs want joined, as (account, login). Joins new ones and leaves
/// the ones no tab holds and no view shows anymore.
pub fn hold(app: &AppHandle, wanted: &[(Option<String>, String)]) {
    let mut keys: HashMap<RoomKey, Option<Me>> = HashMap::new();
    for (account, login) in wanted {
        if !valid_login(login) {
            continue;
        }
        let (identity, me) = identity_for(app, account.as_deref());
        keys.entry((identity, login.clone())).or_insert(me);
    }
    let Some(chat) = app.try_state::<Chat>() else { return };
    let mut inner = chat.lock();
    let old = std::mem::replace(&mut inner.held, keys.keys().cloned().collect());
    let mut counted = false;
    for key in old.iter().filter(|k| !keys.contains_key(*k)) {
        if inner.rooms.get(key).is_some_and(|e| e.views.is_empty()) {
            counted |= leave(app, &mut inner, key);
        }
    }
    let mut joined = Vec::new();
    for (key, me) in keys {
        if let Some(j) = ensure_room(app, &mut inner, &key, me) {
            joined.push((key, j));
        }
    }
    drop(inner);
    if counted && joined.is_empty() {
        crate::connections::notify(app);
    }
    for (key, j) in joined {
        after_join(app, key, j);
    }
    crate::moderation::feeds::sync(app);
    roles::emit(app);
}

/// Closes every view a window had, e.g. a popped-out chat that was closed.
pub fn close_window(app: &AppHandle, window: &str) {
    let Some(chat) = app.try_state::<Chat>() else { return };
    let views: Vec<u32> = chat
        .lock()
        .views
        .iter()
        .filter(|(_, (_, w))| w == window)
        .map(|(id, _)| *id)
        .collect();
    for v in views {
        close(app, v);
    }
}

/// A user's messages still loaded in a channel, from whichever open room has the most
/// (usercard, 1.36).
pub fn recent_from(app: &AppHandle, channel: &str, user_id: &str) -> Vec<Arc<ChatMessage>> {
    let chat = app.state::<Chat>();
    let inner = chat.lock();
    inner
        .rooms
        .iter()
        .filter(|((_, login), _)| login == channel)
        // V101-05 All of theirs still loaded; the card scrolls.
        .map(|(_, e)| e.room.recent_from(user_id, usize::MAX))
        .max_by_key(Vec::len)
        .unwrap_or_default()
}

/// V109-C01 Follows (or stops following) the thread that starts at message `thread` in
/// every open room of the channel; a new line in it pings like a reply to you. Kept for
/// the run, with the room.
pub fn follow_thread(app: &AppHandle, channel: &str, thread: &str, on: bool) {
    let chat = app.state::<Chat>();
    let mut inner = chat.lock();
    for (_, e) in inner.rooms.iter_mut().filter(|((_, login), _)| login == channel) {
        e.room.follow_thread(thread, on);
    }
}

/// V109-C01 Whether the thread is followed in any open room of the channel.
pub fn follows_thread(app: &AppHandle, channel: &str, thread: &str) -> bool {
    let chat = app.state::<Chat>();
    let inner = chat.lock();
    inner.rooms.iter().any(|((_, login), e)| login == channel && e.room.follows_thread(thread))
}

/// A line only the user sees, in every view of one room.
pub fn local_line(app: &AppHandle, key: &RoomKey, kind: NoticeKind, text: &str) {
    let Some(chat) = app.try_state::<Chat>() else { return };
    let mut inner = chat.lock();
    if let Some(entry) = inner.rooms.get_mut(key) {
        let ev = entry.room.system(kind, text, now_ms());
        queue(entry, [ev], &chat.wake);
    }
}

/// V111-16 [`local_line`] whose `links` (names in `text`) open their usercards.
pub fn local_linked(app: &AppHandle, key: &RoomKey, kind: NoticeKind, text: &str, links: Vec<NoticeUser>) {
    let Some(chat) = app.try_state::<Chat>() else { return };
    let mut inner = chat.lock();
    if let Some(entry) = inner.rooms.get_mut(key) {
        let ev = entry.room.linked_line(kind, text, links, now_ms());
        queue(entry, [ev], &chat.wake);
    }
}

/// S7 A plugin's line in every room of the channel, anonymous and signed in. `false`:
/// none is open.
pub fn plugin_line(app: &AppHandle, login: &str, m: Arc<ChatMessage>) -> bool {
    each_room(app, login, |room, _| vec![room.local(m.clone())])
}

/// S7 A plugin's line swapped for a new one. `false`: it's gone.
pub fn plugin_replace(app: &AppHandle, login: &str, m: Arc<ChatMessage>) -> bool {
    each_room(app, login, |room, _| room.replace(m.clone()).into_iter().collect())
}

/// S7 A plugin's change to any line. `false`: it's gone.
pub fn plugin_change(app: &AppHandle, login: &str, id: &str, change: &cyex_chat::LineChange) -> bool {
    let emotes = crate::emotes::room(app, None, login);
    each_room(app, login, |room, _| room.change(id, change, &emotes))
}

/// S14 A plugin's own line taken back. `false`: it's gone.
pub fn plugin_remove(app: &AppHandle, login: &str, id: &str) -> bool {
    each_room(app, login, |room, _| room.remove(id).into_iter().collect())
}

/// S14 A chat emptied on screen by a plugin, with a line saying which. `false`: not open.
pub fn plugin_clear(app: &AppHandle, login: &str, text: &str) -> bool {
    let now = now_ms();
    each_room(app, login, |room, _| vec![room.wipe(), room.system(NoticeKind::Info, text, now)])
}

/// Runs `f` on every room of a channel (with the identity that reads it) and queues what
/// comes back. `true` when any did.
fn each_room(
    app: &AppHandle,
    login: &str,
    mut f: impl FnMut(&mut cyex_chat::Room, &Identity) -> Vec<RoomEvent>,
) -> bool {
    let Some(chat) = app.try_state::<Chat>() else { return false };
    let mut inner = chat.lock();
    let mut any = false;
    for ((id, l), entry) in inner.rooms.iter_mut() {
        if l != login {
            continue;
        }
        let events = f(&mut entry.room, id);
        any |= !events.is_empty();
        queue(entry, events, &chat.wake);
    }
    any
}

/// 1.26 A whisper shown inline in every open room (Settings → Notifications).
pub fn whisper_line(app: &AppHandle, m: Arc<ChatMessage>) {
    let Some(chat) = app.try_state::<Chat>() else { return };
    let mut inner = chat.lock();
    for entry in inner.rooms.values_mut() {
        let ev = entry.room.local(m.clone());
        queue(entry, [ev], &chat.wake);
    }
}

/// V109-F81 Joins the room a view shows once more, if it isn't in.
pub fn rejoin_view(app: &AppHandle, view: u32) -> bool {
    let Some(key) = app.state::<Chat>().view_key(view) else { return false };
    session::rejoin(app, &key, false)
}

/// V111-08 F5 / Ctrl+R: the room a view shows leaves and joins again on its own connection,
/// whatever state it is in; its answer says "Chat reloaded." (V110-N8) or that it failed,
/// and what was missed fills from history. False: no such view.
pub fn reload_view(app: &AppHandle, view: u32) -> bool {
    let Some(key) = app.state::<Chat>().view_key(view) else { return false };
    session::force_rejoin(app, &key, true)
}

/// The channel id for a login: the registry's, else whichever open room knows it.
/// A channel's id while the caller already holds the chat lock (`inner`).
fn known_channel_id(app: &AppHandle, inner: &Inner, login: &str) -> Option<String> {
    let login = login.to_ascii_lowercase();
    app.state::<Chat>()
        .channels
        .id(&login)
        .or_else(|| inner.rooms.iter().find(|((_, l), _)| *l == login).and_then(|(_, e)| e.room.state.channel_id.clone()))
        .or_else(|| catalog::cached(app, &login).map(|c| c.channel_id.clone()))
}

pub fn channel_id_of(app: &AppHandle, login: &str) -> Option<String> {
    let chat = app.try_state::<Chat>()?;
    let login = login.to_ascii_lowercase();
    if let Some(id) = chat.channels.id(&login) {
        return Some(id);
    }
    let inner = chat.lock();
    inner
        .rooms
        .iter()
        .find(|((_, l), _)| *l == login)
        .and_then(|(_, e)| e.room.state.channel_id.clone())
}

/// (account id, login, the room's channel id once Twitch said it) for every open room where
/// the account is broadcaster or mod (1.46).
pub fn moderated_open(app: &AppHandle) -> Vec<(String, String, Option<String>)> {
    let Some(chat) = app.try_state::<Chat>() else { return Vec::new() };
    let inner = chat.lock();
    inner
        .rooms
        .iter()
        .filter_map(|((identity, login), e)| {
            let Identity::Account(acc) = identity else { return None };
            e.room.role().map(|_| (acc.clone(), login.clone(), e.room.state.channel_id.clone()))
        })
        .collect()
}

/// A channel's buffered messages, from whichever open room has the most (for `/nuke`).
pub fn messages_of(app: &AppHandle, login: &str) -> Vec<Arc<ChatMessage>> {
    let Some(chat) = app.try_state::<Chat>() else { return Vec::new() };
    let login = login.to_ascii_lowercase();
    let inner = chat.lock();
    inner
        .rooms
        .iter()
        .filter(|((_, l), _)| *l == login)
        .map(|(_, e)| e.room.snapshot().messages)
        .max_by_key(Vec::len)
        .unwrap_or_default()
}

/// The room for `channel`, read by `identity` if it's joined that way, else any.
pub fn room_for(app: &AppHandle, identity: &Identity, channel: &str) -> Option<RoomKey> {
    let chat = app.state::<Chat>();
    let inner = chat.lock();
    let own = (identity.clone(), channel.to_owned());
    if inner.rooms.contains_key(&own) {
        return Some(own);
    }
    inner.rooms.keys().find(|(_, l)| l == channel).cloned()
}

/// Every joined channel, A-Z.
pub fn open_channels(app: &AppHandle) -> Vec<String> {
    let chat = app.state::<Chat>();
    let mut out: Vec<String> = chat.lock().rooms.keys().map(|(_, l)| l.clone()).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// V111-12 Whether any chat of `channel` is open.
pub fn is_open(app: &AppHandle, channel: &str) -> bool {
    app.try_state::<Chat>().is_some_and(|chat| chat.lock().rooms.keys().any(|(_, l)| l == channel))
}

/// V111-12 The channels open as `account` (its user id).
pub fn open_as(app: &AppHandle, account: &str) -> HashSet<String> {
    let Some(chat) = app.try_state::<Chat>() else { return HashSet::new() };
    chat.lock()
        .rooms
        .keys()
        .filter(|(i, _)| matches!(i, Identity::Account(id) if id == account))
        .map(|(_, l)| l.clone())
        .collect()
}

/// C10 A system line in every room of a channel, e.g. "x added the 7TV emote y."
pub fn system_line(app: &AppHandle, login: &str, text: &str) {
    notice_line(app, login, NoticeKind::Info, text);
}

/// V111-01 [`system_line`] for an emote change: the emote shows as a small picture after its name.
pub fn emote_line(app: &AppHandle, login: &str, text: &str, emote: &cyex_chat::model::NoticeEmote) {
    let now = now_ms();
    each_room(app, login, |room, _| {
        vec![room.emote_line(NoticeKind::Info, text, emote.clone(), now)]
    });
}

/// A line of `kind` in every room of a channel.
pub fn notice_line(app: &AppHandle, login: &str, kind: NoticeKind, text: &str) {
    let now = now_ms();
    each_room(app, login, |room, _| vec![room.system(kind, text, now)]);
}

/// V107-H3g [`notice_line`] in `account`'s own rooms, `others` in the other accounts' rooms
/// of that channel ("You …" read as theirs there). V111-16 `links` are the names in `others`
/// that open their usercard.
pub fn notice_line_by(app: &AppHandle, account: &str, login: &str, kind: NoticeKind, text: &str, others: &str, links: Vec<NoticeUser>) {
    let now = now_ms();
    each_room(app, login, |room, id| {
        vec![if account_of(id) == Some(account) {
            room.system(kind, text, now)
        } else {
            room.linked_line(kind, others, links.clone(), now)
        }]
    });
}

/// V107-M7 A mod-action timeout line, stacked with that user's timeouts just before it.
/// V107-N2g `user_id`'s timeout was lifted in `login`: their next one starts a new line.
pub fn lifted(app: &AppHandle, login: &str, user_id: &str) {
    each_room(app, login, |room, _| {
        room.lifted(user_id);
        Vec::new()
    });
}

/// V107-N2e `ban`: a ban's line, one with IRC's.
/// V111-16 It names the mod (`by`), so only rooms of an account that mods here get it (the
/// rest keep IRC's plain line); `target` and `by` open their usercards.
pub fn timeout_line(app: &AppHandle, login: &str, user_id: &str, ban: bool, text: &str, target: Option<NoticeUser>, by: Option<NoticeUser>) {
    let now = now_ms();
    // A second delivery (another mod account's feed) brings nothing.
    each_room(app, login, |room, _| {
        if !room.privileged() {
            return Vec::new();
        }
        room.timeout_line(user_id, ban, text, target.clone(), by.clone(), now).into_iter().collect()
    });
}

/// V111-16 A mod-action line in the rooms of accounts that mod the channel, its names
/// (`links`: the target, the mod) opening their usercards.
pub fn mod_line(app: &AppHandle, login: &str, text: &str, links: Vec<NoticeUser>) {
    let now = now_ms();
    each_room(app, login, |room, _| {
        if !room.privileged() {
            return Vec::new();
        }
        vec![room.linked_line(NoticeKind::Moderation, text, links.clone(), now)]
    });
}

/// V114-13 A warning's line in the rooms of accounts that mod the channel, found again by
/// [`warn_read`].
pub fn warn_line(app: &AppHandle, login: &str, user_id: &str, text: &str, links: Vec<NoticeUser>) {
    let now = now_ms();
    each_room(app, login, |room, _| room.warn_line(user_id, text, links.clone(), now).into_iter().collect());
}

/// V114-13 `user_id` accepted their warning: its line says so.
pub fn warn_read(app: &AppHandle, login: &str, user_id: &str) {
    each_room(app, login, |room, _| room.warn_read(user_id).into_iter().collect());
}

/// V111-16 [`notice_line`] with names that open their usercards, in every room.
pub fn linked_line(app: &AppHandle, login: &str, kind: NoticeKind, text: &str, links: Vec<NoticeUser>) {
    let now = now_ms();
    each_room(app, login, |room, _| vec![room.linked_line(kind, text, links.clone(), now)]);
}

/// V111-17 A held message, as a line with Approve and Deny in the rooms of accounts that mod
/// `login` (never a viewer's room). One line per message, whichever feed or account brings it.
pub fn held_line(app: &AppHandle, login: &str, note: cyex_chat::model::HeldNote) {
    let now = now_ms();
    each_room(app, login, |room, _| room.held_line(note.clone(), now).into_iter().collect());
}

/// V111-17 A held message was approved, denied or expired: its line says so.
pub fn held_done(app: &AppHandle, login: &str, message_id: &str, status: cyex_chat::model::HeldStatus, by: Option<&str>) {
    each_room(app, login, |room, _| room.held_done(message_id, status, by).into_iter().collect());
}

/// V111-17 A line with a button in `account`'s own rooms of `login` only.
pub fn action_line(app: &AppHandle, account: &str, login: &str, text: &str, action: cyex_chat::model::NoticeAction) {
    let now = now_ms();
    each_room(app, login, |room, id| {
        if account_of(id) != Some(account) {
            return Vec::new();
        }
        vec![room.action_line(NoticeKind::Info, text, action, now)]
    });
}

/// V107-R34 A mod feed named who deleted a line (`msg`) or timed out or banned a user: their
/// lines in `account`'s rooms of `login` say so. Only the modding account's rooms: viewers
/// see just "(deleted)".
pub fn gone_by(app: &AppHandle, account: &str, login: &str, target: GoneTarget<'_>, gone: Gone) {
    each_room(app, login, |room, id| {
        if account_of(id) != Some(account) {
            return Vec::new();
        }
        match target {
            GoneTarget::Message(m) => room.gone_msg(m, gone.clone()),
            GoneTarget::User(u) => room.gone_user(u, gone.clone()),
        }
    });
}

/// V107-R34 What a mod action took away.
#[derive(Clone, Copy)]
pub enum GoneTarget<'a> {
    Message(&'a str),
    User(&'a str),
}

/// C9 People's personal emotes just arrived: their last few seconds of messages are
/// read again, since they often chat right before their emotes show up.
pub fn retokenize_users(app: &AppHandle, users: &[String]) {
    let Some(chat) = app.try_state::<Chat>() else { return };
    let since = now_ms() - 15_000;
    let keys: Vec<RoomKey> = chat.lock().rooms.keys().cloned().collect();
    for key in keys {
        let emotes = crate::emotes::room(app, account_of(&key.0), &key.1);
        let mut inner = chat.lock();
        let Some(entry) = inner.rooms.get_mut(&key) else { continue };
        for u in users {
            let events = entry.room.retokenize_from(u, since, &emotes);
            if !events.is_empty() {
                queue(entry, events, &chat.wake);
            }
        }
    }
    feeds::retokenize(app, feeds::Reread::Users(users));
}

/// V111-15 A channel's emote sets landed after its first lines: the lines kept in its rooms
/// are read again for the emotes that were not known yet.
pub fn retokenize_channel(app: &AppHandle, login: &str) {
    let Some(chat) = app.try_state::<Chat>() else { return };
    let keys: Vec<RoomKey> = chat.lock().rooms.keys().filter(|k| k.1 == login).cloned().collect();
    for key in keys {
        let emotes = crate::emotes::room(app, account_of(&key.0), &key.1);
        let mut inner = chat.lock();
        let Some(entry) = inner.rooms.get_mut(&key) else { continue };
        let events = entry.room.retokenize_all(&emotes);
        if !events.is_empty() {
            queue(entry, events, &chat.wake);
        }
    }
    feeds::retokenize(app, feeds::Reread::Channel(login));
}

/// The account reading a room, if any.
fn account_of(identity: &Identity) -> Option<&str> {
    match identity {
        Identity::Account(id) => Some(id),
        Identity::Anon => None,
    }
}

/// V115-P7 Plugins take chat events (`plugins::exports_changed`): rooms without views queue
/// everything then, since one of them may be the channel's reporter (`flush`).
static PLUGIN_EVENTS: AtomicBool = AtomicBool::new(false);

/// V115-P7 Set when plugins' wishes change.
pub fn plugin_events(on: bool) {
    PLUGIN_EVENTS.store(on, Ordering::Relaxed);
}

/// Queues events for a room's views and wakes the flush task. V115-P7 A room no view shows
/// queues only what `flush` acts on without views; the rest was thrown away there.
fn queue(entry: &mut Entry, events: impl IntoIterator<Item = RoomEvent>, wake: &Notify) {
    let before = entry.outbox.len();
    let all = !entry.views.is_empty() || PLUGIN_EVENTS.load(Ordering::Relaxed);
    entry.outbox.extend(events.into_iter().filter(|e| queued(all, e)));
    if before == 0 && !entry.outbox.is_empty() {
        wake.notify_one();
    }
}

/// V115-P7 Whether an event goes to the flusher. `all`: the room has views or plugins listen.
/// Otherwise only V109-F79's word on our own ban, timeout or warning, which outlives views. (Held
/// lines (C19) of a room without views went nowhere either; its unread marks, mentions, logs and
/// kept lines are made before `queue`.)
fn queued(all: bool, e: &RoomEvent) -> bool {
    all || matches!(e, RoomEvent::Restricted { .. })
}

/// 1.13 Per account: logins of the chats open (refused ones not) and the logins Twitch refused (V105-05).
/// Takes the chat lock: callers must not hold it.
pub(crate) fn account_rooms(app: &AppHandle) -> HashMap<String, (Vec<String>, Vec<String>)> {
    let mut out: HashMap<String, (Vec<String>, Vec<String>)> = HashMap::new();
    let Some(chat) = app.try_state::<Chat>() else { return out };
    let inner = chat.lock();
    for ((identity, login), e) in &inner.rooms {
        let Identity::Account(id) = identity else { continue };
        let n = out.entry(id.clone()).or_default();
        if e.room.status == ConnStatus::Refused {
            n.1.push(login.clone());
        } else {
            n.0.push(login.clone());
        }
    }
    // V118-21 They count toward Twitch's 100 as well.
    for (identity, login) in inner.miner.iter().filter(|k| inner.sits(k)) {
        if let Identity::Account(id) = identity {
            out.entry(id.clone()).or_default().0.push(login.clone());
        }
    }
    drop(inner);
    for n in out.values_mut() {
        n.0.sort();
        n.1.sort();
    }
    out
}

/// Unix milliseconds.
pub(crate) fn now_ms() -> i64 {
    (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
}

/// V107-R2 Test builds only: the chat stores' sizes for the memory probe (`perf_probe`).
#[cfg(feature = "mocks")]
pub fn probe(app: &AppHandle) -> serde_json::Value {
    let chat = app.state::<Chat>();
    let inner = chat.lock();
    let (mut outbox, mut delayed, mut sinks) = (0, 0, 0);
    // V114-M9 Queue depth and kept lines, so a soak sees what grows.
    let (mut queued, mut queued_max, mut lines, mut small) = (0, 0, 0, 0);
    let mut top: Vec<(usize, &str, &Room)> = Vec::new();
    for ((_, login), e) in &inner.rooms {
        outbox += e.outbox.capacity();
        delayed += e.delayed.len();
        sinks += e.views.len();
        queued += e.outbox.len() + e.delayed.len();
        queued_max = queued_max.max(e.outbox.len() + e.delayed.len());
        lines += e.room.kept();
        small += usize::from(e.room.background());
        top.push((e.room.kept(), login, &e.room));
    }
    top.sort_unstable_by_key(|t| std::cmp::Reverse(t.0));
    top.truncate(5);
    // Bytes as JSON, measured on the biggest rooms only (cheap enough for a probe).
    let top: Vec<serde_json::Value> = top
        .iter()
        .map(|(n, login, r)| {
            let bytes = serde_json::to_vec(&r.snapshot().messages).map_or(0, |v| v.len());
            serde_json::json!({ "channel": login, "lines": n, "jsonBytes": bytes })
        })
        .collect();
    serde_json::json!({
        "rooms": inner.rooms.len(), "sessions": inner.sessions.len(), "views": inner.views.len(),
        "held": inner.held.len(), "parked": inner.parked.len(), "parkedLines": inner.parked.lines(),
        "channels": chat.channels.count(), "sinks": sinks, "outboxCap": outbox, "delayed": delayed,
        "queued": queued, "queuedMax": queued_max, "lines": lines, "shrunk": small, "biggest": top,
    })
}

#[cfg(test)]
mod open_tests {
    use super::*;
    use cyex_chat::irc::Line;
    use cyex_chat::model::Restriction;
    use cyex_chat::tokenize::NoEmotes;

    #[test]
    fn v115_p7_a_room_without_views_queues_only_its_restrictions() {
        let line = RoomEvent::Wipe;
        let said = RoomEvent::Restricted { how: Restriction::Banned };
        assert!(queued(true, &line) && queued(true, &said), "shown, or plugins listen: everything");
        assert!(!queued(false, &line), "hidden: nobody would get it");
        assert!(queued(false, &said), "V109-F79 outlives views");
    }

    fn lines(n: usize) -> Vec<Arc<ChatMessage>> {
        let mut r = Room::new("chan", None);
        r.set_keep(1000);
        for i in 0..n {
            let raw = format!("@id=m{i};tmi-sent-ts={i};user-id=7 :a!a@a PRIVMSG #chan :hi");
            r.handle_line(&Line::parse(&raw).unwrap(), i as i64, &NoEmotes);
        }
        r.snapshot().messages
    }

    fn sink(id: u32, away: bool) -> Sink {
        Sink { id, view: Channel::new(|_| Ok(())), filters: Vec::new(), held: None, away }
    }

    fn said(entry: &mut Entry, i: usize) -> Vec<RoomEvent> {
        let raw = format!("@id=n{i};user-id=7 :a!a@a PRIVMSG #chan :hi");
        entry.room.handle_line(&Line::parse(&raw).unwrap(), i as i64, &NoEmotes)
    }

    /// V116-01 A tab kept asleep (V114-M52) or playing out of sight keeps its chat view open; that
    /// view used to count as "shown", so the last tabs left never lit up on new lines or mentions.
    #[test]
    fn v116_01_a_sleeping_tabs_view_does_not_count_as_seen() {
        let mut e = Entry::hidden(Room::new("chan", None), 0);
        let ev = said(&mut e, 0);
        assert_eq!(e.note_news(&ev).map(|n| n.level), Some(Unread::Message), "no view: lit");
        e.unread = News::default();

        e.views.push(sink(1, false));
        let ev = said(&mut e, 1);
        assert_eq!(e.note_news(&ev), None, "on screen: seen");

        assert!(!e.set_away(1, true), "nothing unseen yet");
        let ev = said(&mut e, 2);
        assert_eq!(e.note_news(&ev).map(|n| n.level), Some(Unread::Message), "asleep: lit");
        let ev = said(&mut e, 3);
        assert_eq!(e.note_news(&ev), None, "already lit: no new mark");

        // A second view of the room on screen (another tab, a pop-out) sees it.
        e.views.push(sink(2, false));
        assert_eq!(e.unread.level, Unread::Message, "still lit until a view shows it");
        let ev = said(&mut e, 4);
        assert_eq!(e.note_news(&ev), None);

        assert!(e.set_away(1, false), "back on screen: the mark goes");
        assert_eq!(e.unread, News::default());
        assert!(!e.set_away(9, false), "an unknown view changes nothing");
    }

    // V118-52 A usercard's view starts out of sight: opening it (from Global mentions or Activity,
    // the channel's tab asleep) used to clear the count before `away` could say so.
    #[test]
    fn v118_52_a_view_that_opens_out_of_sight_keeps_the_count() {
        let mut e = Entry::hidden(Room::new("chan", None), 0);
        let ev = said(&mut e, 0);
        e.note_news(&ev);
        assert!(!e.attach(sink(1, true)), "nothing was shown");
        assert_eq!(e.unread.level, Unread::Message, "still lit");
        let ev = said(&mut e, 1);
        e.note_news(&ev);
        assert_eq!(e.unread.level, Unread::Message);
        assert!(e.attach(sink(2, false)), "a view on screen shows it");
        assert_eq!(e.unread, News::default());
    }

    fn key(account: &str, login: &str) -> RoomKey {
        (Identity::Account(account.into()), login.into())
    }

    fn keys(logins: &[&str]) -> HashSet<RoomKey> {
        logins.iter().map(|l| key("me", l)).collect()
    }

    /// V118-21 The owner: "the miner shouldnt affect the mentions at all". Its chats have no room, so
    /// nothing that asks for open chats (rules, feeds, counts, Global mentions, role reads) sees them.
    #[test]
    fn v118_21_the_miners_chats_are_no_open_chats() {
        let mut inner = Inner::default();
        let (join, part) = inner.sit_in(keys(&["mined", "both"]));
        assert_eq!((join.len(), part.len()), (2, 0));
        assert!(inner.rooms.is_empty());
        assert!(inner.sits(&key("me", "mined")) && !inner.sits(&key("me", "other")));
        assert!(!inner.sits(&key("alt", "mined")), "another account's room there is its own");
        assert!(inner.uses(&Identity::Account("me".into())), "its connection stays");
        assert!(!inner.uses(&Identity::Account("alt".into())));
        // The same list again asks Twitch for nothing.
        assert_eq!(inner.sit_in(keys(&["mined", "both"])), (vec![], vec![]));

        // A tab opens "both": its lines are that room's now, and the miner's going leaves it in.
        inner.rooms.insert(key("me", "both"), Entry::hidden(Room::new("both", None), 0));
        assert!(!inner.sits(&key("me", "both")));
        assert_eq!(inner.sit_in(HashSet::new()), (vec![], vec![key("me", "mined")]));
        assert!(inner.uses(&Identity::Account("me".into())), "the tab's");
        // Mined again while the tab is there: nothing to join.
        assert_eq!(inner.sit_in(keys(&["both"])), (vec![], vec![]));
        // The tab closes: the miner is in without a room.
        inner.rooms.clear();
        assert!(inner.sits(&key("me", "both")) && inner.uses(&Identity::Account("me".into())));
        assert_eq!(inner.sit_in(HashSet::new()).1.len(), 1);
        assert!(!inner.uses(&Identity::Account("me".into())), "nothing left: the connection ends");
    }

    #[test]
    fn v114_open_carries_the_newest_lines_and_hands_back_the_older() {
        let mut all = lines(1000);
        let older = split_open(&mut all, OPEN_TAIL);
        assert_eq!(all.len(), OPEN_TAIL);
        assert_eq!(all[0].id, "m700");
        assert_eq!(all.last().unwrap().id, "m999");
        assert_eq!(older.len(), 700);
        assert_eq!(older[0].id, "m0", "oldest first, like a history chunk");
        assert_eq!(older.last().unwrap().id, "m699");
        let mut few = lines(50);
        assert!(split_open(&mut few, OPEN_TAIL).is_empty());
        assert_eq!(few.len(), 50);
    }

    #[test]
    fn v114_m33_the_open_says_how_many_older_lines_follow() {
        let mut snapshot = Room::new("chan", None).snapshot();
        snapshot.messages = lines(1000);
        let older = split_open(&mut snapshot.messages, OPEN_TAIL);
        let opened = ChatOpened { view: 1, account: None, snapshot, older_pending: older.len() as u32 };
        let json = serde_json::to_value(&opened).unwrap();
        assert_eq!(json["olderPending"], 700);
        assert_eq!(json["snapshot"]["messages"].as_array().unwrap().len(), OPEN_TAIL);
    }
}
