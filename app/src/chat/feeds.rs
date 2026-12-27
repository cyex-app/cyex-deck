//! F4 Feed tabs: messages that match a rule with "Also show in" are copied into the feed
//! with that name, from every joined chat. Mentions (V104-01) and global mentions from
//! the firehose (V104-02) go to the one named "Mentions". A feed keeps its last lines while no tab shows
//! it, and deletions and timeouts in the source chat apply to the copies too.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cyex_chat::model::{ChatMessage, Flag, Gone, ModRole, RoomEvent};
use cyex_chat::rules::Rules;
use cyex_chat::rules::when::Ctx;
use cyex_chat::tokenize::retokenize as retokenize_body;
use cyex_emotes::RoomEmotes;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

/// Lines a feed keeps.
pub(super) const LINES: usize = 500;
/// What reaches a feed goes out together after this long, like chat's own batches.
const BATCH: Duration = Duration::from_millis(50);
/// V118-93 Someone's personal emotes reach their lines this old at most: they're looked up right
/// after a global mention, a few people at a time.
const PERSONAL: i64 = 120_000;

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FeedLine {
    /// Channel login it was said in.
    pub channel: String,
    #[ts(as = "ChatMessage")]
    pub message: Arc<ChatMessage>,
    /// V104-02 Found in logs.cyex.app's firehose, not in an open chat.
    pub global: bool,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
#[ts(export)]
pub enum FeedEvent {
    Line {
        line: FeedLine,
    },
    /// A copy was deleted in its chat, or emotes that weren't known when it came are (V118-93).
    Update {
        line: FeedLine,
    },
    /// V107-MF Cleared in a tab: these `channel/id` keys are gone.
    Remove {
        keys: Vec<String>,
    },
}

type View = Channel<Vec<FeedEvent>>;
/// V119-25 Messages and the feeds they go to.
type Copies = Vec<(Arc<ChatMessage>, Vec<String>)>;
/// Which copies a deletion reaches.
type Hit = (Option<Gone>, Box<dyn Fn(&ChatMessage) -> bool>);

#[derive(Default)]
struct Feed {
    lines: VecDeque<FeedLine>,
    /// View id, its window, its channel.
    views: Vec<(u32, String, View)>,
    /// Not sent yet; `lines` already has them.
    pending: Vec<FeedEvent>,
    /// Keys of lines added since the last batch (V107-H15), for the tab bar's counts.
    added: Vec<String>,
    /// V116-02 Keys of lines gone after their news went out, so the counts drop them again.
    gone: Vec<String>,
}

/// V119-25 A history line on its way into a feed.
struct OldCopy {
    line: FeedLine,
    /// The user missed it: it counts as new.
    counts: bool,
}

impl Feed {
    /// A line in, unless the feed has that message already (an open chat's and the firehose's
    /// copy show once).
    fn add(&mut self, line: FeedLine) {
        if !self.lines.iter().any(|l| l.message.id == line.message.id) {
            self.put(line, true);
        }
    }

    /// V119-25 History lines in, each message once, without those up to the feed's last Clear.
    fn add_old(&mut self, mut batch: Vec<OldCopy>, cleared: Option<i64>) {
        {
            let mut known: HashSet<&str> = self.lines.iter().map(|l| l.message.id.as_str()).collect();
            let fresh: Vec<bool> = batch
                .iter()
                .map(|c| cleared.is_none_or(|t| c.line.message.ts > t) && known.insert(&c.line.message.id))
                .collect();
            let mut fresh = fresh.into_iter();
            batch.retain(|_| fresh.next() == Some(true));
        }
        for c in batch {
            self.put(c.line, c.counts);
        }
    }

    /// The list is sorted by time (V119-25: history comes in any order). Past the cap the oldest goes,
    /// which can be `line` itself.
    fn put(&mut self, line: FeedLine, counts: bool) {
        let mut at = self.lines.partition_point(|l| l.message.ts <= line.message.ts);
        if self.lines.len() >= LINES {
            if at == 0 {
                return;
            }
            if let Some(old) = self.lines.pop_front() {
                self.settle([line_key(&old)]);
                at -= 1;
            }
        }
        if counts {
            self.added.push(line_key(&line));
        }
        self.lines.insert(at, line.clone());
        self.pending.push(FeedEvent::Line { line });
    }

    /// Takes the lines with these keys out; returns the keys that were there.
    fn take_out(&mut self, keys: &[String]) -> Vec<String> {
        let gone = drop_keys(&mut self.lines, keys);
        self.settle(gone.iter().cloned());
        gone
    }

    /// V116-02 Lines left the list: news not sent yet loses them, sent news is taken back. What
    /// a count counts is always what the list has (a mention Mentions took from Global mentions,
    /// V114-44, a Clear, the oldest line past the cap).
    fn settle(&mut self, keys: impl IntoIterator<Item = String>) {
        for k in keys {
            match self.added.iter().position(|a| *a == k) {
                Some(i) => {
                    self.added.remove(i);
                }
                None => self.gone.push(k),
            }
        }
    }

    /// V118-93 Lines `pick` gives emotes for are read again with them; the ones that gained any go out as
    /// updates of the same line: not new, so nothing counts or pings.
    fn reread<'a>(&mut self, pick: impl Fn(&FeedLine) -> Option<&'a RoomEmotes>) -> bool {
        let before = self.pending.len();
        for line in &mut self.lines {
            let Some(emotes) = pick(line) else { continue };
            let sender = line.message.sender_id().unwrap_or_default();
            if let Some(body) = retokenize_body(&line.message.body, sender, emotes) {
                let mut m = (*line.message).clone();
                m.body = body;
                line.message = Arc::new(m);
                self.pending.push(FeedEvent::Update { line: line.clone() });
            }
        }
        self.pending.len() > before
    }

    /// V119-10 Lines of people `rules` hide go (their keys are returned); a quote of one is hushed, or
    /// comes back once they show again, and goes out as an update of its line.
    fn drop_hidden(&mut self, rules: &Rules, role: impl Fn(&str) -> Option<ModRole>) -> Vec<String> {
        let hidden = |l: &FeedLine| {
            l.message.sender_id().is_some_and(|id| rules.hides_person(id, &l.channel, || role(&l.channel)))
        };
        let keys: Vec<String> = self.lines.iter().filter(|l| hidden(l)).map(line_key).collect();
        let gone = if keys.is_empty() { keys } else { self.take_out(&keys) };
        for line in self.lines.iter_mut().filter(|l| l.message.reply.is_some()) {
            let ctx = Ctx { channel: &line.channel, role: role(&line.channel), ..Ctx::default() };
            let mut m = rules.unhush_quote(&line.message, &ctx).unwrap_or_else(|| (*line.message).clone());
            rules.hush_quote(&mut m, &ctx);
            if m.reply != line.message.reply {
                line.message = Arc::new(m);
                self.pending.push(FeedEvent::Update { line: line.clone() });
            }
        }
        gone
    }

    /// The news since the last batch, if any.
    fn take_news(&mut self, name: &str) -> Option<FeedNews> {
        if self.added.is_empty() && self.gone.is_empty() {
            return None;
        }
        Some(FeedNews {
            feed: name.to_owned(),
            added: std::mem::take(&mut self.added),
            removed: std::mem::take(&mut self.gone),
        })
    }
}

