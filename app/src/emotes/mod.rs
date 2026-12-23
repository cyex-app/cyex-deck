//! Third-party emotes, badges and paints (1.37-1.39) wired to chat. Sets load when someone
//! reads a channel's chat (a tab or a view, V118-21) and go when nobody does any more; live changes come over the
//! providers' sockets (`live`). Chat tokenizes with [`room`]; the UI looks up who wears
//! what through `looks`.

mod art;
mod cache;
mod card;
mod card_flags;
pub mod cyex;
mod cyextv;
mod cyextv_avatars;
mod cyextv_lines;
mod cyextv_live;
pub mod edit;
mod extra;
pub use extra::badge_note;
pub mod jiltv;
mod ffz_watch;
mod live;
mod load;
mod looks;
mod own;
mod owned;
pub mod menu;
pub mod presence;
mod providers;
mod retry;
mod ttl;
mod twitch_state;

pub use card::{EmoteCard, card};
pub use load::{Baseline, known, refresh_diff, refresh_diff_from, twitch_emote, twitch_sets};
pub use looks::{Worn, forget as forget_looks, looks_for, wear};
pub use own::{card_look, refresh as refresh_own_look};
pub use ffz_watch::after_reconnect as ffz_after_reconnect;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cyex_chat::model::{NoticeEmote, Provider};
use cyex_emotes::index::ordered;
use cyex_emotes::seventv::socket::{EventApi, Topic as SevenTopic};
use cyex_emotes::{Capped, Cosmetics, EmoteSet, Lookup, RoomEmotes, Scope};
use cyex_settings::Partition;
use cyex_settings::schema::{Chat as ChatSettings, EmoteSource};
use cyex_twitch::ws;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::watch;

use crate::settings::Settings;
use providers::Which;

/// The Twitch emote sets an account can use in one channel.
type TwitchSets = Arc<Vec<cyex_twitch::gql::EmoteSet>>;
/// V107-R2 A personal lookup with the sets it was built from.
type SharedLookup = (Vec<Arc<EmoteSet>>, Arc<Lookup>);

/// V107-R1 Users with personal emotes kept at most (as `Cosmetics`' 7TV users).
const MAX_PERSONAL_USERS: usize = 20_000;
/// V114-M5 Emotes in personal sets kept at most: past it, the users read least recently go
/// with the sets only they had, down to nine tenths. A few big sets weigh more than many users.
const MAX_PERSONAL_EMOTES: usize = 40_000;
/// V107-R1 7TV profile pictures kept; past this the cache starts over.
const MAX_AVATARS: usize = 2_000;

pub struct Emotes {
    inner: Mutex<Inner>,
    /// F18 As many 7TV connections as the chats need.
    seventv: ws::Pool<EventApi>,
    /// V112-05 cyex.tv's event socket and what it follows.
    cyextv_live: cyextv_live::Live,
    /// BTTV socket, by channel id.
    bttv: ws::Topics<String>,
    /// Global sets are in (or failed).
    globals_ready: watch::Sender<bool>,
}

#[derive(Default)]
struct Inner {
    /// C11 Provider order, Twitch first.
    priority: Vec<Provider>,
    /// V110-E13 Providers whose emotes are switched off, and those nothing is fetched for.
    sets_off: Which,
    idle: Which,
    globals: Vec<Arc<EmoteSet>>,
    /// V114-43 The user's cyex.tv modifiers switch, kept here so tokenizing never takes the
    /// settings lock (read under this one it hung startup).
    modifiers_on: bool,
    /// C11 The global sets' lookup, shared by every room (was copied into each channel's).
    global_lookup: Arc<Lookup>,
    /// The global sets are being fetched or asked for again (`retry::globals`).
    globals_loading: bool,
    /// B4 Providers whose global sets (and badges) answered, for good or with none.
    globals_done: Which,
    /// By channel login.
    channels: HashMap<String, Channel>,
    /// C9 Personal and special 7TV sets by id, and which users have which.
    personal_sets: HashMap<String, Arc<EmoteSet>>,
    /// V107-R1 S7 Capped: last set change or read first to stay (B9).
    user_sets: Capped<String, Vec<String>, MAX_PERSONAL_USERS>,
    personal: Arc<HashMap<String, Arc<Lookup>>>,
    /// V107-R2 One lookup per distinct list of personal sets, shared by every user with that
    /// list (many share event sets), keyed by the sets' addresses. The entry holds the sets,
    /// so an address can't come back for another set while it's here.
    personal_lookups: HashMap<Vec<usize>, SharedLookup>,
    /// V107-R2 Size at which the unused `personal_lookups` go next.
    lookups_prune_at: usize,
    /// Emotes pushed into sets nobody claimed yet; a personal set fills before its
    /// entitlement arrives.
    unclaimed: HashMap<String, Vec<cyex_emotes::Emote>>,
    /// Twitch sets an account can use, by (account, channel id), with when they came.
    twitch_sets: HashMap<(String, String), (Instant, TwitchSets)>,
    /// C23 7TV profile pictures by login; `None` = they have none.
    avatars: HashMap<String, Option<cyex_emotes::seventv::api::Avatar>>,
    /// V108-C16 7TV user ids by Twitch id; `None` = no 7TV account.
    seventv_ids: HashMap<String, Option<String>>,
    /// C13 Bot commands by channel id.
    bot_commands: HashMap<String, Vec<cyex_emotes::bttv::api::BotCommand>>,
    /// A channel's own Twitch emotes (E5), public, by channel id.
    channel_twitch: HashMap<String, (Instant, Arc<cyex_twitch::gql::ChannelEmotes>)>,
    /// Each account's Twitch emotes by name, for its own lines.
    mine: HashMap<String, Arc<Lookup>>,
    mine_loading: HashSet<String>,
    /// V107-Mk Each account's smiley style, once read.
    smilies: HashMap<String, cyex_twitch::gql::smilies::SmileyStyle>,
    cosmetics: Cosmetics,
}

