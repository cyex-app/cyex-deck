//! IRC sessions: two clients per account (reader and writer, V105-06), one for anonymous
//! reading, and the tasks that route their lines to rooms.

use std::sync::Arc;

use cyex_chat::build::Me;
use cyex_chat::irc::{self, Client, Credentials, Event, Line, LinkStatus, Window};
use cyex_chat::model::{ConnStatus, Flag, NoticeKind, Restriction, RoomEvent};
use tauri::{AppHandle, Manager};
use tokio::sync::mpsc;

use super::creds::{AccountCreds, AnonCreds, WriterCreds};
use super::missed::{self, Since};
use super::unread;
use super::writer::Writer;
use super::{Chat, Identity, Inner, RoomKey, Session, account_of, mention, now_ms, queue};

/// The session for `identity`, started if needed.
pub fn ensure<'a>(app: &AppHandle, inner: &'a mut Inner, identity: &Identity) -> &'a Session {
    inner.sessions.entry(identity.clone()).or_insert_with(|| {
        let creds: Arc<dyn Credentials> = match identity {
            Identity::Anon => Arc::new(AnonCreds(app.clone())),
            Identity::Account(id) => Arc::new(AccountCreds::new(app.clone(), id.clone())),
        };
        let (tx, rx) = mpsc::unbounded_channel();
        let (client, task) = Client::new(creds, connect(app, identity), tx);
        tauri::async_runtime::spawn(task);
        tauri::async_runtime::spawn(pump(app.clone(), identity.clone(), rx));
        // V105-06 Sends go out on a second connection that joins nothing.
        let writer = match identity {
            Identity::Anon => None,
            Identity::Account(id) => {
                let (wtx, wrx) = mpsc::unbounded_channel();
                let creds = Arc::new(WriterCreds(AccountCreds::new(app.clone(), id.clone())));
                let (wclient, wtask) = Client::new(creds, connect(app, identity), wtx);
                tauri::async_runtime::spawn(wtask);
                let writer = Arc::new(Writer::new(wclient));
                tauri::async_runtime::spawn(pump_writer(app.clone(), identity.clone(), writer.clone(), wrx));
                Some(writer)
            }
        };
        Session {
            client,
            writer,
            sends: Window::sends(),
        }
    })
}

/// Twitch's chat server, or (L131, test builds with the mock sign-in) the chat mock for accounts.
pub(super) fn connect(app: &AppHandle, identity: &Identity) -> irc::Connect {
    #[cfg(feature = "mocks")]
    if matches!(identity, Identity::Account(_))
        && let Some(mock) = super::chat_mock::irc(app)
    {
        return mock;
    }
    #[cfg(not(feature = "mocks"))]
    let _ = (app, identity);
    irc::tls()
}

/// Sessions Twitch refused log in again, e.g. after the account signed in anew.
pub fn retry_refused(app: &AppHandle) {
    let Some(chat) = app.try_state::<Chat>() else { return };
    let inner = chat.lock();
    for (identity, session) in &inner.sessions {
        let refused = inner
            .rooms
            .iter()
            .any(|((id, _), e)| id == identity && e.room.status == ConnStatus::AuthFailed)
            // V118-21 The miner's chats alone keep no status: it asks anew.
            || !inner.rooms.keys().any(|(id, _)| id == identity);
        if refused {
            session.client.reconnect();
        }
        // V105-06 The writer can be refused alone, with every chat still joined.
        if let Some(w) = &session.writer {
            if refused {
                w.client.reconnect();
            } else {
                w.retry();
            }
        }
    }
}

async fn pump(app: AppHandle, identity: Identity, mut rx: mpsc::UnboundedReceiver<Event>) {
    while let Some(event) = rx.recv().await {
        match event {
            Event::Status(s) => link_status(&app, &identity, s),
            Event::Line(raw) => line(&app, &identity, &raw),
            Event::Joining(channels) => joining(&app, &identity, channels),
        }
    }
}

/// V105-06 The writer's lines (USERSTATE and NOTICE after a send) go to the rooms like the
/// reader's; its link only decides whether sending is possible.
async fn pump_writer(app: AppHandle, identity: Identity, writer: Arc<Writer>, mut rx: mpsc::UnboundedReceiver<Event>) {
    while let Some(event) = rx.recv().await {
        match event {
            Event::Status(s) => writer.set(s),
            Event::Line(raw) => {
                // An untargeted NOTICE on the writer says nothing about our chats.
                if !Line::parse(&raw).is_some_and(|l| for_every_room(&l)) {
                    line(&app, &identity, &raw)
                }
            }
            Event::Joining(_) => {}
        }
    }
}

/// V105-05 How long Twitch gets to confirm a JOIN. It answers within a second; over the
/// account's chat limit it may stay silent.
const JOIN_ANSWER: std::time::Duration = std::time::Duration::from_secs(20);

/// V105-05 Our JOINs went out: an account's chats Twitch hasn't confirmed by then count
/// as refused. Anonymous chats have no limit.
fn joining(app: &AppHandle, identity: &Identity, channels: Vec<String>) {
    if matches!(identity, Identity::Anon) {
        return;
    }
    let stamp = now_ms();
    {
        let chat = app.state::<Chat>();
        let mut inner = chat.lock();
        for c in &channels {
            if let Some(e) = inner.rooms.get_mut(&(identity.clone(), c.clone())) {
                e.join_sent = Some(stamp);
            }
        }
    }
    let (app, identity) = (app.clone(), identity.clone());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(JOIN_ANSWER).await;
        unanswered(&app, &identity, &channels, stamp);
    });
}