/// V107-H15 V116-02 What changed in a feed's list since the last batch, by `channel/id` key: the
/// main window counts the lines nobody has seen and stops counting the ones that left.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FeedNews {
    /// The feed's key (trimmed, lowercase).
    pub feed: String,
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

#[derive(Default)]
pub struct Feeds {
    feeds: Mutex<HashMap<String, Feed>>,
    next_view: Mutex<u32>,
    /// A batch is on its way.
    due: AtomicBool,
    /// V119-25 The main window listens to the news; until then it waits here.
    heard: AtomicBool,
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

pub fn init(app: &AppHandle) {
    app.manage(Feeds::default());
}

/// Copies a message into the feeds it was routed to.
pub fn route(app: &AppHandle, channel: &str, message: &Arc<ChatMessage>, routes: &[String]) {
    push(app, channel, message, routes, false);
}

/// V104-02 A global mention's message, marked as such.
pub fn route_global(app: &AppHandle, channel: &str, message: &Arc<ChatMessage>, routes: &[String]) {
    push(app, channel, message, routes, true);
}

fn push(app: &AppHandle, channel: &str, message: &Arc<ChatMessage>, routes: &[String], global: bool) {
    let Some(feeds) = app.try_state::<Feeds>() else {
        return;
    };
    let mut map = feeds.feeds.lock().unwrap_or_else(|p| p.into_inner());
    for name in routes {
        map.entry(key(name)).or_default().add(FeedLine {
            channel: channel.to_owned(),
            message: message.clone(),
            global,
        });
    }
    drop(map);
    soon(app, &feeds);
}

/// V119-25 History lines of `channel` into the feeds they would have gone to live: `own` by the chat's
/// rules, `global` by Global mentions. `counts`: whether one said at that time is news. One batch.
pub(super) fn route_old(app: &AppHandle, channel: &str, own: Copies, global: Copies, counts: impl Fn(i64) -> bool) {
    let Some(feeds) = app.try_state::<Feeds>() else { return };
    // Read before the feeds' lock: this takes the roles' own.
    let role = super::roles::best(app, channel);
    let mut by: HashMap<String, Vec<OldCopy>> = HashMap::new();
    for (list, global) in [(own, false), (global, true)] {
        // More than a feed holds: the newest.
        let skip = list.len().saturating_sub(LINES);
        for (message, routes) in list.into_iter().skip(skip) {
            // In a feed it looks like any other line, not dimmed.
            let mut message = message;
            if message.has(Flag::History) {
                Arc::make_mut(&mut message).flags.retain(|f| *f != Flag::History);
            }
            let counts = counts(message.ts);
            for r in &routes {
                let line = FeedLine { channel: channel.to_owned(), message: message.clone(), global };
                by.entry(key(r)).or_default().push(OldCopy { line, counts });
            }
        }
    }
    let cleared: HashMap<String, Option<i64>> =
        by.keys().map(|k| (k.clone(), super::missed::cleared_upto(app, k))).collect();
    let mut map = feeds.feeds.lock().unwrap_or_else(|p| p.into_inner());
    // Someone may have been hidden since the chat looked at these; under this lock, so none slips
    // in after `drop_hidden` went through.
    let rules = super::rules::current(app);
    for (name, mut batch) in by {
        batch.retain(|c| c.line.message.sender_id().is_none_or(|id| !rules.hides_person(id, channel, || role)));
        let upto = cleared.get(&name).copied().flatten();
        map.entry(name).or_default().add_old(batch, upto);
    }
    drop(map);
    soon(app, &feeds);
}

/// Deletions and timeouts in a chat reach its copies.
pub fn moderate(app: &AppHandle, channel: &str, events: &[RoomEvent]) {
    let hits: Vec<Hit> = events
        .iter()
        .filter_map(|e| -> Option<Hit> {
            match e {
                RoomEvent::Delete { id, gone } => {
                    let id = id.clone();
                    Some((gone.clone(), Box::new(move |m| m.id == id)))
                }
                RoomEvent::ClearUser { user_id, gone } => {
                    let user = user_id.clone();
                    Some((
                        Some(gone.clone()),
                        Box::new(move |m| m.notice.is_none() && m.sender_id() == Some(user.as_str())),
                    ))
                }
                _ => None,
            }
        })
        .collect();
    if hits.is_empty() {
        return;
    }
    let Some(feeds) = app.try_state::<Feeds>() else {
        return;
    };
    let mut map = feeds.feeds.lock().unwrap_or_else(|p| p.into_inner());
    let mut any = false;
    for feed in map.values_mut() {
        let mut changed = Vec::new();
        for line in feed.lines.iter_mut().filter(|l| l.channel == channel) {
            // V107-R34 Why it went comes along, for the note.
            let Some((gone, _)) = hits.iter().find(|(_, h)| h(&line.message)) else { continue };
            // Only a line that changes is copied.
            let fresh = match gone {
                Some(g) => line.message.would_mark(g),
                None => !line.message.has(Flag::Deleted),
            };
            if fresh {
                let mut m = (*line.message).clone();
                if let Some(g) = gone {
                    m.mark_gone(g);
                }
                m.set(Flag::Deleted);
                line.message = Arc::new(m);
                changed.push(line.clone());
            }
        }
        any |= !changed.is_empty();
        feed.pending.extend(changed.into_iter().map(|line| FeedEvent::Update { line }));
    }
    drop(map);
    if any {
        soon(app, &feeds);
    }
}

/// V118-93 Whose lines are read again.
#[derive(Clone, Copy)]
pub enum Reread<'a> {
    /// A channel's emotes came.
    Channel(&'a str),
    /// These people's personal emotes came.
    Users(&'a [String]),
    /// The global emotes came.
    All,
}

impl Reread<'_> {
    fn wants(&self, l: &FeedLine, now: i64) -> bool {
        match self {
            Reread::Channel(c) => l.channel == *c,
            Reread::Users(us) => {
                l.message.ts >= now - PERSONAL && l.message.sender_id().is_some_and(|s| us.iter().any(|u| u == s))
            }
            Reread::All => true,
        }
    }
}

/// V118-93 Emotes arrived after lines that use them were routed here.
pub fn retokenize(app: &AppHandle, who: Reread<'_>) {
    let Some(feeds) = app.try_state::<Feeds>() else { return };
    let now = super::now_ms();
    let logins: HashSet<String> = {
        let map = feeds.feeds.lock().unwrap_or_else(|p| p.into_inner());
        map.values().flat_map(|f| &f.lines).filter(|l| who.wants(l, now)).map(|l| l.channel.clone()).collect()
    };
    if logins.is_empty() {
        return;
    }
    // Read before the feeds' lock is taken again: this takes the emotes' own.
    let emotes: HashMap<String, RoomEmotes> =
        logins.into_iter().map(|l| (l.clone(), crate::emotes::feed_room(app, &l))).collect();
    let mut any = false;
    for feed in feeds.feeds.lock().unwrap_or_else(|p| p.into_inner()).values_mut() {
        any |= feed.reread(|l| emotes.get(&l.channel).filter(|_| who.wants(l, now)));
    }
    if any {
        soon(app, &feeds);
    }
}

/// The key a tab knows a line by.
fn line_key(l: &FeedLine) -> String {
    format!("{}/{}", l.channel, l.message.id)
}

/// V107-MF A tab's Clear: drops exactly the lines it hid, so lines that arrived since stay.
pub fn remove(app: &AppHandle, name: &str, keys: &[String]) {
    let Some(feeds) = app.try_state::<Feeds>() else { return };
    let alive = |w: &str| app.get_webview_window(w).is_some();
    let mut map = feeds.feeds.lock().unwrap_or_else(|p| p.into_inner());
    let Some(feed) = map.get_mut(&key(name)) else { return };
    let upto = newest(&feed.lines, keys);
    let gone = feed.take_out(keys);
    if gone.is_empty() {
        return;
    }
    // V119-25 History never brings them back.
    if let Some(ts) = upto {
        super::missed::cleared(app, &key(name), ts);
    }
    // Queued lines go first, so a removal never lands before the line it removes.
    send_pending(feed, &alive);
    send(feed, vec![FeedEvent::Remove { keys: gone }], &alive);
    drop(map);
    soon(app, &feeds);
}

/// V119-10 Someone was hidden or blocked: their lines leave Mentions and the other feeds, and quotes
/// of them are hushed, as in the chats.
pub fn drop_hidden(app: &AppHandle, rules: &Rules) {
    let Some(feeds) = app.try_state::<Feeds>() else { return };
    let logins: HashSet<String> = {
        let map = feeds.feeds.lock().unwrap_or_else(|p| p.into_inner());
        map.values().flat_map(|f| &f.lines).map(|l| l.channel.clone()).collect()
    };
    // Read before the feeds' lock is taken again: this takes the roles' own.
    let roles: HashMap<String, Option<ModRole>> =
        logins.into_iter().map(|l| (l.clone(), super::roles::best(app, &l))).collect();
    let alive = |w: &str| app.get_webview_window(w).is_some();
    let mut any = false;
    for feed in feeds.feeds.lock().unwrap_or_else(|p| p.into_inner()).values_mut() {
        let gone = feed.drop_hidden(rules, |c| roles.get(c).copied().flatten());
        any |= !gone.is_empty() || !feed.pending.is_empty();
        if !gone.is_empty() {
            // Queued lines go first, as in `remove`.
            send_pending(feed, &alive);
            send(feed, vec![FeedEvent::Remove { keys: gone }], &alive);
        }
    }
    if any {
        soon(app, &feeds);
    }
}

/// V117-04 Whether a window shows feed `name` now (a pop-out or a tab's view).
pub fn viewed(app: &AppHandle, name: &str) -> bool {
    app.try_state::<Feeds>().is_some_and(|f| {
        f.feeds.lock().unwrap_or_else(|p| p.into_inner()).get(&key(name)).is_some_and(|feed| !feed.views.is_empty())
    })
}

/// V119-25 When the newest of the lines with these keys was said.
fn newest(lines: &VecDeque<FeedLine>, keys: &[String]) -> Option<i64> {
    let wanted: HashSet<&str> = keys.iter().map(String::as_str).collect();
    lines.iter().rev().find(|l| wanted.contains(line_key(l).as_str())).map(|l| l.message.ts)
}

/// Removes the lines with these keys; returns the keys that were there.
fn drop_keys(lines: &mut VecDeque<FeedLine>, keys: &[String]) -> Vec<String> {
    let wanted: HashSet<&str> = keys.iter().map(String::as_str).collect();
    let mut gone = Vec::new();
    lines.retain(|l| {
        let k = line_key(l);
        let hit = wanted.contains(k.as_str());
        if hit {
            gone.push(k);
        }
        !hit
    });
    gone
}

/// V107-R1 Views whose window is gone leave: a closed window's channel still takes sends
/// without an error, so they never left before.
fn send(feed: &mut Feed, events: Vec<FeedEvent>, alive: &dyn Fn(&str) -> bool) {
    feed.views.retain(|(_, w, v)| alive(w) && v.send(events.clone()).is_ok());
}

fn send_pending(feed: &mut Feed, alive: &dyn Fn(&str) -> bool) {
    let events = std::mem::take(&mut feed.pending);
    if !events.is_empty() {
        send(feed, events, alive);
    }
}

/// One batch per 50 ms for all feeds: a busy rule sends a list, not an event per line.
fn soon(app: &AppHandle, feeds: &Feeds) {
    if feeds.due.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(BATCH).await;
        flush(&app);
    });
}