struct Channel {
    id: String,
    /// B6 Which join this is: the channel registry's generation (V107-R16).
    generation: u64,
    /// B6 The retry task for this join, stopped when it leaves.
    retry: Option<tauri::async_runtime::JoinHandle<()>>,
    sets: Vec<Arc<EmoteSet>>,
    /// The channel's 7TV user and active set, for live updates.
    seventv_user: Option<String>,
    /// V108-F30 Counts the 7TV set switches asked for; a late answer must still be the newest.
    seventv_switch: u64,
    /// FFZ's pictures for the room's mods and VIPs.
    ffz_badges: cyex_emotes::ffz::api::RoomBadges,
    /// V113-20 The channel turned cyex.tv's personal and event emotes off (`allow_personal_emotes`).
    cyextv_personal_off: bool,
    /// V114-43 The channel's cyex.tv emote modifier setting (`KEKW+w`).
    cyextv_modifiers: cyex_chat::tokenize::plus::Mode,
    lookup: Arc<Lookup>,
    /// `lookup` has the global sets in it too, so the shared one is skipped.
    whole: bool,
    ready: watch::Sender<bool>,
}

pub fn init(app: &AppHandle) {
    let (events, rx) = tokio::sync::mpsc::unbounded_channel();
    let seventv = ws::Pool::new(
        {
            let app = app.clone();
            move || {
                let app = app.clone();
                EventApi::new().on_resync(Arc::new(move || live::resync(&app)))
            }
        },
        events,
        spawn,
    );
    // V112-05 cyex.tv's socket; a test run may point it at a mock.
    #[cfg(feature = "mocks")]
    if let Ok(url) = std::env::var("CYEX_CYEXTV_WS") {
        cyex_emotes::cyextv::socket::use_mock(&url);
    }
    let (events, cyextv_rx) = tokio::sync::mpsc::unbounded_channel();
    let cyextv_live = cyextv_live::Live::new(ws::Pool::new(cyex_emotes::cyextv::socket::EventApi::new, events, spawn));
    let (events, bttv_rx) = tokio::sync::mpsc::unbounded_channel();
    let (bttv, task) = ws::start(cyex_emotes::bttv::socket::Socket, events);
    tauri::async_runtime::spawn(task);
    let chat = app.state::<Settings>().read::<ChatSettings>(Partition::Chat);
    let priority = priority(&chat);
    let plan = providers::plan(&chat);
    app.manage(Emotes {
        inner: Mutex::new(Inner {
            priority,
            sets_off: plan.sets_off,
            idle: plan.idle,
            modifiers_on: chat.cyextv_modifiers,
            ..Inner::default()
        }),
        seventv,
        cyextv_live,
        bttv,
        globals_ready: watch::channel(false).0,
    });
    presence::init(app);
    own::init(app);
    live::spawn(app.clone(), rx);
    cyextv_live::spawn(app.clone(), cyextv_rx);
    providers::spawn_bttv(app.clone(), bttv_rx);
    looks::spawn(app.clone());
    cyextv::spawn(app.clone());
    cyextv_avatars::init(app);
    app.manage(jiltv::Cache::default());
    extra::init(app);
    cyex::init(app);
    ffz_watch::init(app);
    art::init(app);
    cache::init(app);
}

fn spawn(task: std::pin::Pin<Box<dyn Future<Output = ()> + Send>>) {
    tauri::async_runtime::spawn(task);
}

impl Emotes {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// V115-ST24 Whether each `(provider, id)` moves, from the sets loaded now (global,
    /// channel, personal); `None` for one none of them has. One pass over the sets.
    pub fn moving(&self, wanted: &[(Provider, &str)]) -> Vec<Option<bool>> {
        let mut out = vec![None; wanted.len()];
        if wanted.is_empty() {
            return out;
        }
        let by_id: HashMap<&str, usize> = wanted.iter().enumerate().map(|(i, (_, id))| (*id, i)).collect();
        let g = self.lock();
        let sets = g.globals.iter().chain(g.channels.values().flat_map(|c| c.sets.iter())).chain(g.personal_sets.values());
        for set in sets.filter(|s| wanted.iter().any(|(p, _)| *p == s.provider)) {
            for e in &set.emotes {
                if let Some(&i) = by_id.get(&*e.id)
                    && wanted[i].0 == e.provider
                {
                    out[i] = Some(e.animated);
                }
            }
        }
        out
    }
}

/// V108-C31 A line in every room of the channel that a provider's emotes changed, unless the
/// user turned those lines off (`emoteChanges`).
/// V111-01 `emote`: the one the line is about, shown as a picture after its name.
/// V113-33 A channel's emote list changed live (`""`: personal sets or globals, every chat): menus and
/// completion ask again.
pub(crate) fn changed(app: &AppHandle, login: &str) {
    let _ = app.emit("emotes:changed", login);
}

fn change_line(app: &AppHandle, login: &str, text: &str, emote: Option<&NoticeEmote>) {
    if !app.state::<Settings>().read::<ChatSettings>(Partition::Chat).emote_changes {
        return;
    }
    match emote {
        Some(e) => crate::chat::emote_line(app, login, text, e),
        None => crate::chat::system_line(app, login, text),
    }
}

/// C11 The order from the settings. V110-U71 Twitch is ranked there too (first by default).
/// V110-E13 Providers switched off aren't in it.
fn priority(c: &ChatSettings) -> Vec<Provider> {
    let off = providers::plan(c).sets_off;
    let mut out: Vec<Provider> = c
        .emote_priority
        .iter()
        .filter_map(|s| match s {
            EmoteSource::Twitch => Some(Provider::Twitch),
            EmoteSource::Seventv => Some(Provider::Seventv),
            EmoteSource::Bttv => Some(Provider::Bttv),
            EmoteSource::Ffz => Some(Provider::Ffz),
            EmoteSource::Cyextv => Some(Provider::Cyextv),
            EmoteSource::Emoji => None,
        })
        .filter(|p| *p == Provider::Twitch || !off.has(*p))
        .collect();
    if !out.contains(&Provider::Twitch) {
        out.insert(0, Provider::Twitch);
    }
    out
}