/// The chats of `channels` still waiting on the JOIN sent at `stamp` ask once more; the
/// second silence marks them not joined (V109-F80: not the join limit).
fn unanswered(app: &AppHandle, identity: &Identity, channels: &[String], stamp: i64) {
    let chat = app.state::<Chat>();
    let mut inner = chat.lock();
    let now = now_ms();
    let mut any = false;
    let mut again = Vec::new();
    for c in channels {
        let Some(e) = inner.rooms.get_mut(&(identity.clone(), c.clone())) else { continue };
        // Sent again since (a reconnect): that JOIN has its own wait.
        if e.join_sent != Some(stamp) {
            continue;
        }
        if !e.join_retried && e.room.waiting() {
            e.join_retried = true;
            again.push(c.clone());
            continue;
        }
        let events = e.room.join_unanswered(now);
        if events.is_empty() {
            continue;
        }
        eprintln!("chat: no answer to JOIN #{c} twice, not joined");
        queue(e, events, &chat.wake);
        reload_failed(e, &chat.wake);
        any = true;
    }
    if let Some(session) = inner.sessions.get(identity) {
        for c in &again {
            eprintln!("chat: no answer to JOIN #{c} in 20 s, asking again");
            session.client.rejoin(c);
        }
    }
    drop(inner);
    if any {
        crate::connections::notify(app);
    }
}

fn link_status(app: &AppHandle, identity: &Identity, link: LinkStatus) {
    // V110-U65 Connection health: each drop of an IRC link.
    if matches!(link, LinkStatus::Reconnecting | LinkStatus::AuthFailed) {
        let who = match identity {
            Identity::Anon => "anon".to_owned(),
            Identity::Account(id) => {
                crate::auth::accounts(app).list.iter().find(|a| a.user_id == *id).map_or_else(|| id.clone(), |a| a.login.clone())
            }
        };
        let why = if link == LinkStatus::AuthFailed { "sign-in refused" } else { "dropped" };
        cyex_core::health::note(&format!("IRC {who}"), why);
    }
    let chat = app.state::<Chat>();
    let mut inner = chat.lock();
    let now = now_ms();
    let mut moved = false;
    for ((id, _), entry) in inner.rooms.iter_mut() {
        if id != identity {
            continue;
        }
        // V105-05 A JOIN in flight died with the link: the 20 s wait isn't Twitch's answer.
        if matches!(link, LinkStatus::Reconnecting | LinkStatus::AuthFailed) {
            entry.join_sent = None;
            entry.join_retried = false;
        }
        let status = match link {
            // A fresh connect alone doesn't clear the warning; Twitch's JOIN echo does (V105-05).
            LinkStatus::Connecting if entry.room.status == ConnStatus::Refused => continue,
            // Rooms count as joined once Twitch confirms the JOIN.
            LinkStatus::Connected => continue,
            LinkStatus::Connecting if entry.room.status == ConnStatus::Joined => ConnStatus::Reconnecting,
            LinkStatus::Connecting => continue,
            LinkStatus::Reconnecting => ConnStatus::Reconnecting,
            LinkStatus::AuthFailed => ConnStatus::AuthFailed,
        };
        if status == ConnStatus::Reconnecting {
            entry.room.lost(now);
        }
        moved |= entry.room.status == ConnStatus::Refused;
        let events = entry.room.set_status(status, now);
        queue(entry, events, &chat.wake);
        reload_failed(entry, &chat.wake);
    }
    drop(inner);
    // V105-05 A refused chat that lost its link isn't refused anymore: the counter follows.
    if moved {
        crate::connections::notify(app);
    }
}

/// V109-F81 Joins a chat that isn't in (banned and now maybe not, unanswered, refused) once
/// more. `only_banned`: just a chat Twitch kept from the account for a ban (the ban may
/// have ended). True when a JOIN went out.
pub fn rejoin(app: &AppHandle, key: &RoomKey, only_banned: bool) -> bool {
    let chat = app.state::<Chat>();
    let mut inner = chat.lock();
    let Some(e) = inner.rooms.get_mut(key) else { return false };
    let stuck = match e.room.status {
        ConnStatus::Banned => true,
        ConnStatus::NoAnswer | ConnStatus::Refused | ConnStatus::Connecting => !only_banned,
        _ => false,
    };
    if !stuck {
        return false;
    }
    e.join_retried = false;
    e.forced_at = now_ms();
    let was_refused = e.room.status == ConnStatus::Refused;
    let events = e.room.set_status(ConnStatus::Connecting, now_ms());
    queue(e, events, &chat.wake);
    if let Some(session) = inner.sessions.get(&key.0) {
        session.client.rejoin(&key.1);
    }
    drop(inner);
    if was_refused {
        crate::connections::notify(app);
    }
    true
}