fn flush(app: &AppHandle) {
    let Some(feeds) = app.try_state::<Feeds>() else { return };
    // Cleared first: what lands while this runs gets a batch of its own.
    feeds.due.store(false, Ordering::Release);
    let alive = |w: &str| app.get_webview_window(w).is_some();
    let heard = feeds.heard.load(Ordering::Acquire);
    let mut news = Vec::new();
    {
        let mut map = feeds.feeds.lock().unwrap_or_else(|p| p.into_inner());
        for (name, feed) in map.iter_mut() {
            send_pending(feed, &alive);
            if heard {
                news.extend(feed.take_news(name));
            }
        }
    }
    // V107-H15 The tab bar lights a feed tab nobody is looking at.
    for n in news {
        let _ = app.emit_to("main", "feed:news", n);
    }
}

/// V119-25 The main window listens now: it gets the news so far. History can be in before it does.
pub fn hear(app: &AppHandle) {
    let feeds = app.state::<Feeds>();
    feeds.heard.store(true, Ordering::Release);
    soon(app, &feeds);
}

/// Starts streaming a feed. Returns the view id and the lines it has.
pub fn open(app: &AppHandle, name: &str, window: &str, view: View) -> (u32, Vec<FeedLine>) {
    let feeds = app.state::<Feeds>();
    let id = {
        let mut n = feeds.next_view.lock().unwrap_or_else(|p| p.into_inner());
        *n += 1;
        *n
    };
    let alive = |w: &str| app.get_webview_window(w).is_some();
    let mut map = feeds.feeds.lock().unwrap_or_else(|p| p.into_inner());
    let feed = map.entry(key(name)).or_default();
    // The new view gets these in its lines; the queue goes to the views open before it.
    send_pending(feed, &alive);
    feed.views.push((id, window.to_owned(), view));
    (id, feed.lines.iter().cloned().collect())
}

