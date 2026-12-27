//! F1 Chat search: one chat, or every joined chat (C29). Rooms the line budget shrank keep
//! only `cyex_chat::BACKGROUND` lines (V108-C01), so for ones that dropped lines the search also
//! reads the history service, best effort, up to the scrollback. Those lines come back as
//! history, like any other loaded from the service. Fetched lines are kept briefly, so
//! typing a query doesn't fetch again on every key. V114-M4 Kept up to `KEEP_LINES` over all
//! chats. V114-M36 Past that, a channel keeps only its hits for the query it was fetched for:
//! typing on narrows the query, so those hits serve every next key without a fetch, while
//! 200 chats fit (a few hits each, where their whole history would not). A query that is not
//! narrower (a deleted letter, a new operator) fetches again.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cyex_chat::Room;
use cyex_chat::model::ChatMessage;
use cyex_chat::search::Query;
use cyex_settings::Partition;
use cyex_settings::schema::Chat as ChatSettings;
use cyex_twitch::pace::Lane;
use tauri::{AppHandle, Manager};

use super::feeds::FeedLine;
use super::{Chat, now_ms};

/// Most results.
const MAX: usize = 300;
/// How long fetched history serves later queries.
const KEEP: Duration = Duration::from_secs(30);
/// A slow history service doesn't hold the search up longer.
const WAIT: Duration = Duration::from_secs(3);
/// The history service keeps no more.
const SERVICE_MAX: usize = 800;
/// V114-M4 Fetched lines kept at most, over all chats (an all-chats search over 200 shrunk
/// ones fetched 160.000).
const KEEP_LINES: usize = 8_000;

type Lines = Arc<Vec<Arc<ChatMessage>>>;

/// History fetched for searches, by login.
#[derive(Default)]
struct Fetched {
    map: Mutex<HashMap<String, (Instant, Kept)>>,
    /// V119-22 Goes up when who is hidden changes: what was read before still has their lines.
    turn: AtomicU64,
}

impl Fetched {
    fn map(&self) -> MutexGuard<'_, HashMap<String, (Instant, Kept)>> {
        self.map.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn turn(&self) -> u64 {
        self.turn.load(Ordering::SeqCst)
    }

    fn forget(&self) {
        let mut map = self.map();
        self.turn.fetch_add(1, Ordering::SeqCst);
        map.clear();
    }

    /// Keeps a fetch that began in `turn`, unless its lines are out of date by now.
    fn land(&self, turn: u64, login: String, lines: Lines, q: &Query, raw: &str) -> bool {
        let mut map = self.map();
        self.turn() == turn && keep(&mut map, login, lines, q, raw)
    }
}

/// V119-22 Who is hidden or blocked changed: the fetched lines were read with the old rules.
pub fn forget(app: &AppHandle) {
    if let Some(fetched) = app.try_state::<Fetched>() {
        fetched.forget();
    }
}

/// V114-M36 What a fetch left for later queries.
enum Kept {
    /// Every line: serves any query.
    All(Lines),
    /// Only the lines matching `query`: serves it and any query narrower.
    Hits { query: String, lines: Lines },
}

impl Kept {
    fn lines(&self) -> &Lines {
        match self {
            Kept::All(l) | Kept::Hits { lines: l, .. } => l,
        }
    }

    /// Whether these lines hold every hit of `q`. `seen` keeps each kept query's answer, so
    /// 200 chats kept for the same query parse it once.
    fn serves<'a>(&'a self, q: &Query, seen: &mut HashMap<&'a str, bool>) -> bool {
        match self {
            Kept::All(_) => true,
            Kept::Hits { query, .. } => *seen.entry(query).or_insert_with(|| q.narrows(&Query::parse(query))),
        }
    }
}

pub fn init(app: &AppHandle) {
    app.manage(Fetched::default());
}

/// Whether a search should also read the history service for this room: it's in the
/// background and dropped lines.
fn cut(room: &Room) -> bool {
    room.background() && room.trimmed()
}

/// Messages matching a search, oldest first. `view` searches its own chat; `None`
/// searches every joined chat.
pub async fn search(app: &AppHandle, view: Option<u32>, query: &str) -> Result<Vec<FeedLine>, String> {
    let q = Query::parse(query);
    if q.is_empty() {
        return Ok(Vec::new());
    }
    // A pattern that doesn't compile would find nothing: say so instead.
    if q.has_bad_pattern() {
        return Err("Not a valid pattern".into());
    }
    let (mut out, mut back, scrollback) = {
        let chat = app.state::<Chat>();
        let inner = chat.lock();
        let only = match view {
            Some(v) => Some(inner.views.get(&v).map(|v| v.0.clone()).ok_or("This chat is closed.")?),
            None => None,
        };
        let mut out = Vec::new();
        let mut back = Vec::new();
        for (key, entry) in &inner.rooms {
            if only.as_ref().is_some_and(|o| o != key) {
                continue;
            }
            if cut(&entry.room) {
                back.push(key.1.clone());
            }
            for m in entry.room.snapshot().messages {
                if q.matches(&m, &key.1) {
                    out.push(FeedLine { channel: key.1.clone(), message: m, global: false });
                }
            }
        }
        (out, back, chat.scrollback.load(Ordering::Relaxed))
    };
    back.sort_unstable();
    back.dedup();
    if !back.is_empty() && app.state::<crate::settings::Settings>().read::<ChatSettings>(Partition::Chat).history {
        out.extend(older(app, back, scrollback.min(SERVICE_MAX), &q, query).await);
    }
    Ok(finish(out))
}