/// V109-F81 The account's chats of `channel_id` that a ban kept out, joined again.
pub fn rejoin_banned(app: &AppHandle, account: &str, channel_id: &str) {
    let keys: Vec<RoomKey> = app
        .state::<Chat>()
        .lock()
        .rooms
        .iter()
        .filter(|((id, _), e)| {
            matches!(id, Identity::Account(a) if a == account)
                && e.room.status == ConnStatus::Banned
                && e.room.state.channel_id.as_deref() == Some(channel_id)
        })
        .map(|(k, _)| k.clone())
        .collect();
    for k in keys {
        rejoin(app, &k, true);
    }
}

/// V111-08 A real rejoin of one room: it leaves and joins again on its own connection (a link
/// that is down or refused connects anew instead), whatever its status, so a room Twitch
/// stopped sending to (an account banned while in it), a banned or timed-out one, or a stuck
/// one gets Twitch's fresh answer: the JOIN echo (in; the standing is read again), `msg_banned`
/// (banned, read anonymously, M28) or nothing (not in). What was said since it last heard
/// anyone fills from history once it's in. `reload` (F5): the answer says "Chat reloaded.",
/// after the fill, or that it couldn't. False: no such room.
pub fn force_rejoin(app: &AppHandle, key: &RoomKey, reload: bool) -> bool {
    let chat = app.state::<Chat>();
    let mut inner = chat.lock();
    let Some(e) = inner.rooms.get_mut(key) else { return false };
    let now = now_ms();
    let before = e.room.status;
    e.reload |= reload;
    e.forced_at = now;
    e.join_retried = false;
    let events = e.room.rejoin(now);
    queue(e, events, &chat.wake);
    let client = ensure(app, &mut inner, &key.0).client.clone();
    if matches!(before, ConnStatus::Reconnecting | ConnStatus::AuthFailed) {
        client.reconnect();
    } else {
        client.part(&key.1);
        client.join(&key.1);
    }
    drop(inner);
    if before == ConnStatus::Refused {
        crate::connections::notify(app);
    }
    true
}

/// V111-08 An automatic rejoin, at most once a minute per room (`alive::may_force`).
pub fn auto_rejoin(app: &AppHandle, key: &RoomKey, why: &str) {
    {
        let chat = app.state::<Chat>();
        let inner = chat.lock();
        let Some(e) = inner.rooms.get(key) else { return };
        if !super::alive::may_force(e.forced_at, now_ms()) {
            return;
        }
    }
    eprintln!("chat: rejoining #{} ({why})", key.1);
    force_rejoin(app, key, false);
}

const RELOADED: &str = "Chat reloaded.";
const RELOAD_FAILED: &str = "Couldn’t rejoin this chat.";

/// V111-08 What a reload's answer says: nothing while it still waits.
fn reload_answer(status: ConnStatus) -> Option<&'static str> {
    match status {
        ConnStatus::Connecting | ConnStatus::Reconnecting => None,
        ConnStatus::Joined | ConnStatus::Banned => Some(RELOADED),
        _ => Some(RELOAD_FAILED),
    }
}

/// V111-08 The reload's answer once Twitch gave one, taken.
fn take_reload(e: &mut super::Entry) -> Option<&'static str> {
    let note = if e.reload { reload_answer(e.room.status) } else { None };
    if note.is_some() {
        e.reload = false;
    }
    note
}

/// V111-08 A reload that ended up not in says so at once.
fn reload_failed(e: &mut super::Entry, wake: &tokio::sync::Notify) {
    if let Some(note) = take_reload(e) {
        let ev = e.room.system(NoticeKind::Info, note, now_ms());
        queue(e, [ev], wake);
    }
}

/// Our own JOIN: the account's login, or the anonymous `justinfan…` nick. With C37 on,
/// other people's come in too.
fn own(me: Option<&Me>, nick: &str) -> bool {
    match me {
        Some(m) => m.login.eq_ignore_ascii_case(nick),
        None => nick.starts_with("justinfan"),
    }
}

/// V105-05 A NOTICE aimed at no single chat (`*`, `#jtv`). Chatterino shows these in every
/// channel (IrcMessageHandler::handleNoticeMessage); here they go to every chat of the account.
fn for_every_room(line: &Line<'_>) -> bool {
    line.command == "NOTICE" && matches!(line.channel(), None | Some("jtv"))
}

fn line(app: &AppHandle, identity: &Identity, raw: &str) {
    let Some(line) = Line::parse(raw) else { return };
    if for_every_room(&line) {
        // Anonymous chats are never refused; their untargeted notices stay dropped.
        if matches!(identity, Identity::Account(_)) {
            eprintln!("chat: notice for every chat: {raw}");
            let logins: Vec<String> = app
                .state::<Chat>()
                .lock()
                .rooms
                .keys()
                .filter(|(i, _)| i == identity)
                .map(|(_, l)| l.clone())
                .collect();
            for login in &logins {
                room_line(app, identity, login, &line, raw);
            }
        }
        return;
    }
    let Some(channel) = line.channel() else { return };
    // V118-21 Only the miner sits here: the line goes nowhere, also not to Global mentions (those find
    // it as in any channel without a tab).
    if app.state::<Chat>().lock().sits(&(identity.clone(), channel.to_owned())) {
        return;
    }
    // V110-M28 The anonymous connection also feeds the banned rooms that read through it.
    if matches!(identity, Identity::Anon) {
        mirror(app, channel, &line, raw);
    }
    room_line(app, identity, channel, &line, raw);
    // V111-12 Global mentions in open chats come straight from IRC; the firehose copy drops.
    if line.command == "PRIVMSG" {
        super::global::irc_line(app, raw);
    }
}