pub fn close(app: &AppHandle, view: u32) {
    let feeds = app.state::<Feeds>();
    let mut map = feeds.feeds.lock().unwrap_or_else(|p| p.into_inner());
    for feed in map.values_mut() {
        feed.views.retain(|(id, _, _)| *id != view);
    }
}

/// V107-R1 Closes every view of a window that closed or reloaded.
pub fn close_window(app: &AppHandle, window: &str) {
    let Some(feeds) = app.try_state::<Feeds>() else { return };
    let mut map = feeds.feeds.lock().unwrap_or_else(|p| p.into_inner());
    for feed in map.values_mut() {
        feed.views.retain(|(_, w, _)| w != window);
    }
}

#[cfg(test)]
mod tests {
    use cyex_chat::model::NoticeKind;

    use super::*;

    fn line() -> FeedLine {
        FeedLine {
            channel: "c".into(),
            message: Arc::new(cyex_chat::build::system(NoticeKind::Info, "hi", 0)),
            global: false,
        }
    }

    #[test]
    fn v107_mf_clear_drops_only_the_hidden_lines() {
        let mut lines: VecDeque<FeedLine> = VecDeque::new();
        for _ in 0..3 {
            lines.push_back(line());
        }
        let first = line_key(&lines[0]);
        let gone = drop_keys(&mut lines, &[first.clone(), "x/none".into()]);
        assert_eq!(gone, vec![first]);
        assert_eq!(lines.len(), 2);
    }