/// Each line once (the kept copy first), oldest first, the newest `MAX`.
fn finish(out: Vec<FeedLine>) -> Vec<FeedLine> {
    let mut seen = HashSet::new();
    let mut out: Vec<FeedLine> = out.into_iter().filter(|l| seen.insert(l.message.id.clone())).collect();
    out.sort_by_key(|l| l.message.ts);
    let skip = out.len().saturating_sub(MAX);
    out.drain(..skip);
    out
}

/// Lines of these channels from the history service that match `q`, from the last `KEEP` or
/// fetched now. A channel that fails or takes too long is left out.
async fn older(app: &AppHandle, logins: Vec<String>, limit: usize, q: &Query, raw: &str) -> Vec<FeedLine> {
    let fetched = app.state::<Fetched>();
    let (turn, (mut out, missing)) = {
        let mut map = fetched.map();
        map.retain(|_, (at, _)| at.elapsed() < KEEP);
        (fetched.turn(), cached(&map, logins, q))
    };
    let mut set = tokio::task::JoinSet::new();
    for login in missing {
        let app = app.clone();
        set.spawn(async move {
            let lines = tokio::time::timeout(WAIT, fetch(&app, &login, limit)).await.ok().flatten()?;
            Some((login, lines))
        });
    }
    let mut kept_any = false;
    // V114-M4 Each fetch is searched as it lands; its lines stay only while under the cap.
    while let Some(done) = set.join_next().await {
        let Ok(Some((login, lines))) = done else { continue };
        out.extend(hits(q, &login, &lines));
        kept_any |= fetched.land(turn, login, lines, q, raw);
    }
    if kept_any {
        // Let go of them once they're stale, searched again or not.
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(KEEP).await;
            let fetched = app.state::<Fetched>();
            fetched.map().retain(|_, (at, _)| at.elapsed() < KEEP);
        });
    }
    // Someone was hidden meanwhile: rather no old lines this once than theirs.
    if fetched.turn() != turn {
        out.clear();
    }
    out
}

fn hits(q: &Query, login: &str, lines: &[Arc<ChatMessage>]) -> Vec<FeedLine> {
    lines
        .iter()
        .filter(|m| q.matches(m, login))
        .map(|m| FeedLine { channel: login.to_owned(), message: m.clone(), global: false })
        .collect()
}

/// V114-M36 The hits of `q` the kept fetches serve, and the logins to fetch.
fn cached(map: &HashMap<String, (Instant, Kept)>, logins: Vec<String>, q: &Query) -> (Vec<FeedLine>, Vec<String>) {
    let mut out = Vec::new();
    let mut missing = Vec::new();
    let mut seen = HashMap::new();
    for login in logins {
        match map.get(&login).filter(|(_, k)| k.serves(q, &mut seen)) {
            Some((_, kept)) => out.extend(hits(q, &login, kept.lines())),
            None => missing.push(login),
        }
    }
    (out, missing)
}

/// V114-M4 Keeps a fetch for later queries while all kept stay under `KEEP_LINES`. V114-M36
/// Every line while they take up to half of it (the other half stays for hits), else only the
/// hits of `q` (`raw`), else nothing. It replaces what the channel had kept.
fn keep(map: &mut HashMap<String, (Instant, Kept)>, login: String, lines: Lines, q: &Query, raw: &str) -> bool {
    map.remove(&login);
    let kept: usize = map.values().map(|(_, k)| k.lines().len()).sum();
    let kept = if kept + lines.len() <= KEEP_LINES / 2 {
        Kept::All(lines)
    } else {
        let hits: Vec<Arc<ChatMessage>> = lines.iter().filter(|m| q.matches(m, &login)).cloned().collect();
        if kept + hits.len() > KEEP_LINES {
            return false;
        }
        Kept::Hits { query: raw.to_owned(), lines: Arc::new(hits) }
    };
    map.insert(login, (Instant::now(), kept));
    true
}