/// V110-T05 Test builds only: a raw incoming line from the chat injector, into every open
/// room of the channel by the same path as a line off the wire.
#[cfg(feature = "mocks")]
pub(super) fn inject(app: &AppHandle, channel: &str, raw: &str) {
    let Some(line) = Line::parse(raw) else { return };
    let ids: Vec<Identity> =
        app.state::<Chat>().lock().rooms.keys().filter(|(_, c)| c == channel).map(|(i, _)| i.clone()).collect();
    for id in &ids {
        room_line(app, id, channel, &line, raw);
    }
    if line.command == "PRIVMSG" {
        super::global::irc_line(app, raw);
    }
}

/// V110-M28 What a room's anonymous mirror does after a status change.
#[derive(Debug, PartialEq, Eq)]
enum Mirror {
    Start,
    Stop,
}

/// V110-M28 Whether a room starts or stops reading through the anonymous connection. Starts
/// when Twitch keeps the chat from the account for a ban and the setting is on; stops once
/// the account is in (or the setting is off). Trying to get back in (`Connecting`,
/// `Reconnecting`) keeps it, so a failed rejoin leaves no gap. V111-40 `held`: banned while
/// in, so it starts (and stays) while IRC still says joined.
fn mirror_step(account: bool, status: ConnStatus, mirrored: bool, read: bool, held: bool) -> Option<Mirror> {
    if !account {
        return None;
    }
    match (mirrored, status) {
        (false, ConnStatus::Banned) if read => Some(Mirror::Start),
        (false, ConnStatus::Joined) if read && held => Some(Mirror::Start),
        (true, _) if !read => Some(Mirror::Stop),
        (true, ConnStatus::Banned | ConnStatus::Connecting | ConnStatus::Reconnecting) => None,
        (true, ConnStatus::Joined) if held => None,
        (true, _) => Some(Mirror::Stop),
        _ => None,
    }
}

/// V110-M28 Puts the room's anonymous mirror right for its status. The anonymous join doesn't
/// count toward the account's chat limit (`joining` skips it).
pub(super) fn sync_mirror(app: &AppHandle, inner: &mut Inner, key: &RoomKey) {
    let read = app.state::<Chat>().read_banned.load(std::sync::atomic::Ordering::Relaxed);
    let Some(e) = inner.rooms.get_mut(key) else { return };
    match mirror_step(matches!(key.0, Identity::Account(_)), e.room.status, e.mirror, read, e.ban_hold) {
        Some(Mirror::Start) => {
            eprintln!("chat: reading #{} anonymously (banned)", key.1);
            e.mirror = true;
            ensure(app, inner, &Identity::Anon).client.join(&key.1);
        }
        Some(Mirror::Stop) => {
            e.mirror = false;
            release_anon(inner, &key.1);
        }
        None => {}
    }
}

/// V110-M28 The setting changed: every account room settles.
pub(super) fn resync_mirrors(app: &AppHandle) {
    let Some(chat) = app.try_state::<Chat>() else { return };
    let mut inner = chat.lock();
    let keys: Vec<RoomKey> = inner.rooms.keys().cloned().collect();
    for k in &keys {
        sync_mirror(app, &mut inner, k);
    }
}

/// V110-M28 A banned room reads `channel` through the anonymous connection.
pub(super) fn mirrored_here(inner: &Inner, channel: &str) -> bool {
    inner.rooms.iter().any(|((_, c), e)| e.mirror && c == channel)
}

/// V110-F53 Nothing reads through the anonymous connection: no anonymous room and no mirror.
pub(super) fn anon_idle(inner: &Inner) -> bool {
    idle_without(inner.rooms.iter().map(|((i, _), e)| (i, e.mirror)))
}

/// `rooms` as (identity, is a mirror).
fn idle_without<'a>(mut rooms: impl Iterator<Item = (&'a Identity, bool)>) -> bool {
    !rooms.any(|(i, mirror)| mirror || matches!(i, Identity::Anon))
}

/// V110-M28 A mirror ended: the anonymous connection leaves the channel unless an anonymous
/// room or another mirror still needs it, and stops when it has nothing left.
pub(super) fn release_anon(inner: &mut Inner, channel: &str) {
    let anon_room = inner.rooms.keys().any(|(i, c)| matches!(i, Identity::Anon) && c == channel);
    if !anon_room
        && !mirrored_here(inner, channel)
        && let Some(s) = inner.sessions.get(&Identity::Anon)
    {
        s.client.part(channel);
    }
    if anon_idle(inner) && let Some(s) = inner.sessions.remove(&Identity::Anon) {
        s.client.stop();
    }
}

/// V110-M28 Routes a line from the anonymous connection into the banned rooms of `channel`.
fn mirror(app: &AppHandle, channel: &str, line: &Line<'_>, raw: &str) {
    // Its own join and part (and other anonymous readers') say nothing.
    if matches!(line.command, "JOIN" | "PART") && line.nick().starts_with("justinfan") {
        return;
    }
    let to: Vec<Identity> = app
        .state::<Chat>()
        .lock()
        .rooms
        .iter()
        .filter(|((i, c), e)| e.mirror && c == channel && matches!(i, Identity::Account(_)))
        .map(|((i, _), _)| i.clone())
        .collect();
    for id in &to {
        room_line(app, id, channel, line, raw);
    }
}