    fn line_id(id: &str) -> FeedLine {
        let mut l = line();
        let mut m = (*l.message).clone();
        m.id = id.into();
        l.message = Arc::new(m);
        l
    }

    /// V116-02 News not sent yet loses a line that left; a line past the cap leaves the count too.
    #[test]
    fn v116_02_news_follows_the_list() {
        let mut feed = Feed::default();
        feed.add(line_id("a"));
        feed.add(line_id("a"));
        feed.add(line_id("b"));
        feed.take_out(&["c/a".into()]);
        assert_eq!(feed.take_news("f"), Some(FeedNews { feed: "f".into(), added: vec!["c/b".into()], removed: vec![] }));
        assert_eq!(feed.take_news("f"), None, "nothing new");
        feed.take_out(&["c/b".into(), "c/none".into()]);
        assert_eq!(feed.take_news("f").unwrap().removed, ["c/b"]);
        for i in 0..=LINES {
            feed.add(line_id(&format!("x{i}")));
        }
        let n = feed.take_news("f").unwrap();
        assert_eq!((n.added.len(), n.removed.len()), (LINES, 0), "the oldest left before it was told");
        assert_eq!(n.added[0], "c/x1");
    }

    /// V119-10 Hiding someone takes what they said out of the feed and out of the count; in one chat
    /// only there. A reply to them stays, without their words.
    #[test]
    fn v119_10_hiding_someone_empties_the_feed_of_them() {
        use cyex_settings::schema::{HiddenUser, Highlights};
        let hide = |channel: &str| {
            let hidden_users = vec![HiddenUser { id: "7".into(), login: "a".into(), channel: channel.into() }];
            Rules::new(&Highlights { hidden_users, ..Highlights::default() })
        };
        let full = || {
            let mut feed = Feed::default();
            feed.add(said("m1", "7", "hi", 1));
            let mut answer = said("m2", "8", "no", 2);
            Arc::make_mut(&mut answer.message).reply = Some(Box::new(cyex_chat::model::Reply {
                parent_id: "m1".into(),
                parent_login: "a".into(),
                parent_user: "7".into(),
                parent_display: "A".into(),
                parent_body: "hi".into(),
                parent_was: None,
                thread_id: "m1".into(),
            }));
            feed.add(answer);
            feed.take_news("f");
            feed.pending.clear();
            feed
        };
        let mut feed = full();
        assert!(feed.drop_hidden(&hide("other"), |_| None).is_empty() && feed.pending.is_empty(), "hidden elsewhere");
        assert_eq!(feed.drop_hidden(&hide("c"), |_| None), ["c/m1"]);
        assert_eq!(feed.take_news("f").unwrap().removed, ["c/m1"]);
        assert_eq!(feed.pending.len(), 1);
        assert_eq!(feed.lines[0].message.reply.as_ref().unwrap().parent_body, "Message hidden");
        assert!(feed.drop_hidden(&hide("c"), |_| None).is_empty() && feed.pending.len() == 1, "told once");
        assert!(feed.drop_hidden(&hide("other"), |_| None).is_empty());
        assert_eq!(feed.lines[0].message.reply.as_ref().unwrap().parent_body, "hi", "shown again: the quote is back");
        // Blocked on Twitch, but shown where we moderate.
        let show = cyex_settings::schema::Blocked { enabled: true, show: cyex_settings::schema::BlockedShow::Moderator };
        let mut rules = Rules::new(&Highlights { blocked: show, ..Highlights::default() });
        rules.set_blocked(HashSet::from(["7".to_owned()]));
        assert!(full().drop_hidden(&rules, |_| Some(ModRole::Moderator)).is_empty());
        assert_eq!(full().drop_hidden(&rules, |_| None), ["c/m1"]);
    }

