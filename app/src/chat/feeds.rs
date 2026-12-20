//! F4 Feed tabs: messages that match a rule with "Also show in" are copied into the feed
//! with that name, from every joined chat. Mentions (V104-01) and global mentions from
//! the firehose (V104-02) go to the one named "Mentions". A feed keeps its last lines while no tab shows
//! it, and deletions and timeouts in the source chat apply to the copies too.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cyex_chat::model::{ChatMessage, Flag, Gone, RoomEvent};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

/// Lines a feed keeps.
const LINES: usize = 500;
/// What reaches a feed goes out together after this long, like chat's own batches.
const BATCH: Duration = Duration::from_millis(50);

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
    /// A copy was deleted in its chat.
    Update {
        line: FeedLine,
    },
    /// V107-MF Cleared in a tab: these `channel/id` keys are gone.
    Remove {
        keys: Vec<String>,
    },
}

type View = Channel<Vec<FeedEvent>>;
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

impl Feed {
    /// A line in, unless the feed has that message already (an open chat's and the firehose's
    /// copy show once). Past the cap the oldest goes.
    fn add(&mut self, line: FeedLine) {
        if self.lines.iter().any(|l| l.message.id == line.message.id) {
            return;
        }
        if self.lines.len() >= LINES
            && let Some(old) = self.lines.pop_front()
        {
            self.settle([line_key(&old)]);
        }
        self.added.push(line_key(&line));
        self.lines.push_back(line.clone());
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
    let gone = feed.take_out(keys);
    if gone.is_empty() {
        return;
    }
    // Queued lines go first, so a removal never lands before the line it removes.
    send_pending(feed, &alive);
    send(feed, vec![FeedEvent::Remove { keys: gone }], &alive);
    drop(map);
    soon(app, &feeds);
}

/// V114-44 Takes every copy of a message out of a feed, as a Clear would.
/// V117-04 Whether a window shows feed `name` now (a pop-out or a tab's view).
pub fn viewed(app: &AppHandle, name: &str) -> bool {
    app.try_state::<Feeds>().is_some_and(|f| {
        f.feeds.lock().unwrap_or_else(|p| p.into_inner()).get(&key(name)).is_some_and(|feed| !feed.views.is_empty())
    })
}

pub fn remove_id(app: &AppHandle, name: &str, id: &str) {
    let Some(feeds) = app.try_state::<Feeds>() else { return };
    let keys: Vec<String> = {
        let map = feeds.feeds.lock().unwrap_or_else(|p| p.into_inner());
        let Some(feed) = map.get(&key(name)) else { return };
        feed.lines.iter().filter(|l| l.message.id == id).map(line_key).collect()
    };
    if !keys.is_empty() {
        remove(app, name, &keys);
    }
}

/// Removes the lines with these keys; returns the keys that were there.
fn drop_keys(lines: &mut VecDeque<FeedLine>, keys: &[String]) -> Vec<String> {
    let wanted: std::collections::HashSet<&str> = keys.iter().map(String::as_str).collect();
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
    let mut news = Vec::new();
    {
        let mut map = feeds.feeds.lock().unwrap_or_else(|p| p.into_inner());
        for (name, feed) in map.iter_mut() {
            send_pending(feed, &alive);
            news.extend(feed.take_news(name));
        }
    }
    // V107-H15 The tab bar lights a feed tab nobody is looking at.
    for n in news {
        let _ = app.emit_to("main", "feed:news", n);
    }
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

    /// The main window's rule (feedNews.ts `unseen`): a line counts from its news until it leaves.
    fn counted(unseen: &mut Vec<String>, news: Option<FeedNews>) {
        let Some(n) = news else { return };
        unseen.retain(|k| !n.removed.contains(k));
        unseen.extend(n.added);
    }

    #[derive(Clone, Copy, Debug)]
    enum Order {
        /// The open chat's copy reaches Mentions first (the usual case).
        ChatFirst,
        /// logs.cyex.app's firehose beats the chat.
        FirehoseFirst,
    }

    /// V116-02 The Global mentions badge counted a line that the list then let go of (V114-44:
    /// a mention in a tabbed chat is left out where a Mentions tab exists; when the firehose
    /// came first, its copy was shown, counted, then taken out). Every combination: the count
    /// is what the list has. Both paths run as `global::Reader::matched` and `direct_mention` do.
    #[test]
    fn v116_02_the_count_is_what_the_list_has() {
        use super::super::overlap::{self, Overlap};
        use std::time::{Duration, Instant};
        const DEST: &str = "Global mentions";
        let mut cases = 0;
        for on in [true, false] {
            for tab in [true, false] {
                for dest in [Some(DEST), Some("pings"), None] {
                    // None: not in a tabbed chat. `to_mentions`: the chat's own rules put it in
                    // Mentions (your name) or not (a word only the global list has).
                    for chat in [None, Some(Order::ChatFirst), Some(Order::FirehoseFirst)] {
                        for to_mentions in [true, false] {
                            let (mut feed, mut o, mut unseen) = (Feed::default(), Overlap::default(), Vec::new());
                            let t = Instant::now();
                            let global = |feed: &mut Feed, o: &mut Overlap| {
                                let mut routes: Vec<String> = dest.iter().map(|d| (*d).to_owned()).collect();
                                let _ = overlap::leave_out(&mut routes, dest, tab && dest.is_some(), o, "m1", t);
                                if !routes.is_empty() {
                                    feed.add(line_id("m1"));
                                }
                            };
                            let direct = |feed: &mut Feed, o: &mut Overlap| {
                                if !to_mentions || !tab {
                                    return;
                                }
                                if o.direct("m1", t + Duration::from_millis(5)) {
                                    feed.take_out(&["c/m1".to_owned()]);
                                }
                            };
                            if on {
                                match chat {
                                    None => global(&mut feed, &mut o),
                                    Some(Order::ChatFirst) => {
                                        direct(&mut feed, &mut o);
                                        counted(&mut unseen, feed.take_news("g"));
                                        global(&mut feed, &mut o);
                                    }
                                    Some(Order::FirehoseFirst) => {
                                        global(&mut feed, &mut o);
                                        counted(&mut unseen, feed.take_news("g"));
                                        direct(&mut feed, &mut o);
                                    }
                                }
                            }
                            counted(&mut unseen, feed.take_news("g"));
                            let listed = on && dest.is_some() && !(tab && chat.is_some() && to_mentions);
                            let case = format!("on {on} tab {tab} dest {dest:?} chat {chat:?} to_mentions {to_mentions}");
                            assert_eq!(feed.lines.len(), usize::from(listed), "list: {case}");
                            assert_eq!(unseen.len(), feed.lines.len(), "count: {case}");
                            cases += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(cases, 72);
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