fn room_line(app: &AppHandle, identity: &Identity, channel: &str, line: &Line<'_>, raw: &str) {
    let emotes = crate::emotes::room(app, account_of(identity), channel);
    let chat = app.state::<Chat>();
    let mut inner = chat.lock();
    let key = (identity.clone(), channel.to_owned());
    let Some(entry) = inner.rooms.get_mut(&key) else { return };
    // V105-05 The counter changes when a chat turns refused or gets in after all.
    let was_refused = entry.room.status == ConnStatus::Refused;
    // Twitch's answer to a JOIN past the limit isn't documented: keep what it says before
    // a JOIN is confirmed. NOTICEs carry no tokens.
    if line.command == "NOTICE" && entry.room.status != ConnStatus::Joined && matches!(identity, Identity::Account(_)) {
        eprintln!("chat: before joining #{channel}: {raw}");
    }

    if line.command == "JOIN" && own(entry.room.me(), line.nick()) {
        entry.join_sent = None;
        entry.join_retried = false;
        entry.ban_hold = false;
        let events = entry.room.set_status(ConnStatus::Joined, now_ms());
        queue(entry, events, &chat.wake);
        let gap = entry.room.take_gap(now_ms());
        let note = take_reload(entry);
        sync_mirror(app, &mut inner, &key);
        drop(inner);
        if was_refused {
            crate::connections::notify(app);
        }
        if gap.is_some() {
            // V108-C31 FFZ has no live feed: read its room again after a drop.
            crate::emotes::ffz_after_reconnect(app, channel);
        }
        after_answer(app, key, gap, note);
        return;
    }
    // V111-08 Our own PART: the one a forced rejoin sent says nothing. Twitch parting an
    // account that thinks it's in means it stopped sending this chat: join again.
    if line.command == "PART" && matches!(identity, Identity::Account(_)) && own(entry.room.me(), line.nick()) {
        let dropped = entry.room.status == ConnStatus::Joined;
        drop(inner);
        if dropped {
            auto_rejoin(app, &key, "Twitch parted us");
        }
        return;
    }
    // C37 Lines asked for before the setting went off, until the next connect. V108-C02 Each
    // kind has its own setting, and crowded chats show neither.
    if !super::presence_shown(app, &chat, line.command, channel) {
        return;
    }
    let role_before = entry.room.role();
    let id_before = entry.room.state.channel_id.is_some();
    let was_joined = entry.room.status == ConnStatus::Joined;
    let events = entry.room.handle_line(line, now_ms(), &emotes);
    // V111-08 Banned while in: Twitch keeps the account joined but stops sending it this
    // chat. A rejoin makes it say so (`msg_banned`) and the chat reads anonymously (M28).
    let banned_in = was_joined
        && matches!(identity, Identity::Account(_))
        && events.iter().any(|e| matches!(e, RoomEvent::Restricted { how: Restriction::Banned }));
    // V111-40 The anonymous read starts right away (`sync_mirror` below); what's said until
    // its first line is a gap the rejoin's answer fills.
    if banned_in {
        entry.ban_hold = true;
        entry.room.deaf_since_heard(now_ms());
    }
    let refused = entry.room.status == ConnStatus::Refused;
    let role = entry.room.role();
    // V111-17 ROOMSTATE comes after USERSTATE: a mod room that only now knows its channel id
    // starts its mod feed now (a feed needs the id; nothing else would ask again).
    let id_learned = !id_before && entry.room.state.channel_id.is_some() && role.is_some();
    // V118-21 The id Twitch says on joining: the chat's emotes needn't wait for the catalog.
    let found = if line.command == "ROOMSTATE" { entry.room.state.channel_id.clone() } else { None };
    // U9 Only rooms no view shows on screen collect news (V116-01: a sleeping tab's view doesn't).
    let lit = entry.note_news(&events);
    let own: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            RoomEvent::Message { message } if message.has(Flag::Own) && !message.has(Flag::History) => {
                Some(message.clone())
            }
            _ => None,
        })
        .collect();
    let outcomes = entry.room.take_outcomes();
    // V108-N25 Spikes and events this line made.
    let moments = entry.room.take_moments();
    // V115-ST11 Sends Twitch confirmed, for watch stats (an atomic read while they're off).
    let sent = crate::stats::chat::confirmed(app, &mut entry.room, &emotes);
    let live: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            RoomEvent::Message { message } if !message.has(Flag::History) => Some(message.clone()),
            _ => None,
        })
        .collect();
    super::record::events(app, &key, &events);
    let moderated = events
        .iter()
        .any(|e| matches!(e, RoomEvent::Delete { .. } | RoomEvent::ClearUser { .. }))
        .then(|| events.clone());
    queue(entry, events, &chat.wake);
    sync_mirror(app, &mut inner, &key);
    // V111-08 A forced rejoin answered with the ban: the anonymous read fills what was missed.
    let (gap, note) = match inner.rooms.get_mut(&key) {
        Some(e) => {
            let gap = if e.room.status == ConnStatus::Banned && e.mirror { e.room.take_gap(now_ms()) } else { None };
            (gap, take_reload(e))
        }
        None => (None, None),
    };
    drop(inner);
    // V119-16 What they wear on cyex.tv is read again if it may be old.
    crate::emotes::spoke(app, live.iter().filter_map(|m| m.sender_id()));
    if let Some(id) = found
        && let Some(generation) = chat.channels.generation(channel)
    {
        chat.channels.known(app, channel, generation, &id);
    }
    if gap.is_some() || note.is_some() {
        after_answer(app, key.clone(), gap, note);
    }
    if banned_in {
        let (app, key) = (app.clone(), key.clone());
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(BAN_SETTLE).await;
            auto_rejoin(&app, &key, "banned while in");
        });
    }

    if refused != was_refused {
        crate::connections::notify(app);
    }
    // V102-21 A role change here: mod feeds (1.46) and every window.
    if (role != role_before || id_learned) && let Identity::Account(_) = identity {
        super::roles::changed(app);
    }
    if !moments.is_empty() {
        super::moments::announce(app, channel, moments);
    }
    let rules = super::rules::current(app);
    let muted = rules.muted(channel);
    // V114-37 Subs, raids, Bits and the like also go to the Activity feed (V118-30 not what someone
    // with ignored highlights typed).
    for m in live.iter().filter(|m| !rules.ignored_line(m)) {
        crate::feeds::activity::seen(app, channel, m, &rules);
    }
    for (m, outcome) in outcomes {
        // V118-07 Only a chat the user has open (never a room only the miner sits in).
        if outcome.pings() && !muted && super::ping::chat(app, channel) {
            mention::notify(app, channel, &m, &outcome, false);
            // V117-16 Its Global mentions copy still shows, but doesn't ping again.
            super::global::chat_pinged(app, &m.id);
        }
        if !outcome.routes.is_empty() {
            super::feeds::route(app, channel, &m, &outcome.routes);
        }
    }
    if let Some(events) = moderated {
        super::feeds::moderate(app, channel, &events);
    }
    if !live.is_empty() {
        super::translate::auto(app, &key, &live);
        for m in &live {
            super::run::automate(app, &key, m);
        }
    }
    for m in own {
        crate::emotes::record_usage(app, &m.body);
    }
    if let Some(sent) = sent {
        crate::stats::chat::sent(app, identity, channel, sent);
    }
    if lit.is_some() {
        unread::tell(app, &key);
    }
}