    fn old(id: &str, ts: i64, counts: bool) -> OldCopy {
        OldCopy { line: said(id, "7", "hi", ts), counts }
    }

    fn ids(feed: &Feed) -> Vec<&str> {
        feed.lines.iter().map(|l| l.message.id.as_str()).collect()
    }

    /// Tabs' histories come in any order, with live lines there already.
    #[test]
    fn v119_25_history_goes_in_by_time_and_once() {
        let mut feed = Feed::default();
        feed.add(said("live1", "7", "hi", 50));
        feed.add_old(vec![old("b1", 20, false), old("b2", 60, true)], None);
        feed.add_old(vec![old("a1", 10, false), old("b1", 20, false), old("a2", 30, true), old("a2", 30, true)], None);
        feed.add(said("live2", "7", "hi", 70));
        // The same channel under a second account.
        feed.add_old(vec![old("a1", 10, true), old("live1", 50, true), old("b2", 60, true)], None);
        assert_eq!(ids(&feed), ["a1", "b1", "a2", "live1", "b2", "live2"]);
        assert_eq!(feed.take_news("f").unwrap().added, ["c/live1", "c/b2", "c/a2", "c/live2"], "only what counts");
        assert_eq!(feed.pending.len(), 6, "one event a line, all in the next batch");
    }

