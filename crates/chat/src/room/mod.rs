//! One joined channel (1.8): message buffer, room state, our sends and their echoes,
//! deletions, history (C1), the user's rules (`checks`). Pure state: the app feeds it
//! lines and streams the events.

mod alive;
pub mod budget;
mod checks;
mod gap;
mod held;
pub use gap::{GAP_NOTE, gap_may_miss};
mod hook;
mod keep;
mod low_trust;
mod moments;
mod old;
mod presence;
mod role;
mod sends;
mod stack;
mod warned;

pub use hook::{LineChange, LineHook};
pub use keep::{BACKGROUND, history_ask};
pub use old::{cleared as old_cleared, deleted as old_deleted};
pub use sends::CONFIRM_MS;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use serde::Serialize;
use ts_rs::TS;

use old::OldLine;
use crate::build::{self, Colors, Ctx, GiftLink, Incoming, Me, UserState};
use crate::irc::Line;
use crate::rules::{Outcome, Rules};
use crate::similar::Repeats;
pub use low_trust::LowTrust;
use crate::model::{
    ChatMessage, ConnStatus, Flag, Gone, GoneHow, Meta, NoticeEmote, NoticeKind, NoticeUser, Pinned, Reply, Restriction, RoomEvent,
    RoomState, Sender, plain,
};
use crate::tokenize::{Emotes, Input, tokenize};

/// Fewest messages kept per room, for new views and usercards. The scrollback setting
/// can raise it (V101-02).
pub const BUFFER: usize = 500;
/// C16 Gift subs arrive right after their mass gift; later ones stand alone.
const GIFT_MERGE_MS: i64 = 30_000;

/// What a chat view needs when it opens.
#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RoomSnapshot {
    pub login: String,
    #[ts(as = "Vec<ChatMessage>")]
    pub messages: Vec<Arc<ChatMessage>>,
    pub state: RoomState,
    pub status: ConnStatus,
    pub pinned: Option<Pinned>,
    /// V103-04 The pin was read since the room opened, so `pinned: None` means there is
    /// none rather than not known yet.
    pub pin_known: bool,
}

/// A message we sent that Twitch hasn't confirmed yet.
#[derive(Clone, Debug, Default)]
pub struct PendingSend {
    /// The text without `/me`, as our line shows it.
    pub text: String,
    pub action: bool,
    pub reply: Option<Reply>,
    pub at_ms: i64,
    /// The `client-nonce` it went out with; Twitch's USERSTATE names it back.
    pub nonce: Option<String>,
    /// V111-30 As it was asked to be sent (`/me ` included): a "Not sent" line's Copy and Retry.
    pub typed: String,
    /// V111-30 The wording that went out (a repeat's invisible change), before the command escape.
    pub sent_as: String,
    /// V111-30 When it was written to Twitch: its answer is due [`CONFIRM_MS`] later. `None`
    /// while it waits for its turn.
    pub written_ms: Option<i64>,
}

/// C16 A mass gift waiting for its single gifts.
struct GiftGroup {
    origin: String,
    message_id: String,
    size: usize,
    expires_ms: i64,
}

pub struct Room {
    pub login: String,
    pub state: RoomState,
    pub status: ConnStatus,
    me: Option<Me>,
    buffer: VecDeque<Arc<ChatMessage>>,
    /// V101-02 Messages kept, at least `BUFFER`.
    keep: usize,
    /// V107-M1, V108-C01 The line budget shrank the hidden room: it keeps only `keep::BACKGROUND`.
    background: bool,
    /// V107-M1 Lines were dropped (or history was cut short) since the last refill.
    trimmed: bool,
    /// V107-M1 When the first live line came, so refilled lines from then on aren't dimmed.
    live_from: Option<i64>,
    pending: VecDeque<PendingSend>,
    /// V111-30 Sends already called "not sent" for want of an answer, with their line, in
    /// case Twitch answers late after all.
    unconfirmed: VecDeque<(PendingSend, String)>,
    /// V111-30 The wording Twitch last took here and when: a repeat must differ from it.
    taken: Option<(String, i64)>,
    /// V116-14 Our sends Twitch refused here so far: a held Ctrl+Enter stops at the next one.
    refusals: u32,
    gifts: Vec<GiftGroup>,
    /// 1.9 Reward titles and costs by id, to name redemptions.
    rewards: HashMap<String, (String, u32)>,
    pinned: Option<Pinned>,
    pin_known: bool,
    colors: Colors,
    rules: Arc<Rules>,
    /// S5 Plugins' look at each line.
    hook: Option<Arc<dyn LineHook>>,
    repeats: Repeats,
    /// What live messages should make the app do, until it takes them.
    outcomes: Vec<(Arc<ChatMessage>, Outcome)>,
    /// V119-25 History lines for the feed tabs, until the app takes them (`old`).
    copies: Vec<(Arc<ChatMessage>, Vec<String>)>,
    /// V115-ST11 Texts of sends Twitch confirmed, until the app takes them (watch stats).
    confirmed: Vec<String>,
    /// C24 When the connection dropped, while it's gone.
    lost_at: Option<i64>,
    /// V111-08 Whether the room still hears its channel (`alive`).
    alive: alive::Alive,
    /// C37, V102-18 The joins and leaves lines still taking names.
    presence: presence::Batches,
    /// V107-M7 Timeouts in a row, one line per user.
    timeouts: stack::Stacks,
    /// V108-N25, V108-N10 Spikes and events found in live lines, and the messages-per-second count.
    moments: crate::moments::Moments,
    /// V109-C01 Threads (their first message's id) the user follows: any new line in one pings
    /// like a reply to you. Kept for the run, with the room.
    followed: HashSet<String>,
    /// V110-C59 Live or not and the category (lowercase), from the app's live check; `None`: not known.
    stream: Option<(bool, Option<String>)>,
    /// V110-C59 Senders' recent message times, while a rule counts bursts.
    bursts: crate::rules::when::Bursts,
    /// V111-48 Who chatted or joined here, for names typed without `@`.
    roster: crate::tokenize::roster::Roster,
    /// V114-09 Monitored and restricted users here, by user id.
    low_trust: HashMap<String, LowTrust>,
}