/// V111-08 How long Twitch gets to settle a ban before the rejoin asks it.
const BAN_SETTLE: std::time::Duration = std::time::Duration::from_secs(2);

/// V111-08 After Twitch answered a JOIN: the gap fills, then a reload says how it went.
fn after_answer(app: &AppHandle, key: RoomKey, gap: Option<(i64, i64, u32)>, note: Option<&'static str>) {
    match gap {
        Some(span) => fill_gap(app.clone(), key, span, note),
        None => {
            if let Some(n) = note {
                say(app, &key, n);
            }
        }
    }
}

/// C24 Fetches what was said while the connection was gone and puts it in by time.
/// V108-C01 Also what was said while the room was parked. V111-08 `then`: said once it's in.
fn fill_gap(app: AppHandle, key: RoomKey, span: (i64, i64, u32), then: Option<&'static str>) {
    let history = app.state::<crate::settings::Settings>().read::<cyex_settings::schema::Chat>(cyex_settings::Partition::Chat).history;
    if !history {
        say(&app, &key, cyex_chat::GAP_NOTE);
        if let Some(n) = then {
            say(&app, &key, n);
        }
        return;
    }
    tauri::async_runtime::spawn(async move {
        fill(app.clone(), key.clone(), span).await;
        if let Some(n) = then {
            say(&app, &key, n);
        }
    });
}

async fn fill(app: AppHandle, key: RoomKey, (after, before, limit): (i64, i64, u32)) {
    {
        let http = app.state::<crate::auth::Auth>().http.clone();
        // V108-C01 A chat on screen (a tab just reopened) doesn't wait behind hidden ones.
        let lane = super::shown::lane(&app, &key.1);
        // A parked room that came back gets its emotes again meanwhile; the fetch doesn't
        // wait for them (V108-C01).
        let fetch = async {
            #[cfg(feature = "mocks")]
            if let Some(lines) = super::chat_mock::history(&app, &key.1, limit, Some((after, before))).await {
                return Ok((lines, false));
            }
            cyex_twitch::recent::recent_between(&http, &key.1, after, before, limit, lane).await
        };
        let ready = crate::emotes::ready(&app, &key.1, std::time::Duration::from_secs(4));
        let (got, ()) = tokio::join!(fetch, ready);
        let (lines, recovering) = match got {
            Ok(got) => got,
            Err(e) => {
                eprintln!("chat: couldn't fill the gap in {}: {}", key.1, e.describe("recent-messages"));
                // S2 Like the first history (C35), logs.cyex.app stands in (unless turned off, V111-09).
                let logs = if logs_allowed(&app) { gap_from_logs(&http, &key.1, after, before, limit).await } else { None };
                match logs {
                    Some(lines) => (lines, false),
                    None => {
                        if let Some(note) = gap_failed_note(&e) {
                            say(&app, &key, note);
                        }
                        unfilled(&app, &key, after);
                        return;
                    }
                }
            }
        };
        let emotes = crate::emotes::room(&app, account_of(&key.0), &key.1);
        let chat = app.state::<Chat>();
        let mut inner = chat.lock();
        let Some(entry) = inner.rooms.get_mut(&key) else {
            // V108-C01 Closed meanwhile: the parked room takes the lines.
            let Some(room) = inner.parked.get_mut(&key) else { return };
            room.fill_gap(&lines, now_ms(), &emotes);
            let copies = room.take_copies();
            super::park::enforce(&mut inner);
            drop(inner);
            missed::route(&app, &key.1, &lines, copies, Since::Gap { after, before });
            return;
        };
        let messages = entry.room.fill_gap(&lines, now_ms(), &emotes);
        let copies = entry.room.take_copies();
        if !messages.is_empty() {
            queue(entry, [RoomEvent::Gap { messages }], &chat.wake);
        }
        // V114-M1 A load can push the hidden chats over the line budget.
        super::park::enforce(&mut inner);
        drop(inner);
        // V119-25 Mentions said meanwhile were missed too.
        missed::route(&app, &key.1, &lines, copies, Since::Gap { after, before });
        if cyex_chat::gap_may_miss(true, limit, lines.len(), recovering) {
            say(&app, &key, cyex_chat::GAP_NOTE);
        }
    }
}