    /// The time the feeds' lock is held for 200 chats with five mentions each. `--nocapture` prints it.
    #[test]
    fn v119_25_the_cost_of_adding() {
        let batches: Vec<Vec<OldCopy>> =
            (0..200).map(|c| (0..5).map(|i| old(&format!("c{c}-{i}"), i * 1_000 + (c * 37) % 200, true)).collect()).collect();
        let mut feed = Feed::default();
        let (t, mut longest) = (std::time::Instant::now(), Duration::ZERO);
        for b in batches {
            let one = std::time::Instant::now();
            feed.add_old(b, Some(-1));
            longest = longest.max(one.elapsed());
        }
        eprintln!("V119-25 adding 200 x 5 mentions: {:?}, one chat at most {longest:?}", t.elapsed());
        assert_eq!(feed.lines.len(), LINES);
        assert!(feed.lines.iter().zip(feed.lines.iter().skip(1)).all(|(a, b)| a.message.ts <= b.message.ts));
    }

    #[test]
    fn v119_25_old_lines_never_push_newer_ones_out() {
        let mut feed = Feed::default();
        for i in 0..LINES as i64 {
            feed.add(said(&format!("n{i}"), "7", "hi", 1_000 + i));
        }
        feed.take_news("f");
        feed.pending.clear();
        feed.add_old(vec![old("old", 999, true)], None);
        assert!(feed.pending.is_empty() && feed.take_news("f").is_none(), "older than all: nothing happens");
        feed.add_old(vec![old("mid", 1_001, true)], None);
        assert_eq!((feed.lines.len(), &ids(&feed)[..3]), (LINES, &["n1", "mid", "n2"][..]));
        assert_eq!(feed.take_news("f"), Some(FeedNews { feed: "f".into(), added: vec!["c/mid".into()], removed: vec!["c/n0".into()] }));
        // A page longer than the feed, into an empty one: the newest stay.
        let mut feed = Feed::default();
        feed.add_old((0..800).map(|i| old(&format!("h{i}"), i, true)).collect(), None);
        assert_eq!((feed.lines.len(), ids(&feed)[0]), (LINES, "h300"));
        assert_eq!(feed.take_news("f").unwrap().added.len(), LINES, "a count never has more than the list");
    }

    #[test]
    fn v119_25_cleared_lines_stay_away() {
        let mut feed = Feed::default();
        for (id, ts) in [("a", 10), ("b", 20), ("c", 30)] {
            feed.add(said(id, "7", "hi", ts));
        }
        let keys = ["c/a".to_owned(), "c/b".to_owned()];
        let upto = newest(&feed.lines, &keys);
        assert_eq!(upto, Some(20), "a line that came after the click stays");
        feed.take_out(&keys);
        feed.add_old(vec![old("a", 10, false), old("b", 20, false), old("d", 25, true)], upto);
        assert_eq!(ids(&feed), ["d", "c"]);
        let mut never = Feed::default();
        never.add_old(vec![old("a", 10, false)], None);
        assert_eq!(ids(&never), ["a"], "never cleared: all of it");
        assert_eq!(newest(&never.lines, &["x/y".into()]), None);
    }

    // V116-11 One message from two sources (an open chat, the firehose) is one line and one count.
    #[test]
    fn v116_11_one_message_from_two_sources_is_one_line() {
        let mut feed = Feed::default();
        let mut firehose = line_id("m1");
        firehose.global = true;
        feed.add(line_id("m1"));
        feed.add(firehose);
        assert_eq!(feed.lines.len(), 1);
        assert_eq!(feed.take_news("f").unwrap().added, ["c/m1"]);
    }

    fn said(id: &str, user: &str, text: &str, ts: i64) -> FeedLine {
        let raw = format!(
            "@id={id};room-id=1;user-id={user};display-name=A;tmi-sent-ts={ts} :a!a@a.tmi.twitch.tv PRIVMSG #c :{text}"
        );
        let mut colors = cyex_chat::build::Colors::default();
        let mut ctx = cyex_chat::build::Ctx::new(None, &mut colors, 0);
        let line = cyex_chat::irc::Line::parse(&raw).unwrap();
        let Some(cyex_chat::build::Incoming::Message(m)) = cyex_chat::build::build(&line, &mut ctx) else { panic!() };
        FeedLine { channel: "c".into(), message: Arc::new(m), global: true }
    }