impl Room {
    pub fn new(login: &str, me: Option<Me>) -> Self {
        let mut room = Self {
            login: login.to_ascii_lowercase(),
            state: RoomState::default(),
            status: ConnStatus::Connecting,
            me,
            buffer: VecDeque::new(),
            keep: BUFFER,
            background: false,
            trimmed: false,
            live_from: None,
            pending: VecDeque::new(),
            unconfirmed: VecDeque::new(),
            taken: None,
            refusals: 0,
            gifts: Vec::new(),
            rewards: HashMap::new(),
            pinned: None,
            pin_known: false,
            colors: Colors::shared(),
            rules: Arc::default(),
            hook: None,
            repeats: Repeats::default(),
            outcomes: Vec::new(),
            copies: Vec::new(),
            confirmed: Vec::new(),
            lost_at: None,
            alive: alive::Alive::default(),
            presence: presence::Batches::default(),
            timeouts: stack::Stacks::default(),
            moments: crate::moments::Moments::default(),
            followed: HashSet::new(),
            stream: None,
            bursts: crate::rules::when::Bursts::default(),
            roster: crate::tokenize::roster::Roster::new(),
            low_trust: HashMap::new(),
        };
        room.state.own = room.initial_own();
        room
    }

    /// S5 `None` when no plugin reads chat.
    pub fn set_hook(&mut self, hook: Option<Arc<dyn LineHook>>) {
        self.hook = hook;
    }

    /// A message still in the buffer.
    pub fn message(&self, id: &str) -> Option<Arc<ChatMessage>> {
        self.buffer.iter().rev().find(|m| m.id == id).cloned()
    }

    /// V111-59 Chatterino's `{user.last_message.*}`: `login`'s newest chat line still in the
    /// buffer. No notices, whispers or deleted lines, none with a local id, and in shared chat
    /// only the ones sent in this channel.
    pub fn latest_from(&self, login: &str) -> Option<Arc<ChatMessage>> {
        self.buffer
            .iter()
            .rev()
            .find(|m| {
                m.notice.is_none()
                    && m.source.is_none()
                    && !m.id.is_empty()
                    && !m.id.starts_with("local-")
                    && !m.has(Flag::Whisper)
                    && !m.has(Flag::Deleted)
                    && m.sender.as_ref().is_some_and(|s| s.login.eq_ignore_ascii_case(login))
            })
            .cloned()
    }

    pub fn me(&self) -> Option<&Me> {
        self.me.as_ref()
    }

    pub fn snapshot(&self) -> RoomSnapshot {
        self.snapshot_tail(usize::MAX)
    }

    /// V101-02 Messages kept from now on; never fewer than `BUFFER`.
    pub fn set_keep(&mut self, lines: usize) {
        self.keep = lines.max(BUFFER);
        self.trim();
    }

    pub fn keep(&self) -> usize {
        self.keep
    }

    fn trim(&mut self) {
        let over = self.buffer.len().saturating_sub(self.limit());
        if over > 0 {
            self.buffer.drain(..over);
            self.trimmed = true;
        }
    }

    /// Like `snapshot`, with only the last `lines` messages.
    pub fn snapshot_tail(&self, lines: usize) -> RoomSnapshot {
        let skip = self.buffer.len().saturating_sub(lines);
        RoomSnapshot {
            login: self.login.clone(),
            messages: self.buffer.iter().skip(skip).cloned().collect(),
            state: self.state.clone(),
            status: self.status,
            pinned: self.pinned.clone(),
            pin_known: self.pin_known,
        }
    }

    pub fn colors(&mut self) -> &mut Colors {
        &mut self.colors
    }

    /// 1.9 Names future redemptions from the channel's reward list.
    pub fn set_rewards(&mut self, rewards: HashMap<String, (String, u32)>) {
        self.rewards = rewards;
    }

    /// Returns an event if the pin changed, and on the first read: "nothing pinned" is news
    /// then too (V103-04).
    pub fn set_pinned(&mut self, pin: Option<Pinned>) -> Option<RoomEvent> {
        let first = !std::mem::replace(&mut self.pin_known, true);
        (first || self.pinned != pin).then(|| {
            self.pinned = pin.clone();
            RoomEvent::Pinned { pin: pin.map(Box::new) }
        })
    }

    /// V107-P4 Message `id`, from the buffer or the pin.
    fn shown(&self, id: &str) -> Option<&ChatMessage> {
        let pinned = self.pinned.as_ref().map(|p| &p.message).filter(|m| m.id == id);
        self.buffer.iter().rev().find(|m| m.id == id).map(|m| &**m).or(pinned)
    }