impl Inner {
    fn rebuild(&mut self, login: &str) {
        let priority = self.priority.clone();
        let globals = self.globals.clone();
        let off = self.sets_off;
        if let Some(c) = self.channels.get_mut(login) {
            // C11 Channel sets sort before every global one, so the channel's lookup over the
            // shared global one finds what a lookup of both did. A global-scoped set among the
            // channel's (none today) would mix in by provider: that channel builds both.
            c.whole = c.sets.iter().any(|s| s.scope == Scope::Global);
            let sets: Vec<Arc<EmoteSet>> = if c.whole {
                c.sets.iter().chain(globals.iter()).cloned().collect()
            } else {
                c.sets.clone()
            };
            c.lookup = Arc::new(Lookup::build(ordered(&sets, &priority).into_iter().filter(|s| !off.has(s.provider))));
        }
    }

    fn rebuild_all(&mut self) {
        let off = self.sets_off;
        self.global_lookup =
            Arc::new(Lookup::build(ordered(&self.globals, &self.priority).into_iter().filter(|s| !off.has(s.provider))));
        let logins: Vec<String> = self.channels.keys().cloned().collect();
        for l in logins {
            self.rebuild(&l);
        }
    }

    /// C9 One user's personal emotes, from the sets they have.
    fn rebuild_personal(&mut self, user: &str) {
        let sets: Vec<Arc<EmoteSet>> = self
            .user_sets
            .get(user)
            .into_iter()
            .flatten()
            .filter_map(|id| self.personal_sets.get(id).cloned())
            .filter(|s| !self.sets_off.has(s.provider))
            .collect();
        let lookup = (!sets.is_empty()).then(|| self.shared_lookup(sets));
        // V107-M3 In place; copies only while a room still holds the old map.
        let map = Arc::make_mut(&mut self.personal);
        if let Some(lookup) = lookup {
            map.insert(user.to_owned(), lookup);
        } else {
            map.remove(user);
            if self.user_sets.get(user).is_some_and(Vec::is_empty) {
                self.user_sets.remove(user);
            }
        }
    }

    /// V107-R2 The lookup for these sets, built once for every user who has them. Past twice
    /// the entries in use, the ones no user holds any more go.
    fn shared_lookup(&mut self, sets: Vec<Arc<EmoteSet>>) -> Arc<Lookup> {
        let key: Vec<usize> = sets.iter().map(|s| Arc::as_ptr(s) as usize).collect();
        if let Some((_, l)) = self.personal_lookups.get(&key) {
            return l.clone();
        }
        if self.personal_lookups.len() >= self.lookups_prune_at {
            self.prune_lookups();
        }
        let l = Arc::new(Lookup::build(sets.iter().map(Arc::as_ref)));
        self.personal_lookups.insert(key, (sets, l.clone()));
        l
    }

    fn prune_lookups(&mut self) {
        self.personal_lookups.retain(|_, (_, l)| Arc::strong_count(l) > 1);
        self.lookups_prune_at = (self.personal_lookups.len() * 2).max(64);
    }

    /// V107-R1 Past the cap, drops the users whose sets changed or were read least
    /// recently, and the sets only they had. Push-only like the cosmetics (V107-M3): a
    /// dropped user's emotes come back with their next entitlement. B9 Called once after
    /// a batch, so the batch's own users (just stamped) are never the ones dropped.
    fn trim_personal(&mut self) {
        let gone = self.user_sets.trim();
        let mut changed = self.drop_personal(gone);
        // V114-M34 Sets no user holds any more go first: counted but never dropped with a user,
        // they kept the count over the cap and every batch scanned every user again.
        if self.personal_emotes() > MAX_PERSONAL_EMOTES {
            self.drop_orphan_sets();
        }
        if self.personal_emotes() > MAX_PERSONAL_EMOTES {
            let gone = self.over_emote_cap(MAX_PERSONAL_EMOTES * 9 / 10);
            let gone = gone.into_iter().filter_map(|u| self.user_sets.remove(&u).map(|s| (u, s))).collect();
            changed |= self.drop_personal(gone);
        }
        if changed {
            self.prune_lookups();
        }
    }

    /// V114-M5 Users to drop so the sets of those left hold at most `keep` emotes: newest
    /// first, each set counted once, so a user whose sets are all kept anyway costs nothing.
    fn over_emote_cap(&self, keep: usize) -> Vec<String> {
        let mut counted: HashSet<&str> = HashSet::new();
        let mut total = 0;
        let mut gone = Vec::new();
        for (user, sets) in self.user_sets.newest_first() {
            let new: Vec<&str> = sets.iter().map(String::as_str).filter(|s| !counted.contains(s)).collect();
            let add: usize = new.iter().filter_map(|s| self.personal_sets.get(*s)).map(|s| s.emotes.len()).sum();
            if total + add > keep {
                gone.push(user.clone());
                continue;
            }
            total += add;
            counted.extend(new);
        }
        gone
    }

    /// Drops these users' personal emotes and the sets no user left has. False: none.
    fn drop_personal(&mut self, gone: Vec<(String, Vec<String>)>) -> bool {
        if gone.is_empty() {
            return false;
        }
        let mut dropped_sets: HashSet<String> = HashSet::new();
        let map = Arc::make_mut(&mut self.personal);
        for (u, sets) in gone {
            dropped_sets.extend(sets);
            map.remove(&u);
        }
        let held: HashSet<&String> = self.user_sets.values().flatten().collect();
        dropped_sets.retain(|id| !held.contains(id));
        for id in dropped_sets {
            self.personal_sets.remove(&id);
        }
        true
    }

    /// V114-M34 Drops the personal sets no user has.
    fn drop_orphan_sets(&mut self) {
        let held: HashSet<&String> = self.user_sets.values().flatten().collect();
        self.personal_sets.retain(|id, _| held.contains(id));
    }

    /// V114-M5 Emotes over every personal set kept.
    fn personal_emotes(&self) -> usize {
        self.personal_sets.values().map(|s| s.emotes.len()).sum()
    }