    fn emotes(names: &[&str]) -> RoomEmotes {
        use cyex_chat::model::Provider;
        use cyex_emotes::{Emote, EmoteSet, Lookup, Scope};
        let list = names.iter().map(|n| Emote::new(Provider::Bttv, *n, *n)).collect();
        let set = EmoteSet::new("s", Provider::Bttv, Scope::Channel, list);
        RoomEmotes { lookup: Arc::new(Lookup::build([&set])), ..RoomEmotes::default() }
    }

    /// The looks come as an update of the same line: same id and place, not counted again (a ping goes
    /// out only where a line is routed), and a deletion in between stays.
    #[test]
    fn v118_93_late_emotes_update_the_line_and_are_no_news() {
        use cyex_chat::model::Fragment;
        let mut feed = Feed::default();
        feed.add(said("m1", "7", "hey KEKW", 1));
        let mut gone = said("m2", "7", "KEKW", 2);
        Arc::make_mut(&mut gone.message).set(Flag::Deleted);
        feed.add(gone);
        feed.add(said("m3", "8", "nothing here", 3));
        feed.pending.clear();
        assert_eq!(feed.take_news("f").unwrap().added.len(), 3);
        let found = emotes(&["KEKW"]);
        assert!(feed.reread(|_| Some(&found)));
        assert_eq!(feed.take_news("f"), None);
        let updated: Vec<&FeedLine> = feed
            .pending
            .iter()
            .map(|e| match e {
                FeedEvent::Update { line } => line,
                e => panic!("{e:?}"),
            })
            .collect();
        assert_eq!(updated.iter().map(|l| l.message.id.as_str()).collect::<Vec<_>>(), ["m1", "m2"]);
        assert!(updated[0].message.body.iter().any(|f| matches!(f, Fragment::Emote { name, .. } if &**name == "KEKW")));
        assert!(updated[1].message.has(Flag::Deleted));
        assert_eq!(feed.lines.iter().map(|l| l.message.id.as_str()).collect::<Vec<_>>(), ["m1", "m2", "m3"]);
        // The same emotes again change nothing.
        feed.pending.clear();
        assert!(!feed.reread(|_| Some(&found)));
        assert!(feed.pending.is_empty());
    }

    #[test]
    fn v118_93_only_the_lines_meant_are_read_again() {
        let l = said("m1", "7", "x", 1_000_000);
        let now = 1_000_000 + PERSONAL;
        assert!(Reread::Channel("c").wants(&l, now) && !Reread::Channel("d").wants(&l, now));
        assert!(Reread::Users(&["7".into()]).wants(&l, now));
        assert!(!Reread::Users(&["7".into()]).wants(&l, now + 1), "an old line keeps what it had");
        assert!(!Reread::Users(&["8".into()]).wants(&l, now));
        assert!(Reread::All.wants(&l, now + 1));
    }

    #[test]
    fn v107_r1_views_of_closed_windows_leave() {
        let mut feed = Feed::default();
        for i in 0..1000 {
            feed.views.push((i, format!("pop{i}"), Channel::new(|_| Ok(()))));
        }
        feed.views.push((1000, "main".into(), Channel::new(|_| Ok(()))));
        send(&mut feed, vec![FeedEvent::Line { line: line() }], &|w| w == "main");
        assert_eq!(feed.views.len(), 1);
        assert_eq!(feed.views[0].1, "main");
    }

    #[test]
    fn queued_lines_go_out_in_one_send_to_the_views_open_before() {
        use std::sync::atomic::AtomicUsize;
        let sends = Arc::new(AtomicUsize::new(0));
        let counted = |n: &Arc<AtomicUsize>| {
            let n = n.clone();
            Channel::new(move |_| {
                n.fetch_add(1, Ordering::Relaxed);
                Ok(())
            })
        };
        let mut feed = Feed::default();
        feed.views.push((1, "main".into(), counted(&sends)));
        for _ in 0..20 {
            feed.pending.push(FeedEvent::Line { line: line() });
        }
        send_pending(&mut feed, &|_| true);
        assert_eq!(sends.load(Ordering::Relaxed), 1);
        assert!(feed.pending.is_empty());
        // Nothing queued: nothing sent.
        send_pending(&mut feed, &|_| true);
        assert_eq!(sends.load(Ordering::Relaxed), 1);
    }
}