    /// V107-P4/P7 Message `id`, from the buffer or the pin: who sent it (their display
    /// name) and its plain text (emotes as their names), for the delete notice.
    pub fn sender_and_text(&self, id: &str) -> Option<(Option<String>, String)> {
        self.shown(id).map(|m| (m.sender.as_ref().map(|s| s.display.clone()), plain(&m.body)))
    }

    /// V107 Whether message `id` is the one pinned here.
    pub fn pins(&self, id: &str) -> bool {
        self.pinned.as_ref().is_some_and(|p| p.message.id == id)
    }

    /// The reply header for answering message `id`, if it's still here.
    pub fn reply_to(&self, id: &str) -> Option<Reply> {
        let m = self.buffer.iter().find(|m| m.id == id)?;
        let s = m.sender.as_ref()?;
        Some(Reply {
            parent_id: m.id.clone(),
            parent_login: s.login.clone(),
            parent_user: s.id.clone(),
            parent_display: s.display.clone(),
            parent_body: plain(&m.body),
            parent_was: None,
            thread_id: m.reply.as_ref().map_or_else(|| m.id.clone(), |r| r.thread_id.clone()),
        })
    }

    /// Broadcaster, lead moderator or moderator here (D7, slow mode).
    pub fn privileged(&self) -> bool {
        self.role().is_some()
    }

    /// The last `n` messages from a user, oldest first (usercard, 1.36).
    pub fn recent_from(&self, user_id: &str, n: usize) -> Vec<Arc<ChatMessage>> {
        let mut out: Vec<_> = self
            .buffer
            .iter()
            .rev()
            .filter(|m| m.notice.is_none() && m.sender_id() == Some(user_id))
            .take(n)
            .cloned()
            .collect();
        out.reverse();
        out
    }