    /// V107-R1 A channel's chat left: its entry, and every cache keyed by a channel id no
    /// open chat has (this one's, and any a load finished into after its chat closed).
    fn forget_channel(&mut self, login: &str) -> Option<Channel> {
        let c = self.channels.remove(login)?;
        if let Some(r) = &c.retry {
            r.abort();
        }
        let open: HashSet<&str> = self.channels.values().map(|c| c.id.as_str()).collect();
        self.bot_commands.retain(|id, _| open.contains(id.as_str()));
        self.channel_twitch.retain(|id, _| open.contains(id.as_str()));
        self.twitch_sets.retain(|(_, id), _| open.contains(id.as_str()));
        Some(c)
    }

    /// B6 The channel, if it's still the join `generation`.
    fn live(&mut self, login: &str, generation: u64) -> Option<&mut Channel> {
        self.channels.get_mut(login).filter(|c| c.generation == generation)
    }

    /// V107-M3 Drops personal sets no user has any more.
    fn prune_personal_sets(&mut self, ids: &[String]) {
        for id in ids {
            if !self.user_sets.values().any(|s| s.contains(id)) {
                self.personal_sets.remove(id);
            }
        }
    }
}

/// What a room's lines are tokenized with. Cheap: a few `Arc` clones.
pub fn room(app: &AppHandle, account: Option<&str>, login: &str) -> RoomEmotes {
    let Some(state) = app.try_state::<Emotes>() else {
        return RoomEmotes::default();
    };
    let inner = state.lock();
    let channel = inner.channels.get(login);
    RoomEmotes {
        lookup: channel.map(|c| c.lookup.clone()).unwrap_or_default(),
        global: channel.filter(|c| !c.whole).map(|_| inner.global_lookup.clone()).unwrap_or_default(),
        personal: inner.personal.clone(),
        mine: account.and_then(|a| inner.mine.get(a).map(|l| (a.to_owned(), l.clone()))),
        personal_off: channel.filter(|c| c.cyextv_personal_off).map(|_| Provider::Cyextv),
        modifiers: modifiers(channel.map(|c| c.cyextv_modifiers), inner.modifiers_on),
    }
}

/// 1.26 What whispers are tokenized with: the global sets and personal emotes, no
/// channel. Starts loading the global sets if no chat has yet.
pub fn global(app: &AppHandle) -> RoomEmotes {
    let Some(state) = app.try_state::<Emotes>() else {
        return RoomEmotes::default();
    };
    load::globals(app);
    let inner = state.lock();
    RoomEmotes {
        lookup: Arc::default(),
        global: inner.global_lookup.clone(),
        personal: inner.personal.clone(),
        mine: None,
        personal_off: None,
        modifiers: modifiers(None, inner.modifiers_on),
    }
}

/// V114-43 The cyex.tv modifiers a chat shows: its channel's choice, all without one, none while
/// cyex.tv isn't ready or the user's own switch is off.
fn modifiers(channel: Option<cyex_chat::tokenize::plus::Mode>, wanted: bool) -> cyex_chat::tokenize::plus::Mode {
    if cyex_core::CYEXTV_READY && wanted {
        channel.unwrap_or_default()
    } else {
        cyex_chat::tokenize::plus::Mode::Off
    }
}

/// V107-R16 Joins and leaves of channels, from the chat's channel registry.
pub fn on_channel(app: &AppHandle, e: &crate::chat::channels::Event) {
    match step(e) {
        Some(Step::Join { login, id, generation }) => join(app, login, id, generation),
        Some(Step::Leave { login, generation }) => leave(app, login, generation),
        None => {}
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Step<'a> {
    Join { login: &'a str, id: &'a str, generation: u64 },
    Leave { login: &'a str, generation: u64 },
}

/// V118-21 Only a chat someone reads loads its emotes and follows its live topics. The miner may
/// sit in a hundred others: that asked every provider for each, and BTTV called it abuse (429).
fn step<'a>(e: &crate::chat::channels::Event<'a>) -> Option<Step<'a>> {
    use crate::chat::channels::Event;
    match *e {
        Event::Read { login, id, generation } => Some(Step::Join { login, id, generation }),
        Event::Unread { login, generation, .. } => Some(Step::Leave { login, generation }),
        _ => None,
    }
}

/// A channel's chat is read (join `generation`): loads its emotes unless they're loaded or loading.
fn join(app: &AppHandle, login: &str, channel_id: &str, generation: u64) {
    let state = app.state::<Emotes>();
    let stale = state.lock().channels.get(login).map(|c| c.generation).filter(|g| *g != generation);
    if let Some(old) = stale {
        leave(app, login, old);
    }
    let fresh = {
        let mut inner = state.lock();
        if inner.channels.contains_key(login) {
            None
        } else {
            let (ready, _) = watch::channel(false);
            inner.channels.insert(
                login.to_owned(),
                Channel {
                    id: channel_id.to_owned(),
                    generation,
                    retry: None,
                    sets: Vec::new(),
                    seventv_user: None,
                    seventv_switch: 0,
                    cyextv_personal_off: false,
                    cyextv_modifiers: Default::default(),
                    ffz_badges: Default::default(),
                    lookup: Arc::new(Lookup::default()),
                    whole: false,
                    ready,
                },
            );
            inner.rebuild(login);
            // V112-05 With cyex.tv's emotes off nothing of it is followed.
            if !inner.sets_off.cyextv {
                state.cyextv_live.add_channel(channel_id);
            }
            Some(generation)
        }
    };
    if let Some(generation) = fresh {
        for t in SevenTopic::channel(channel_id) {
            state.seventv.add(t);
        }
        state.bttv.add(channel_id.to_owned());
        load::channel(app.clone(), login.to_owned(), channel_id.to_owned(), generation);
    }
}

/// A room read by `account` joined the channel: the account's own Twitch emotes there.
pub fn join_account(app: &AppHandle, account: &str, channel_id: &str) {
    load::mine(app.clone(), account.to_owned(), channel_id.to_owned(), false);
}