/// V111-09 logs.cyex.app may stand in for the history service (on by default).
fn logs_allowed(app: &AppHandle) -> bool {
    app.state::<crate::settings::Settings>()
        .read::<cyex_settings::schema::Chat>(cyex_settings::Partition::Chat)
        .history_from_logs
}

/// S2 The gap's lines from logs.cyex.app; `None` when it has none or can't be reached.
async fn gap_from_logs(http: &cyex_twitch::Http, login: &str, after: i64, before: i64, limit: u32) -> Option<Vec<String>> {
    let from = cyex_twitch::clock::rfc3339(after / 1000);
    let to = cyex_twitch::clock::rfc3339(before / 1000 + 1);
    cyex_twitch::logs::channel_lines(http, login, limit, &from, &to)
        .await
        .ok()
        .filter(|l| !l.is_empty())
}

/// S2 What a failed gap fill says in chat. Nothing when the service never serves this
/// channel: its first history already said so, and every reopen (a parked room, V108-C01)
/// or reconnect would repeat it. "While disconnected" was wrong for a reopened chat.
fn gap_failed_note(e: &cyex_twitch::Error) -> Option<&'static str> {
    (!cyex_twitch::recent::lasting(e)).then_some("Couldn’t load what was missed")
}

/// V108-C01 A failed fill of a room closed meanwhile: restored, it asks for the span again.
fn unfilled(app: &AppHandle, key: &RoomKey, after: i64) {
    if let Some(room) = app.state::<Chat>().lock().parked.get_mut(key) {
        room.unfilled(after);
    }
}

/// C35 How far back history from logs.cyex.app may go.
const LOGS_HISTORY_SECS: i64 = 24 * 3600;

/// C1 Fetches up to `limit` recent messages in the background and adds them above the
/// live ones. C35 Where the history service has none, logs.cyex.app stands in.
/// V108-C01 Dropped if the room was closed and opened again meanwhile (`epoch`).
pub fn load_history(app: AppHandle, key: RoomKey, limit: u32, epoch: u64) {
    tauri::async_runtime::spawn(async move {
        let http = app.state::<crate::auth::Auth>().http.clone();
        // V108-C01 Hidden or shown, a chat loads all its history lines (Chatterino's way);
        // hidden ones wait in the slower lane.
        let lane = super::shown::lane(&app, &key.1);
        // V114-M1 A chat no view shows loads what it keeps hidden; shown, it refills.
        // V114-M32 Only under budget pressure: with few chats a hidden one loads it all.
        let small = {
            let chat = app.state::<Chat>();
            let inner = chat.lock();
            let hidden = inner.rooms.get(&key).is_some_and(|e| e.views.is_empty());
            hidden && !cyex_chat::budget::history_fits(inner.rooms.len(), super::park::held_lines(&inner), limit as usize)
        };
        let asked = cyex_chat::history_ask(limit as usize, small);
        let lines = fetch_history(&app, &http, &key, asked as u32, lane).await;
        let emotes = crate::emotes::room(&app, account_of(&key.0), &key.1);
        let (refill, copies, since) = {
            let chat = app.state::<Chat>();
            let mut inner = chat.lock();
            let Some(entry) = inner.rooms.get_mut(&key).filter(|e| e.epoch == epoch) else { return };
            if let Some(lines) = &lines {
                entry.history = true;
                let hidden = entry.views.is_empty();
                let messages = entry.room.first_history(lines, asked, limit as usize, hidden, now_ms(), &emotes);
                if !messages.is_empty() {
                    queue(entry, [RoomEvent::History { messages }], &chat.wake);
                }
            }
            // V107-M1 Only now may a refill run: it starts above these lines.
            entry.loaded = true;
            let refill = super::refill::first_history_in(&entry.room, !entry.views.is_empty());
            let copies = entry.room.take_copies();
            let since = Since::Start { live_from: entry.room.live_from() };
            super::park::enforce(&mut inner);
            (refill, copies, since)
        };
        // V119-25 Mentions in it go to their feeds.
        if let Some(lines) = &lines {
            missed::route(&app, &key.1, lines, copies, since);
        }
        if refill {
            super::refill::start(&app, key);
        }
    });
}