    /// V106-08 The other channels of a shared chat: `source-room-id`s of lines since `since_ms`.
    pub fn shared_rooms(&self, since_ms: i64) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for m in self.buffer.iter().rev().take_while(|m| m.ts >= since_ms) {
            if let Some(s) = &m.source
                && !out.contains(&s.room_id)
            {
                out.push(s.room_id.clone());
            }
        }
        out
    }

    /// C9 A sender's emotes arrived: their messages since `since_ms` are read again.
    pub fn retokenize_from(&mut self, user_id: &str, since_ms: i64, emotes: &dyn Emotes) -> Vec<RoomEvent> {
        let mut events = Vec::new();
        for slot in self.buffer.iter_mut().rev() {
            if slot.ts < since_ms {
                break;
            }
            if slot.sender_id() != Some(user_id) {
                continue;
            }
            if let Some(body) = crate::tokenize::retokenize(&slot.body, user_id, emotes) {
                let mut m = (**slot).clone();
                m.body = body;
                *slot = Arc::new(m);
                events.push(RoomEvent::Update { message: slot.clone() });
            }
        }
        events
    }

    /// V111-15 A provider's channel sets came in late: every kept line with a sender is read
    /// again, so emotes that weren't known when it arrived show now. Everything already found
    /// stays; only lines that gained an emote are sent as updates.
    pub fn retokenize_all(&mut self, emotes: &dyn Emotes) -> Vec<RoomEvent> {
        let mut events = Vec::new();
        for slot in self.buffer.iter_mut() {
            let Some(user) = slot.sender_id().map(str::to_owned) else { continue };
            if let Some(body) = crate::tokenize::retokenize(&slot.body, &user, emotes) {
                let mut m = (**slot).clone();
                m.body = body;
                *slot = Arc::new(m);
                events.push(RoomEvent::Update { message: slot.clone() });
            }
        }
        events
    }

    /// The new status, and a line in chat when the link comes or goes (V101-32).
    pub fn set_status(&mut self, status: ConnStatus, now_ms: i64) -> Vec<RoomEvent> {
        if self.status == status {
            return Vec::new();
        }
        let line = match (self.status, status) {
            (ConnStatus::Reconnecting, ConnStatus::Joined) => Some("Reconnected"),
            (_, ConnStatus::Joined) => Some("Joined chat"),
            (ConnStatus::Joined, ConnStatus::Reconnecting) => Some("Disconnected"),
            _ => None,
        };
        // V111-08 A forced rejoin's own answer says nothing; the app says how it went.
        let quiet = self.alive.settle(status, now_ms);
        let line = line.filter(|_| !quiet);
        self.status = status;
        let mut events = vec![RoomEvent::Status { status }];
        events.extend(line.map(|text| self.system(NoticeKind::Info, text, now_ms)));
        events
    }

    /// V105-05 Our JOIN went unanswered (the app asked once more first): the chat isn't
    /// joined, unless it got in or went away for another reason meanwhile. V109-F80 Silence
    /// alone isn't blamed on the join limit.
    pub fn join_unanswered(&mut self, now_ms: i64) -> Vec<RoomEvent> {
        if self.waiting() {
            self.set_status(ConnStatus::NoAnswer, now_ms)
        } else {
            Vec::new()
        }
    }

    /// V105-05 Our JOIN is out and Twitch hasn't confirmed it. A suspended, refused or
    /// rejected chat isn't waiting anymore.
    pub fn waiting(&self) -> bool {
        matches!(self.status, ConnStatus::Connecting | ConnStatus::Reconnecting)
    }

    /// A line of ours, e.g. a send error found before reaching Twitch.
    pub fn system(&mut self, kind: NoticeKind, text: &str, now_ms: i64) -> RoomEvent {
        let m = Arc::new(build::system(kind, text, now_ms));
        self.push(m.clone());
        RoomEvent::Message { message: m }
    }

    /// V111-01 [`Self::system`] for an emote-change line: `emote` is drawn after its name in `text`.
    pub fn emote_line(&mut self, kind: NoticeKind, text: &str, emote: NoticeEmote, now_ms: i64) -> RoomEvent {
        let mut m = build::system(kind, text, now_ms);
        if let Some(n) = m.notice.as_mut() {
            n.emote = Some(emote);
        }
        let m = Arc::new(m);
        self.push(m.clone());
        RoomEvent::Message { message: m }
    }

    /// V107-M7 A mod-action feed's timeout line for `user_id`, stacked with the ones
    /// before it (`stack`). `None`: a second delivery of the same action (the channel is
    /// open under two mod accounts), nothing to show.
    /// V107-N2e `ban`: a ban's line, one with IRC's "x was banned.".
    /// V111-16 `target` and `by` (the mod) are the names in `text` that open a usercard.
    pub fn timeout_line(
        &mut self,
        user_id: &str,
        ban: bool,
        text: &str,
        target: Option<NoticeUser>,
        by: Option<NoticeUser>,
        now_ms: i64,
    ) -> Option<RoomEvent> {
        let mut m = build::system(NoticeKind::Moderation, text, now_ms);
        if let Some(n) = m.notice.as_mut() {
            n.links = target.into_iter().chain(by.clone()).collect();
        }
        let key = if ban { stack::ban_key(user_id) } else { user_id.to_owned() };
        match self.stacked(&key, stack::Source::Feed, &mut m, by.as_ref(), now_ms) {
            Stacked::Update(ev) => Some(ev),
            Stacked::Dup => None,
            Stacked::New => {
                let m = Arc::new(m);
                self.push(m.clone());
                Some(RoomEvent::Message { message: m })
            }
        }
    }

    /// V107-N2g A mod lifted `user_id`'s timeout or ban: their next timeout gets a new line.
    pub fn lifted(&mut self, user_id: &str) {
        self.timeouts.lifted(user_id);
    }

    /// V110-F95 The channel id from elsewhere (a room Twitch sends no ROOMSTATE for). Only the
    /// first one counts: the State event comes back when the id was new.
    pub fn learn_channel_id(&mut self, id: &str) -> Option<RoomEvent> {
        if self.state.channel_id.is_some() {
            return None;
        }
        self.state.channel_id = Some(id.to_owned());
        Some(RoomEvent::State { state: self.state.clone() })
    }

    /// V107-M7 Puts timeout line `m`, received at `now_ms` (local time for both sources,
    /// never IRC's `tmi-sent-ts`), into its stack.
    fn stacked(&mut self, user_id: &str, src: stack::Source, m: &mut ChatMessage, by: Option<&NoticeUser>, now_ms: i64) -> Stacked {
        let Some((text, links)) = m.notice.as_ref().map(|n| (n.text.clone(), n.links.clone())) else { return Stacked::New };
        let buffer = &self.buffer;
        let Some(mut hit) =
            self.timeouts.hit(user_id, src, &text, &links, by, now_ms, &m.id, |id| buffer.iter().any(|b| b.id == id))
        else {
            return Stacked::Dup;
        };
        self.colour(&mut hit.links);
        if hit.update
            && let Some(slot) = self.buffer.iter_mut().rev().find(|b| b.id == hit.id)
        {
            let mut u = (**slot).clone();
            if let Some(n) = u.notice.as_mut() {
                n.text = hit.text;
                n.links = hit.links;
            }
            *slot = Arc::new(u);
            return Stacked::Update(RoomEvent::Update { message: slot.clone() });
        }
        if let Some(n) = m.notice.as_mut() {
            n.text = hit.text;
            n.links = hit.links;
        }
        Stacked::New
    }

    /// V111-16 The chat colour of each name, from the newest line of theirs in this room
    /// (what their name looks like in chat); none for someone who hasn't spoken.
    fn colour(&self, users: &mut [NoticeUser]) {
        for u in users.iter_mut().filter(|u| u.color.is_none() && !u.login.is_empty()) {
            u.color = self
                .buffer
                .iter()
                .rev()
                .find_map(|m| m.sender.as_ref().filter(|s| s.login.eq_ignore_ascii_case(&u.login)))
                .map(|s| s.color.clone());
        }
    }

    /// V111-16 A moderation line whose names open their usercards (the target, the mod).
    pub fn linked_line(&mut self, kind: NoticeKind, text: &str, mut links: Vec<NoticeUser>, now_ms: i64) -> RoomEvent {
        self.colour(&mut links);
        let mut m = build::system(kind, text, now_ms);
        if let Some(n) = m.notice.as_mut() {
            n.links = links;
        }
        let m = Arc::new(m);
        self.push(m.clone());
        RoomEvent::Message { message: m }
    }

    /// 1.26 A finished line from outside the room, e.g. a whisper shown inline.
    pub fn local(&mut self, m: Arc<ChatMessage>) -> RoomEvent {
        self.push(m.clone());
        RoomEvent::Message { message: m }
    }

    pub fn handle_line(&mut self, line: &Line<'_>, now_ms: i64, emotes: &dyn Emotes) -> Vec<RoomEvent> {
        // V111-30 Our line relayed by the reader confirms its send too.
        let mut events = self.relayed(line, now_ms);
        let incoming = {
            let mut ctx = Ctx::new(self.me.as_ref(), &mut self.colors, now_ms);
            ctx.emotes = emotes;
            ctx.roster = self.rules.plain_names.then_some(&self.roster);
            build::build(line, &mut ctx)
        };
        if let Some(i) = incoming {
            events.extend(self.apply(i, now_ms, emotes));
        }
        events
    }

    pub fn apply(&mut self, incoming: Incoming, now_ms: i64, emotes: &dyn Emotes) -> Vec<RoomEvent> {
        let mut events = Vec::new();
        match incoming {
            Incoming::Message(m) => {
                // V114-M2 Only while names without `@` are on (`set_rules` fills it then).
                if let Some(s) = m.sender.as_ref().filter(|_| self.rules.plain_names) {
                    self.roster.add(&s.login);
                }
                // V111-08 A live line from the channel: the room still hears it.
                if !m.has(Flag::History) && m.sender.is_some() {
                    if m.has(Flag::Own) {
                        self.alive.echoed(&m.id);
                    } else {
                        self.alive.heard(now_ms);
                    }
                }
                // V102-21 Our own line from another app carries fresh badges.
                if m.has(Flag::Own)
                    && !m.has(Flag::History)
                    && m.source.is_none()
                    && let Some(s) = &m.sender
                {
                    events.extend(self.own_line(&s.badges));
                }
                // V105-06 Our line as Twitch relayed it replaces the echo built from USERSTATE.
                let echoed = (m.has(Flag::Own) && !m.has(Flag::History))
                    .then(|| self.buffer.iter().position(|b| b.id == m.id))
                    .flatten();
                match echoed {
                    Some(i) => events.extend(self.upgrade(i, m)),
                    None => events.extend(self.add(m, now_ms, emotes)),
                }
            }
            Incoming::Gift { message, gift } => events.extend(self.gift(message, gift, now_ms, emotes)),
            Incoming::Delete { id } => events.extend(self.gone_msg(&id, Gone::new(GoneHow::Deleted, None))),
            Incoming::ClearUser { user_id, secs, notice } => {
                events.extend(self.clear_user(user_id, secs, notice, now_ms, emotes));
            }
            Incoming::Clear { notice } => {
                events.push(RoomEvent::Cleared);
                events.extend(self.add(notice, now_ms, emotes));
            }
            Incoming::RoomState(update) => {
                update.apply(&mut self.state);
                events.push(RoomEvent::State {
                    state: self.state.clone(),
                });
            }
            Incoming::UserState(us) => events.extend(self.user_state(&us, now_ms, emotes)),
            Incoming::Notice { msg_id, secs, notice } => events.extend(self.notice(&msg_id, secs, notice, now_ms, emotes)),
            Incoming::Presence { login, joined } => events.extend(self.presence(login, joined, now_ms)),
        }
        events
    }

    /// A user's lines gone (timeout or ban), one stacked line saying so; for us, a wait and a lock.
    fn clear_user(
        &mut self,
        user_id: String,
        secs: Option<u64>,
        mut notice: ChatMessage,
        now_ms: i64,
        emotes: &dyn Emotes,
    ) -> Vec<RoomEvent> {
        let mut events = Vec::new();
        events.extend(self.gone_user(&user_id, Gone::new(cleared(secs), None).with_secs(secs)));
        let me = self.me.as_ref().is_some_and(|m| m.user_id == user_id);
        // V107-M7 Timeouts in a row share one line; bans stand alone.
        // V107-N2e A ban shares its line with the feed's copy only.
        let key = match secs {
            Some(_) => user_id.clone(),
            None => stack::ban_key(&user_id),
        };
        let stacked = self.stacked(&key, stack::Source::Irc, &mut notice, None, now_ms);
        match stacked {
            Stacked::Update(update) => events.push(update),
            Stacked::New => events.extend(self.add(notice, now_ms, emotes)),
            Stacked::Dup => {}
        }
        // V113-12 Our own ban or timeout locks the chat box. The lock (read from Twitch, so it
        // also lifts) is the only clock for it; `wait_until` is slow mode's, which nothing lifts.
        if me {
            let how = secs.map_or(Restriction::Banned, |secs| Restriction::TimedOut { secs });
            events.push(RoomEvent::Restricted { how });
        }
        events
    }

    /// Our USERSTATE: our badges and roles, and the answer to a line we sent (its echo, slow mode).
    fn user_state(&mut self, us: &UserState, now_ms: i64, emotes: &dyn Emotes) -> Vec<RoomEvent> {
        let mut events = Vec::new();
        if let Some(me) = &self.me {
            let own = us.to_self(&me.login, self.owner());
            events.extend(self.set_own(own));
        }
        // Only the writer that sent a line gets a USERSTATE with its id.
        if let Some(id) = us.sent_id.clone() {
            self.expire(now_ms);
            if let Some(p) = self.answered(us.nonce.as_deref(), now_ms, &mut events) {
                // V105-06 The reader may have brought our line already.
                if !self.buffer.iter().any(|b| b.id == id) {
                    // V111-08 Twitch took it: the reader should bring it back soon.
                    self.alive.expect_echo(&id, now_ms);
                    let m = self.echo(p, us, id, now_ms, emotes);
                    events.extend(self.add(m, now_ms, emotes));
                }
            }
            let slow = self.state.slow;
            let exempt = self.state.own.as_ref().is_some_and(|o| o.fast_lane());
            if slow > 0 && !exempt {
                events.extend(self.wait(until(now_ms, u64::from(slow))));
            }
        }
        events
    }

    /// A NOTICE: the answer to a send, a refusal to let us in, a wait or a lock, and its line.
    fn notice(
        &mut self,
        msg_id: &str,
        secs: Option<i64>,
        mut notice: ChatMessage,
        now_ms: i64,
        emotes: &dyn Emotes,
    ) -> Vec<RoomEvent> {
        let mut events = Vec::new();
        // A send's answer (V105-06 the writer's NOTICE for a pending line). V111-30 Only a
        // line already written can be refused; the line says which one, with Copy and Retry.
        let refused = msg_id.starts_with("msg_").then(|| self.refused(now_ms)).flatten();
        let answered = refused.is_some();
        if let (Some(p), Some(n)) = (refused, notice.notice.as_mut()) {
            n.unsent = Some(sends::unsent(&p, sends::retry_helps(msg_id)));
        }
        if msg_id == "msg_channel_suspended" {
            events.extend(self.set_status(ConnStatus::Unavailable, now_ms));
        } else if !answered && self.me.is_some() && self.waiting() {
            // V105-05 Twitch spoke instead of letting us in (Chatterino shows such notices
            // where they're aimed; here the chat also counts as not joined).
            // V109-F80 A ban is a ban, not the join limit, and so is any notice Twitch
            // uses for a channel or a send; only one it uses for nothing else is.
            if let Some(status) = refusal(msg_id) {
                events.extend(self.set_status(status, now_ms));
            }
        }
        // V113-12 Not msg_timedout: a timeout is the lock's (see `clear_user`).
        if msg_id == "msg_slowmode"
            && let Some(secs) = secs
        {
            events.extend(self.wait(until(now_ms, u64::try_from(secs).unwrap_or(0))));
        }
        if self.me.is_some()
            && let Some(how) = restriction(msg_id, secs)
        {
            events.push(RoomEvent::Restricted { how });
        }
        events.extend(self.add(notice, now_ms, emotes));
        events
    }

    /// C1 Lines from the history service, added before everything live.
    pub fn history(&mut self, lines: &[String], now_ms: i64, emotes: &dyn Emotes) -> Vec<Arc<ChatMessage>> {
        self.older(lines, None, now_ms, emotes)
    }

    /// History lines put in above the buffer. `before`: only lines older than this (V107-M1).
    fn older(&mut self, lines: &[String], before: Option<i64>, now_ms: i64, emotes: &dyn Emotes) -> Vec<Arc<ChatMessage>> {
        enum Step {
            /// `merged`: a gift its mass gift has already (V119-25).
            Line { m: ChatMessage, merged: bool },
            ClearUser { user_id: String, secs: Option<u64>, notice: ChatMessage },
            Delete(String),
        }
        // V114-M7 Borrowed ids: no copy of each kept line's id.
        let known: HashSet<&str> = self.buffer.iter().map(|m| m.id.as_str()).collect();
        let mut steps: Vec<Step> = Vec::new();
        // V118-85 The service can hold one line twice; a repeated id breaks the chat's list.
        let mut taken: HashSet<String> = HashSet::new();
        let mut gifts = old::Gifts::new(self.rules.gifts_each);
        for raw in lines {
            let Some(line) = Line::parse(raw) else { continue };
            let incoming = {
                let mut ctx = Ctx::new(self.me.as_ref(), &mut self.colors, now_ms);
                ctx.emotes = emotes;
                ctx.roster = self.rules.plain_names.then_some(&self.roster);
                build::build(&line, &mut ctx)
            };
            let merged = incoming.as_ref().is_some_and(|i| gifts.merged(i));
            match incoming {
                Some(
                    Incoming::Message(mut m)
                    | Incoming::Clear { notice: mut m }
                    | Incoming::Gift { message: mut m, .. },
                ) => {
                    if before.is_some_and(|b| m.ts >= b) || known.contains(m.id.as_str()) || !taken.insert(m.id.clone()) {
                        continue;
                    }
                    self.mark_old(&mut m, before.is_some());
                    steps.push(Step::Line { m, merged });
                }
                Some(Incoming::ClearUser { user_id, secs, notice }) => steps.push(Step::ClearUser { user_id, secs, notice }),
                Some(Incoming::Delete { id }) => steps.push(Step::Delete(id)),
                _ => {}
            }
        }
        // S5 Plugins get the whole page at once: one wait, not one per line.
        let lines: Vec<&ChatMessage> = steps
            .iter()
            .filter_map(|s| if let Step::Line { m, .. } = s { Some(m) } else { None })
            .collect();
        let mut changes = self.hook_all(&lines).into_iter();
        let mut old: Vec<OldLine> = Vec::new();
        for step in steps {
            match step {
                Step::Line { mut m, merged } => {
                    let change = changes.next().flatten();
                    if hook::changed(&mut m, change, emotes) {
                        let (shown, routes) = self.screen_old(&mut m);
                        old.push(OldLine::new(m, shown, if merged { Vec::new() } else { routes }));
                    }
                }
                Step::ClearUser { user_id, secs, notice: mut n } => {
                    old::cleared(&user_id, secs, old.iter_mut().map(|l| &mut l.m));
                    if before.is_none_or(|b| n.ts < b) {
                        self.mark_old(&mut n, before.is_some());
                        old.push(OldLine::new(n, true, Vec::new()));
                    }
                }
                Step::Delete(id) => old::deleted(&id, old.iter_mut().map(|l| &mut l.m)),
            }
        }
        let old = self.keep_copies(old);
        let room = self.limit().saturating_sub(self.buffer.len());
        let skip = old.len().saturating_sub(room);
        // V108-C01 Cut short by the line budget: shown, it refills.
        if skip > 0 && self.background {
            self.trimmed = true;
        }
        let old: Vec<Arc<ChatMessage>> = old.into_iter().skip(skip).collect();
        for m in old.iter().rev() {
            self.buffer.push_front(m.clone());
        }
        old
    }

    /// C16 Adds a single gift to its mass gift's line, or the notice as its own line.
    fn gift(&mut self, message: ChatMessage, gift: GiftLink, now_ms: i64, emotes: &dyn Emotes) -> Option<RoomEvent> {
        self.gifts.retain(|g| g.expires_ms > now_ms);
        // V114-36 "Each notice": no merging, every gift is its own line.
        if self.rules.gifts_each {
            return self.add(message, now_ms, emotes);
        }
        match gift {
            GiftLink::Mass { origin, count } => {
                self.gifts.push(GiftGroup {
                    origin,
                    message_id: message.id.clone(),
                    size: count,
                    expires_ms: now_ms + GIFT_MERGE_MS,
                });
                self.add(message, now_ms, emotes)
            }
            GiftLink::Single {
                community: Some(origin),
                recipient,
            } => match self.merge_gift(&origin, recipient) {
                Some(ev) => Some(ev),
                None => self.add(message, now_ms, emotes),
            },
            GiftLink::Single { community: None, .. } => self.add(message, now_ms, emotes),
        }
    }

    fn merge_gift(&mut self, origin: &str, recipient: NoticeUser) -> Option<RoomEvent> {
        let g = self.gifts.iter().position(|g| g.origin == origin)?;
        let id = self.gifts[g].message_id.clone();
        let slot = self.buffer.iter_mut().find(|m| m.id == id)?;
        let mut m = (**slot).clone();
        let notice = m.notice.as_mut()?;
        notice.recipients.push(recipient);
        let full = notice.recipients.len() >= self.gifts[g].size;
        let m = Arc::new(m);
        *slot = m.clone();
        if full {
            self.gifts.remove(g);
        }
        Some(RoomEvent::Update { message: m })
    }

    /// C6 We can't talk until `until_ms`. Only moves the time forward.
    fn wait(&mut self, until_ms: i64) -> Option<RoomEvent> {
        self.state.wait_until.is_none_or(|w| w < until_ms).then(|| {
            self.state.wait_until = Some(until_ms);
            RoomEvent::State {
                state: self.state.clone(),
            }
        })
    }

    /// A live message, unless the user's rules hide it.
    fn add(&mut self, mut m: ChatMessage, now_ms: i64, emotes: &dyn Emotes) -> Option<RoomEvent> {
        if let Some(r) = m.reward.as_mut().filter(|r| r.title.is_none() || r.cost.is_none())
            && let Some((title, cost)) = self.rewards.get(&r.id)
        {
            r.title.get_or_insert_with(|| title.clone());
            r.cost = Some(*cost);
        }
        if !self.hooked(&mut m, emotes) {
            return None;
        }
        let (shown, outcome) = self.screen(&mut m, now_ms);
        let m = Arc::new(m);
        // V108-N25 Hidden lines count too: the chat was that busy.
        self.moments.feed(&m, now_ms);
        // V106-33 A pop-up alone counts too.
        if outcome.pings() || !outcome.routes.is_empty() {
            self.outcomes.push((m.clone(), outcome));
        }
        if !shown {
            return None;
        }
        if let Some(ev) = self.collapse(&m) {
            return Some(ev);
        }
        if m.sender.is_some() {
            self.live_from.get_or_insert(m.ts);
        }
        self.push(m.clone());
        Some(RoomEvent::Message { message: m })
    }

    fn push(&mut self, m: Arc<ChatMessage>) {
        self.buffer.push_back(m);
        self.trim();
    }

    /// Whether any line changed; lines already marked the same way aren't copied.
    fn mark_deleted(&mut self, gone: &Gone, hit: impl Fn(&ChatMessage) -> bool) -> bool {
        let mut changed = false;
        for slot in self.buffer.iter_mut() {
            if hit(slot) && slot.would_mark(gone) {
                let mut m = (**slot).clone();
                m.mark_gone(gone);
                *slot = Arc::new(m);
                changed = true;
            }
        }
        changed
    }

    /// C14 Message `id` deleted; V107-R34 again with the mod when a mod feed names them.
    /// No event when no line changed (not here, or already marked so).
    pub fn gone_msg(&mut self, id: &str, gone: Gone) -> Vec<RoomEvent> {
        if !self.mark_deleted(&gone, |m| m.id == id) {
            return Vec::new();
        }
        vec![RoomEvent::Delete { id: id.to_owned(), gone: Some(gone) }]
    }

    /// C14 A user's lines, after a timeout or ban; V107-R34 again with the mod from a mod feed.
    /// No event when no line changed.
    pub fn gone_user(&mut self, user_id: &str, gone: Gone) -> Vec<RoomEvent> {
        if !self.mark_deleted(&gone, |m| m.notice.is_none() && m.sender_id() == Some(user_id)) {
            return Vec::new();
        }
        vec![RoomEvent::ClearUser { user_id: user_id.to_owned(), gone }]
    }

    /// V105-06 Our line as Twitch relayed it, in place of the echo built from USERSTATE: same
    /// spot and time, now with Twitch's tags (first message, reply, emote positions). Like
    /// history, it's highlighted without sounds, and plugins don't see it twice.
    fn upgrade(&mut self, i: usize, mut m: ChatMessage) -> Option<RoomEvent> {
        if !self.screen_old(&mut m).0 {
            return None;
        }
        let old = &self.buffer[i];
        m.ts = old.ts;
        for f in [Flag::Similar, Flag::Deleted] {
            if old.has(f) {
                m.set(f);
            }
        }
        m.meta.gone = old.meta.gone.clone();
        m.meta.repeat = old.meta.repeat;
        m.meta.translation = old.meta.translation.clone();
        m.meta.plugin = old.meta.plugin.clone();
        let m = Arc::new(m);
        self.buffer[i] = m.clone();
        Some(RoomEvent::Update { message: m })
    }

    /// Twitch doesn't echo our messages to the connection that sent them; USERSTATE with an
    /// id confirms one. Shown at once, built from what we sent plus our badges and color in
    /// this room; the reader's copy replaces it (V105-06).
    fn echo(&mut self, p: PendingSend, us: &UserState, id: String, now_ms: i64, emotes: &dyn Emotes) -> ChatMessage {
        let tokens = tokenize(
            &Input {
                text: &p.text,
                sender: self.me.as_ref().map_or("", |m| m.user_id.as_str()),
                emotes: "",
                gifs: "",
                bits: 0,
            },
            &[],
            emotes,
        );
        let sender = self.me.as_ref().map(|me| Sender {
            id: me.user_id.clone(),
            login: me.login.clone(),
            display: us.display.clone().unwrap_or_else(|| me.login.clone()),
            color: self.colors.get(
                us.color
                    .as_deref()
                    .unwrap_or_else(|| build::sender::default_color(&me.user_id, &me.login)),
            ),
            badges: us.badges.clone(),
        });
        let mut flags = vec![Flag::Own];
        if p.action {
            flags.push(Flag::Action);
        }
        ChatMessage {
            id,
            ts: now_ms,
            sender: sender.map(crate::build::sender::share),
            body: tokens.body,
            notice: None,
            reply: p.reply.map(Box::new),
            reward: None,
            source: None,
            flags,
            meta: Meta::default(),
        }
    }
}