/// Nobody reads the channel any more (join `generation` or older).
fn leave(app: &AppHandle, login: &str, generation: u64) {
    let Some(state) = app.try_state::<Emotes>() else {
        return;
    };
    let (c, cyextv_off) = {
        let mut inner = state.lock();
        if inner.channels.get(login).is_none_or(|c| c.generation > generation) {
            return;
        }
        let off = inner.sets_off.cyextv;
        (inner.forget_channel(login), off)
    };
    let Some(c) = c else {
        return;
    };
    if !cyextv_off {
        state.cyextv_live.remove_channel(&c.id);
    }
    state.cyextv_live.drop_sets(&c, Scope::Channel);
    for t in SevenTopic::channel(&c.id) {
        state.seventv.remove(&t);
    }
    state.bttv.remove(c.id.clone());
    for set in c.sets.iter().filter(|s| s.provider == Provider::Seventv) {
        state.seventv.remove(&SevenTopic::Set(set.id.clone()));
    }
    if let Some(u) = c.seventv_user {
        state.seventv.remove(&SevenTopic::User(u));
    }
}

/// Waits until a channel's emotes and the global ones are in, at most `limit`. History
/// waits for this so its lines get them too.
pub async fn ready(app: &AppHandle, login: &str, limit: Duration) {
    let (mut channel, mut globals) = {
        let Some(state) = app.try_state::<Emotes>() else {
            return;
        };
        let inner = state.lock();
        match inner.channels.get(login) {
            Some(c) => (c.ready.subscribe(), state.globals_ready.subscribe()),
            None => return,
        }
    };
    let _ = tokio::time::timeout(limit, async {
        let _ = channel.wait_for(|r| *r).await;
        let _ = globals.wait_for(|r| *r).await;
    })
    .await;
}

/// Chat settings changed: the provider order may have too (C11). V110-E13 So may the emote
/// switches: a provider turned off loses its sets here; one turned on is fetched now, no restart.
pub fn on_settings(app: &AppHandle) {
    extra::sync(app);
    cyex::sync(app);
    // V112-13 The cyex.tv paints and badges switch: its socket topics follow it.
    looks::sync_cyextv(app);
    let Some(state) = app.try_state::<Emotes>() else {
        return;
    };
    let chat = app.state::<Settings>().read::<ChatSettings>(Partition::Chat);
    let p = priority(&chat);
    let plan = providers::plan(&chat);
    let (fetch, joined) = {
        let mut inner = state.lock();
        inner.modifiers_on = chat.cyextv_modifiers;
        let (was_off, was_idle) = (inner.sets_off, inner.idle);
        if inner.priority == p && was_off == plan.sets_off && was_idle == plan.idle {
            return;
        }
        inner.priority = p;
        inner.sets_off = plan.sets_off;
        inner.idle = plan.idle;
        let newly_off = plan.sets_off.minus(was_off);
        if newly_off.any() {
            drop_sets(&mut inner, &state.seventv, &state.cyextv_live, newly_off);
        }
        // V112-05 Back on: its channels are followed again (their sets come with the read below).
        if was_off.cyextv && !plan.sets_off.cyextv {
            for c in inner.channels.values() {
                state.cyextv_live.add_channel(&c.id);
            }
        }
        inner.rebuild_all();
        let users: Vec<String> = inner.user_sets.keys().cloned().collect();
        for u in users {
            inner.rebuild_personal(&u);
        }
        // Asked for again: emotes back on, or (BTTV, FFZ) badges back on with nothing fetched.
        let fetch = was_off.minus(plan.sets_off).or(was_idle.minus(plan.idle));
        inner.globals_done = inner.globals_done.minus(fetch);
        let joined: Vec<(String, String, u64)> =
            inner.channels.iter().map(|(l, c)| (l.clone(), c.id.clone(), c.generation)).collect();
        (fetch, joined)
    };
    for (login, _, _) in &joined {
        let _ = app.emit("emotes:loaded", login);
    }
    if fetch.any() {
        load::globals(app);
        for (login, id, generation) in joined {
            load::channel_of(app.clone(), login, id, generation, fetch);
        }
    }
}

/// V110-E13 A provider's sets go: global, each channel's and, for 7TV, their socket topics.
fn drop_sets(inner: &mut Inner, seventv: &ws::Pool<EventApi>, cyextv: &cyextv_live::Live, off: Which) {
    inner.globals.retain(|s| !off.has(s.provider));
    cyextv.sync_global(&inner.globals);
    for c in inner.channels.values_mut() {
        if off.cyextv {
            cyextv.remove_channel(&c.id);
            cyextv.drop_sets(c, Scope::Channel);
        }
        if off.seventv {
            for s in c.sets.iter().filter(|s| s.provider == Provider::Seventv) {
                seventv.remove(&SevenTopic::Set(s.id.clone()));
            }
            if let Some(u) = c.seventv_user.take() {
                seventv.remove(&SevenTopic::User(u));
            }
        }
        c.sets.retain(|s| !off.has(s.provider));
    }
}

/// C12 Counts the emotes in a message the account sent.
pub fn record_usage(app: &AppHandle, body: &[cyex_chat::model::Fragment]) {
    use cyex_chat::model::Fragment;
    use cyex_settings::schema::{EmoteKey, Emotes as EmoteSettings};
    let mut used: Vec<EmoteKey> = Vec::new();
    // V111-41 Who the message mentions, for `@` completion.
    let mentioned: Vec<String> = body
        .iter()
        .filter_map(|f| match f {
            Fragment::Mention { login, .. } => Some(login.clone()),
            _ => None,
        })
        .collect();
    for f in body {
        let Fragment::Emote {
            provider, id, name, ..
        } = f
        else {
            continue;
        };
        let source = match provider {
            Provider::Twitch => EmoteSource::Twitch,
            Provider::Seventv => EmoteSource::Seventv,
            Provider::Bttv => EmoteSource::Bttv,
            Provider::Ffz => EmoteSource::Ffz,
            Provider::Cyextv => EmoteSource::Cyextv,
        };
        if !used.iter().any(|k| k.source == source && *k.id == **id) {
            used.push(EmoteKey {
                source,
                id: id.to_string(),
                name: name.to_string(),
            });
        }
    }
    if used.is_empty() && mentioned.is_empty() {
        return;
    }
    let now = crate::auth::unix_now();
    let _ = app
        .state::<Settings>()
        .update::<EmoteSettings>(app, Partition::Emotes, |e| {
            e.record(&used, now);
            e.record_mentions(&mentioned, now);
            true
        });
}