/// One channel's history lines, read the way the chat would show them (the user's rules
/// apply), each marked as history.
async fn fetch(app: &AppHandle, login: &str, limit: usize) -> Option<Lines> {
    let http = app.state::<crate::auth::Auth>().http.clone();
    let lines = cyex_twitch::recent::recent_messages(&http, login, limit as u32, Lane::Front).await.ok()?;
    let emotes = crate::emotes::room(app, None, login);
    let mut room = Room::new(login, None);
    room.set_keep(limit);
    room.set_rules(super::rules::current(app));
    Some(Arc::new(room.history(&lines, now_ms(), &emotes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyex_chat::irc::Line;
    use cyex_chat::tokenize::NoEmotes;

    fn room(lines: usize) -> Room {
        let mut r = Room::new("chan", None);
        r.set_keep(1000);
        for i in 0..lines {
            let raw = format!("@id=m{i};tmi-sent-ts={i};user-id=7 :a!a@a PRIVMSG #chan :hi");
            r.handle_line(&Line::parse(&raw).unwrap(), i as i64, &NoEmotes);
        }
        r
    }

    #[test]
    fn v107_only_background_rooms_that_dropped_lines_read_the_service() {
        let mut small = room(100);
        small.set_background(true);
        assert!(!cut(&small), "has all it ever had");
        let mut big = room(400);
        big.set_background(true);
        assert!(cut(&big));
        big.set_background(false);
        assert!(!cut(&big), "shown: it keeps the scrollback");
    }

    #[test]
    fn v119_22_nothing_fetched_outlasts_a_change_of_who_is_hidden() {
        let (f, q) = (Fetched::default(), Query::parse("hi"));
        let lines = || Arc::new(room(3).snapshot().messages);
        let turn = f.turn();
        assert!(f.land(turn, "a".into(), lines(), &q, "hi"));
        assert_eq!(cached(&f.map(), vec!["a".into()], &q).0.len(), 3);
        f.forget();
        assert!(f.map().is_empty());
        assert!(!f.land(turn, "a".into(), lines(), &q, "hi"), "a fetch from before");
        assert!(f.map().is_empty());
        assert!(f.land(f.turn(), "a".into(), lines(), &q, "hi"));
    }

    fn line(id: &str, ts: i64) -> FeedLine {
        let mut m = (*room(1).snapshot().messages[0]).clone();
        m.id = id.into();
        m.ts = ts;
        FeedLine { channel: "chan".into(), message: Arc::new(m), global: false }
    }

    #[test]
    fn v107_service_lines_merge_by_time_without_doubles() {
        // Kept lines first, then the service's: the overlap shows once.
        let out = finish(vec![line("b", 20), line("c", 30), line("a", 10), line("b", 20)]);
        let ids: Vec<&str> = out.iter().map(|l| l.message.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
        let many: Vec<FeedLine> = (0..400).map(|i| line(&format!("m{i}"), i)).collect();
        let out = finish(many);
        assert_eq!((out.len(), out[0].message.id.as_str()), (MAX, "m100"), "the newest");
    }

    fn kept_lines(map: &HashMap<String, (Instant, Kept)>) -> usize {
        map.values().map(|(_, k)| k.lines().len()).sum()
    }

    #[test]
    fn v114_m4_fetched_lines_kept_stay_under_the_cap() {
        let page: Lines = Arc::new(room(SERVICE_MAX).snapshot().messages);
        let mut map = HashMap::new();
        let q = Query::parse("hi");
        let mut kept = 0;
        for i in 0..200 {
            kept += usize::from(keep(&mut map, format!("c{i}"), page.clone(), &q, "hi"));
        }
        assert_eq!(kept, KEEP_LINES / SERVICE_MAX, "every line is a hit: as many as whole pages fit");
        assert!(kept_lines(&map) <= KEEP_LINES);
    }

    /// A service page of `SERVICE_MAX` lines: `hello` every 100th, `hi` the rest.
    fn page() -> Lines {
        let mut r = Room::new("chan", None);
        r.set_keep(SERVICE_MAX);
        for i in 0..SERVICE_MAX {
            let text = if i % 100 == 0 { "hello there" } else { "hi" };
            let raw = format!("@id=m{i};tmi-sent-ts={i};user-id=7 :a!a@a PRIVMSG #chan :{text}");
            r.handle_line(&Line::parse(&raw).unwrap(), i as i64, &NoEmotes);
        }
        Arc::new(r.snapshot().messages)
    }

    #[test]
    fn v114_m36_typing_on_is_served_without_a_fetch_for_200_chats() {
        let page = page();
        let logins: Vec<String> = (0..200).map(|i| format!("c{i}")).collect();
        let mut map = HashMap::new();
        let q = Query::parse("hel");
        for l in &logins {
            assert!(keep(&mut map, l.clone(), page.clone(), &q, "hel"), "{l} kept");
        }
        assert!(kept_lines(&map) <= KEEP_LINES);
        // The next keys narrow it: no fetch, the same hits.
        for typed in ["hell", "hello", "hello there"] {
            let (out, missing) = cached(&map, logins.clone(), &Query::parse(typed));
            assert!(missing.is_empty(), "{typed}: {} to fetch", missing.len());
            assert_eq!(out.len(), 200 * SERVICE_MAX / 100);
        }
        // A deleted letter widens it: kept hits don't hold every match.
        let (_, missing) = cached(&map, logins.clone(), &Query::parse("he"));
        assert_eq!(missing.len(), 200 - KEEP_LINES / 2 / SERVICE_MAX, "whole pages kept serve it");
        // A fetch for a wider query replaces the channel's hits.
        let wide = Query::parse("h");
        keep(&mut map, "c199".into(), page.clone(), &wide, "h");
        assert!(kept_lines(&map) <= KEEP_LINES);
    }
}