/// V107-M7 Where a timeout line went.
enum Stacked {
    /// Its stack's line, updated.
    Update(RoomEvent),
    /// A new line: the message, its text counted.
    New,
    /// A second feed delivery of one just counted.
    Dup,
}

/// V110-F95 When a wait of `secs` from `now_ms` ends. A huge duration saturates instead of
/// wrapping to the past (V110-F80).
fn until(now_ms: i64, secs: u64) -> i64 {
    now_ms.saturating_add(i64::try_from(secs).unwrap_or(i64::MAX).saturating_mul(1000))
}


/// V108-C40 A NOTICE saying our account can't talk here. `msg_banned` and `msg_timedout` are
/// Twitch's documented ids; a warning's id isn't known, so any `msg_` id naming one counts.
fn restriction(msg_id: &str, secs: Option<i64>) -> Option<Restriction> {
    match msg_id {
        "msg_banned" => Some(Restriction::Banned),
        "msg_timedout" => secs.map(|s| Restriction::TimedOut { secs: s.max(0) as u64 }),
        id if id.starts_with("msg_") && id.contains("warn") => Some(Restriction::Warned),
        _ => None,
    }
}

/// V109-F80 What a NOTICE in place of our JOIN echo makes of the chat. A banned account gets
/// `msg_banned` (or `msg_channel_blocked`) when it joins: Twitch keeps the chat from it
/// (Chatterino forks read such a chat anonymously). Twitch's documented channel and send
/// notices (docs/research/chat-clients.md) say nothing about the limit. Only another one
/// counts as refused, the limit's answer being undocumented.
fn refusal(msg_id: &str) -> Option<ConnStatus> {
    const KNOWN: &[&str] = &[
        "msg_duplicate",
        "msg_ratelimit",
        "msg_slowmode",
        "msg_timedout",
        "msg_followersonly",
        "msg_followersonly_zero",
        "msg_subsonly",
        "msg_emoteonly",
        "msg_r9k",
        "msg_verified_email",
        "msg_requires_verified_phone_number",
        "msg_bad_characters",
        "msg_rejected",
        "msg_rejected_mandatory",
        "msg_suspended",
        "unrecognized_cmd",
        "tos_ban",
    ];
    match msg_id {
        "msg_banned" | "msg_channel_blocked" => Some(ConnStatus::Banned),
        id if KNOWN.contains(&id) || restriction(id, None).is_some() => None,
        _ => Some(ConnStatus::Refused),
    }
}

/// V107-R34 A CLEARCHAT with a length is a timeout, without one a ban.
fn cleared(secs: Option<u64>) -> GoneHow {
    if secs.is_some() {
        GoneHow::TimedOut
    } else {
        GoneHow::Banned
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod popup_tests;