/// 1.39 FFZ's mod and VIP pictures for a channel.
pub fn room_badges(app: &AppHandle, login: &str) -> cyex_emotes::ffz::api::RoomBadges {
    app.state::<Emotes>()
        .lock()
        .channels
        .get(login)
        .map(|c| c.ffz_badges.clone())
        .unwrap_or_default()
}

/// C23 A user's animated 7TV profile picture, if they have one. Cached for the run.
pub async fn avatar(app: &AppHandle, login: &str) -> Option<cyex_emotes::seventv::api::Avatar> {
    let login = login.to_ascii_lowercase();
    let state = app.state::<Emotes>();
    if let Some(a) = state.lock().avatars.get(&login) {
        return a.clone();
    }
    let http = app.state::<crate::auth::Auth>().http.clone();
    let found = cyex_emotes::seventv::api::avatars(&http, std::slice::from_ref(&login))
        .await
        .ok()?;
    let a = found.get(&login).cloned();
    let mut inner = state.lock();
    if inner.avatars.len() >= MAX_AVATARS {
        inner.avatars.clear();
    }
    inner.avatars.insert(login, a.clone());
    a
}

/// V113-21 A Twitch user's cyex.tv profile picture, if one shows now.
pub async fn cyextv_avatar(app: &AppHandle, user_id: &str) -> Option<cyex_emotes::seventv::api::Avatar> {
    cyextv_avatars::avatar(app, user_id).await
}

/// V108-C16 A Twitch user's 7TV user id, cached for the run. `None`: no 7TV account or no answer.
pub async fn seventv_user(app: &AppHandle, twitch_id: &str) -> Option<String> {
    if let Some(a) = app.state::<Emotes>().lock().seventv_ids.get(twitch_id) {
        return a.clone();
    }
    let http = app.state::<crate::auth::Auth>().http.clone();
    let found = cyex_emotes::seventv::api::user_id(&http, twitch_id, cyex_twitch::pace::Lane::Front)
        .await
        .ok()?;
    let state = app.state::<Emotes>();
    let mut inner = state.lock();
    if inner.seventv_ids.len() >= MAX_AVATARS {
        inner.seventv_ids.clear();
    }
    inner.seventv_ids.insert(twitch_id.to_owned(), found.clone());
    found
}

/// The account just got new Twitch emotes. V108-C35 Read again and compared, so an open
/// menu updates when the list changed.
pub fn refresh_mine(app: &AppHandle, account: &str, channel_id: &str) {
    let (app, account, channel_id) = (app.clone(), account.to_owned(), channel_id.to_owned());
    tauri::async_runtime::spawn(async move {
        if let Err(e) = load::refresh_diff(&app, &account, &channel_id).await {
            eprintln!("emotes: no Twitch emotes for {account}: {e}");
        }
    });
}

/// V107-Mk The account picked another smiley style.
pub fn set_smiley_style(app: &AppHandle, account: &str, style: cyex_twitch::gql::smilies::SmileyStyle) {
    load::set_smiley_style(app, account, style);
}

/// C13 A channel's chat bot commands, cached for the run.
pub async fn bot_commands(
    app: &AppHandle,
    login: &str,
) -> Result<Vec<cyex_emotes::bttv::api::BotCommand>, String> {
    let id = channel_id(app, login).ok_or("This chat isn’t open.")?;
    let state = app.state::<Emotes>();
    if let Some(c) = state.lock().bot_commands.get(&id) {
        return Ok(c.clone());
    }
    let http = app.state::<crate::auth::Auth>().http.clone();
    let cmds = cyex_emotes::bttv::api::bot_commands(&http, &id)
        .await
        .map_err(|e| e.to_string())?;
    let mut inner = state.lock();
    // V107-R1 Kept only while the chat is open; `forget_channel` drops it.
    if inner.channels.values().any(|c| c.id == id) {
        inner.bot_commands.insert(id, cmds.clone());
    }
    Ok(cmds)
}

/// V112-17 A cyex.tv set was changed by a command: shown at once where it is held. `false` when
/// nothing holds it.
pub fn cyextv_set_changed(app: &AppHandle, set_id: &str) -> bool {
    cyextv_live::refresh(app, set_id)
}

/// Channel id of a joined channel (V107-R16 the chat's channel registry keeps it).
pub fn channel_id(app: &AppHandle, login: &str) -> Option<String> {
    app.try_state::<crate::chat::Chat>()?.channels.id(login)
}