/// C1 Up to `limit` history lines; logs.cyex.app stands in where the service has none
/// (C35). `None`: neither had any, said in chat.
async fn fetch_history(
    app: &AppHandle,
    http: &cyex_twitch::Http,
    key: &RoomKey,
    limit: u32,
    lane: cyex_twitch::pace::Lane,
) -> Option<Vec<String>> {
    #[cfg(feature = "mocks")]
    if let Some(lines) = super::chat_mock::history(app, &key.1, limit, None).await {
        return Some(lines);
    }
    let other = match cyex_twitch::recent::recent_messages(http, &key.1, limit, lane).await {
        Ok(lines) if !lines.is_empty() => return Some(lines),
        other => other,
    };
    if !logs_allowed(app) {
        if let Err(e) = other {
            say(app, key, &cyex_twitch::recent::unavailable(&e));
        }
        return None;
    }
    let now = now_ms() / 1000;
    let from = cyex_twitch::clock::rfc3339(now - LOGS_HISTORY_SECS);
    let to = cyex_twitch::clock::rfc3339(now);
    match cyex_twitch::logs::channel_lines(http, &key.1, limit, &from, &to).await {
        Ok(lines) if !lines.is_empty() => {
            say(app, key, "Chat history from logs.cyex.app");
            Some(lines)
        }
        _ => {
            if let Err(e) = other {
                eprintln!("chat: no history for {}: {}", key.1, e.describe("recent-messages"));
                say(app, key, &cyex_twitch::recent::unavailable(&e));
            }
            None
        }
    }
}

/// V101-32 A line of ours in a room that's still open.
fn say(app: &AppHandle, key: &RoomKey, text: &str) {
    let chat = app.state::<Chat>();
    let mut inner = chat.lock();
    let Some(entry) = inner.rooms.get_mut(key) else { return };
    let ev = entry.room.system(NoticeKind::Info, text, now_ms());
    queue(entry, [ev], &chat.wake);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v110_m28_a_banned_room_reads_anonymously_until_it_is_let_in() {
        use ConnStatus::*;
        // Starts on the ban, only with the setting on and only for an account.
        assert_eq!(mirror_step(true, Banned, false, true, false), Some(Mirror::Start));
        assert_eq!(mirror_step(true, Banned, false, false, false), None);
        assert_eq!(mirror_step(false, Banned, false, true, false), None);
        assert_eq!(mirror_step(true, Joined, false, true, false), None);
        // Trying to get back in keeps it; being in, or the setting going off, ends it.
        for s in [Banned, Connecting, Reconnecting] {
            assert_eq!(mirror_step(true, s, true, true, false), None, "{s:?}");
        }
        assert_eq!(mirror_step(true, Joined, true, true, false), Some(Mirror::Stop));
        assert_eq!(mirror_step(true, AuthFailed, true, true, false), Some(Mirror::Stop));
        assert_eq!(mirror_step(true, Banned, true, false, false), Some(Mirror::Stop));
        // V111-40 Banned while in: starts while IRC still says joined, and stays until the
        // account's JOIN echo ends the hold.
        assert_eq!(mirror_step(true, Joined, false, true, true), Some(Mirror::Start));
        assert_eq!(mirror_step(true, Joined, false, false, true), None);
        assert_eq!(mirror_step(true, Joined, true, true, true), None);
        assert_eq!(mirror_step(true, Joined, true, false, true), Some(Mirror::Stop));
        assert_eq!(mirror_step(false, Joined, false, true, true), None);
    }

    #[test]
    fn v110_f53_the_anonymous_connection_stays_for_a_mirror() {
        let acc = Identity::Account("1".into());
        assert!(idle_without([(&acc, false)].into_iter()));
        assert!(!idle_without([(&acc, true)].into_iter()), "a banned room reads through it");
        assert!(!idle_without([(&Identity::Anon, false)].into_iter()));
        assert!(idle_without(std::iter::empty()));
    }

    #[test]
    fn only_our_own_join_counts_as_joined() {
        let me = Me::new("1", "me", "Me");
        assert!(own(Some(&me), "me"));
        assert!(!own(Some(&me), "ana"), "C37: someone else's JOIN");
        assert!(own(None, "justinfan4821"));
        assert!(!own(None, "ana"));
    }

    fn every(raw: &str) -> bool {
        for_every_room(&Line::parse(raw).unwrap())
    }

    #[test]
    fn a_gap_the_service_never_serves_stays_quiet() {
        let ignored = cyex_twitch::Error::Api {
            status: 200,
            message: "channel_ignored: ignored".into(),
        };
        assert_eq!(gap_failed_note(&ignored), None);
        let down = cyex_twitch::Error::Api {
            status: 503,
            message: String::new(),
        };
        assert_eq!(gap_failed_note(&down), Some("Couldn’t load what was missed"));
    }

    #[test]
    fn untargeted_notices_go_to_every_chat() {
        assert!(every(":tmi.twitch.tv NOTICE * :x"));
        assert!(every(":tmi.twitch.tv NOTICE #jtv :x"));
        assert!(!every(":tmi.twitch.tv NOTICE #chan :x"));
        assert!(!every(":a!a@a PRIVMSG #chan :x"));
    }
}