/// V107-R2 Test builds only: the emote stores' sizes for the memory probe (`perf_probe`).
#[cfg(feature = "mocks")]
pub fn probe(app: &AppHandle) -> serde_json::Value {
    let e = app.state::<Emotes>();
    let i = e.lock();
    let set_emotes: usize = i.channels.values().flat_map(|c| c.sets.iter()).map(|s| s.emotes.len()).sum();
    serde_json::json!({
        "channels": i.channels.len(), "setEmotes": set_emotes, "globals": i.globals.len(),
        "personalSets": i.personal_sets.len(), "userSets": i.user_sets.len(), "personal": i.personal.len(),
        "personalLookups": i.personal_lookups.len(), "unclaimed": i.unclaimed.values().map(Vec::len).sum::<usize>(),
        "twitchSets": i.twitch_sets.len(), "avatars": i.avatars.len(), "botCommands": i.bot_commands.len(),
        "channelTwitch": i.channel_twitch.len(), "mine": i.mine.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_state_empties_with_its_last_user() {
        let mut inner = Inner::default();
        let set = EmoteSet::new("s", Provider::Seventv, Scope::Personal, Vec::new());
        inner.personal_sets.insert("s".into(), Arc::new(set));
        inner.user_sets.insert("u".into(), vec!["s".into()]);
        inner.rebuild_personal("u");
        assert!(inner.personal.contains_key("u"));
        inner.user_sets.get_mut("u").unwrap().clear();
        inner.rebuild_personal("u");
        assert!(inner.personal.is_empty() && inner.user_sets.is_empty());
        inner.prune_personal_sets(&["s".to_owned()]);
        assert!(inner.personal_sets.is_empty());
    }

    /// V118-21 The miner's own chats ask no provider for anything; opened, they do.
    #[test]
    fn v118_21_a_chat_only_the_miner_sits_in_loads_no_emotes() {
        use crate::chat::channels::Registry;
        type Seen = Mutex<Vec<String>>;
        let seen = |s: &Seen, e: &crate::chat::channels::Event| match step(e) {
            Some(Step::Join { login, .. }) => s.lock().unwrap().push(format!("+{login}")),
            Some(Step::Leave { login, .. }) => s.lock().unwrap().push(format!("-{login}")),
            None => {}
        };
        let (r, s): (Registry<Seen>, Seen) = Default::default();
        r.hook(seen);
        r.set_tabs(&s, HashSet::from(["tab".to_owned()]));
        for (i, l) in ["tab", "mined", "mined2"].iter().enumerate() {
            let g = r.room_opened(l);
            r.known(&s, l, g, &i.to_string());
        }
        assert_eq!(*s.lock().unwrap(), ["+tab"]);
        r.view_opened(&s, "mined", None);
        r.view_closed(&s, "mined");
        r.room_closed(&s, "mined2");
        r.room_closed(&s, "tab");
        assert_eq!(*s.lock().unwrap(), ["+tab", "+mined", "-mined", "-tab"]);
    }

    fn channel(id: &str) -> Channel {
        Channel {
            id: id.into(),
            generation: 0,
            retry: None,
            sets: Vec::new(),
            seventv_user: None,
            seventv_switch: 0,
            cyextv_personal_off: false,
            cyextv_modifiers: Default::default(),
            ffz_badges: Default::default(),
            lookup: Arc::new(Lookup::default()),
            whole: false,
            ready: watch::channel(false).0,
        }
    }

    #[test]
    fn v107_r1_a_thousand_joins_and_leaves_leave_nothing_behind() {
        let mut inner = Inner::default();
        inner.channels.insert("stay".into(), channel("0"));
        inner.bot_commands.insert("0".into(), Vec::new());
        for i in 1..=1000 {
            let (login, id) = (format!("c{i}"), i.to_string());
            inner.channels.insert(login.clone(), channel(&id));
            inner.bot_commands.insert(id.clone(), Vec::new());
            inner.twitch_sets.insert(("me".into(), id.clone()), (Instant::now(), Arc::default()));
            // A load that finished after its chat closed.
            inner.bot_commands.insert(format!("late{i}"), Vec::new());
            assert!(inner.forget_channel(&login).is_some());
        }
        assert_eq!(inner.channels.len(), 1);
        assert_eq!(inner.bot_commands.len(), 1);
        assert!(inner.twitch_sets.is_empty());
        assert!(inner.forget_channel("c1").is_none());
    }

    #[test]
    fn v107_r1_personal_users_stop_at_the_cap() {
        let mut inner = Inner::default();
        let n = MAX_PERSONAL_USERS + MAX_PERSONAL_USERS / 2;
        for i in 0..n {
            let (u, s) = (format!("u{i}"), format!("s{i}"));
            let set = EmoteSet::new(s.clone(), Provider::Seventv, Scope::Personal, Vec::new());
            inner.personal_sets.insert(s.clone(), Arc::new(set));
            inner.user_sets.insert(u.clone(), vec![s, "shared".into()]);
            inner.rebuild_personal(&u);
            inner.trim_personal();
            if i == 0 {
                let set = EmoteSet::new("shared", Provider::Seventv, Scope::Personal, Vec::new());
                inner.personal_sets.insert("shared".into(), Arc::new(set));
            }
        }
        let users = inner.user_sets.len();
        assert!((MAX_PERSONAL_USERS..=MAX_PERSONAL_USERS * 11 / 10).contains(&users));
        assert!(inner.personal.len() <= users);
        // Every set left belongs to a user left; the shared one stays.
        assert_eq!(inner.personal_sets.len(), users + 1);
        assert!(inner.user_sets.contains_key(&format!("u{}", n - 1)));
        assert!(!inner.user_sets.contains_key("u0"));
    }

    /// B9 A batch past the cap keeps all its own users and their set; older users go.
    #[test]
    fn b9_a_batch_past_the_cap_keeps_its_users() {
        let mut inner = Inner::default();
        for i in 0..MAX_PERSONAL_USERS {
            let (u, s) = (format!("old{i}"), format!("s{i}"));
            let set = EmoteSet::new(s.clone(), Provider::Seventv, Scope::Personal, Vec::new());
            inner.personal_sets.insert(s.clone(), Arc::new(set));
            inner.user_sets.insert(u.clone(), vec![s]);
            inner.rebuild_personal(&u);
        }
        // An old user being drawn counts as recent.
        assert!(inner.user_sets.touch("old0"));
        let batch: Vec<String> = (0..MAX_PERSONAL_USERS / 5).map(|i| format!("new{i}")).collect();
        let set = EmoteSet::new("batch", Provider::Seventv, Scope::Personal, Vec::new());
        inner.personal_sets.insert("batch".into(), Arc::new(set));
        // As `live::personal`: every user stamped first, rebuilt, then one trim.
        for u in &batch {
            inner.user_sets.get_or_default(u.clone()).push("batch".into());
        }
        for u in &batch {
            inner.rebuild_personal(u);
        }
        inner.trim_personal();
        assert_eq!(inner.user_sets.len(), MAX_PERSONAL_USERS);
        assert!(batch.iter().all(|u| inner.user_sets.contains_key(u) && inner.personal.contains_key(u)));
        assert!(inner.personal_sets.contains_key("batch"), "the batch's set isn't orphaned");
        assert!(inner.user_sets.contains_key("old0"), "drawn, so kept");
        assert!(!inner.user_sets.contains_key("old1"));
        assert!(!inner.personal_sets.contains_key("s1"), "a dropped user's own set goes too");
    }

    /// B6 A load or retry for an earlier join of the same channel finds it gone, and
    /// leaving stops the retry task.
    #[test]
    fn b6_leave_and_rejoin_starts_a_new_generation() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let mut inner = Inner::default();
            let mut first = channel("1");
            first.generation = 1;
            let (tx, rx) = tokio::sync::oneshot::channel::<()>();
            first.retry = Some(tauri::async_runtime::JoinHandle::Tokio(tokio::spawn(async move {
                let _tx = tx;
                std::future::pending::<()>().await;
            })));
            inner.channels.insert("a".into(), first);
            assert!(inner.live("a", 1).is_some());
            inner.forget_channel("a");
            assert!(rx.await.is_err(), "the retry task was stopped");
            let mut again = channel("1");
            again.generation = 2;
            inner.channels.insert("a".into(), again);
            assert!(inner.live("a", 1).is_none(), "same id, older join");
            assert!(inner.live("a", 2).is_some());
        });
    }

    fn personal_set(inner: &mut Inner, id: &str, names: &[&str]) {
        let emotes = names.iter().map(|n| cyex_emotes::Emote::new(Provider::Seventv, *n, *n)).collect();
        let set = EmoteSet::new(id, Provider::Seventv, Scope::Personal, emotes);
        inner.personal_sets.insert(id.into(), Arc::new(set));
    }

    #[test]
    fn v107_r2_users_with_the_same_sets_share_one_lookup() {
        let mut inner = Inner::default();
        personal_set(&mut inner, "event", &["a", "b"]);
        personal_set(&mut inner, "own", &["c"]);
        for i in 0..1000 {
            let u = format!("u{i}");
            let sets = if i % 2 == 0 { vec!["event".into()] } else { vec!["event".into(), "own".into()] };
            inner.user_sets.insert(u.clone(), sets);
            inner.rebuild_personal(&u);
        }
        assert_eq!(inner.personal.len(), 1000);
        assert_eq!(inner.personal_lookups.len(), 2);
        assert!(Arc::ptr_eq(&inner.personal["u0"], &inner.personal["u2"]));
        assert!(inner.personal["u1"].get("c").is_some() && inner.personal["u0"].get("c").is_none());
        // A changed set gets a fresh lookup; the stale one goes once nobody holds it.
        personal_set(&mut inner, "event", &["a", "b", "z"]);
        for i in (0..1000).step_by(2) {
            inner.rebuild_personal(&format!("u{i}"));
        }
        assert!(inner.personal["u0"].get("z").is_some());
        assert!(inner.personal["u1"].get("z").is_none());
        inner.prune_lookups();
        assert_eq!(inner.personal_lookups.len(), 2);
    }

    #[test]
    fn v114_m5_personal_sets_stop_at_the_emote_cap() {
        let mut inner = Inner::default();
        let names: Vec<String> = (0..100).map(|i| format!("e{i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        // 5.000 users with 100 emotes each: far under the user cap, far over the emote cap.
        for i in 0..5_000 {
            let (u, s) = (format!("u{i}"), format!("s{i}"));
            personal_set(&mut inner, &s, &names);
            inner.user_sets.insert(u.clone(), vec![s]);
            inner.rebuild_personal(&u);
            inner.trim_personal();
        }
        assert!(inner.personal_emotes() <= MAX_PERSONAL_EMOTES, "{}", inner.personal_emotes());
        assert!(inner.user_sets.len() >= MAX_PERSONAL_EMOTES * 9 / 10 / 100);
        assert!(inner.user_sets.contains_key("u4999") && !inner.user_sets.contains_key("u0"));
        assert_eq!(inner.personal.len(), inner.user_sets.len());
        assert_eq!(inner.personal_sets.len(), inner.user_sets.len());
        // One big set everybody has counts once: nobody goes for it.
        let mut inner = Inner::default();
        let big: Vec<String> = (0..MAX_PERSONAL_EMOTES - 10).map(|i| format!("b{i}")).collect();
        personal_set(&mut inner, "event", &big.iter().map(String::as_str).collect::<Vec<_>>());
        for i in 0..3_000 {
            let u = format!("u{i}");
            inner.user_sets.insert(u.clone(), vec!["event".into()]);
            inner.rebuild_personal(&u);
            inner.trim_personal();
        }
        assert_eq!(inner.user_sets.len(), 3_000);
    }

    #[test]
    fn v114_m34_orphan_sets_do_not_keep_the_count_over_the_cap() {
        let mut inner = Inner::default();
        let big: Vec<String> = (0..MAX_PERSONAL_EMOTES).map(|i| format!("o{i}")).collect();
        // A set nobody holds (its last user left without a prune).
        personal_set(&mut inner, "orphan", &big.iter().map(String::as_str).collect::<Vec<_>>());
        personal_set(&mut inner, "s", &["x"]);
        inner.user_sets.insert("u".into(), vec!["s".into()]);
        inner.rebuild_personal("u");
        inner.trim_personal();
        assert!(!inner.personal_sets.contains_key("orphan"));
        assert!(inner.personal_emotes() <= MAX_PERSONAL_EMOTES, "under the cap: the next batch scans nothing");
        assert!(inner.user_sets.contains_key("u") && inner.personal_sets.contains_key("s"), "held sets stay");
    }

    #[test]
    fn v107_r2_lookups_stay_bounded_under_churn() {
        let mut inner = Inner::default();
        for i in 0..5000 {
            let (u, s) = (format!("u{}", i % 50), format!("s{i}"));
            personal_set(&mut inner, &s, &["x"]);
            inner.user_sets.insert(u.clone(), vec![s.clone()]);
            inner.rebuild_personal(&u);
            inner.personal_sets.remove(&s);
        }
        assert!(inner.personal_lookups.len() <= 128, "{}", inner.personal_lookups.len());
    }
}
