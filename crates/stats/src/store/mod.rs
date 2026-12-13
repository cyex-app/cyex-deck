//! V115-ST1 V115-ST2 The store: `<config>\stats\`. Nothing is read until the first count or
//! query; then names, the stream index and (once) the all-time totals. Each report appends
//! once; side files are written whole by `flush` (the app calls it at most once a minute,
//! before queries and at exit). Callers keep it behind a lock and off the UI thread.

pub mod backup;
pub mod compact;
mod delete;
mod export;
pub mod files;
pub mod retain;

pub use export::FORMAT_NAME;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::path::PathBuf;

use cyex_settings::schema::{KeepFor, StatsSettings};
use time::Date;

use self::files::{Health, Paths};
use crate::clock::{self, Offset};
use crate::dedup::Dedup;
use crate::keys::{self, Stream};
use crate::milestones;
use crate::model::{WatchKind, WatchMilestone, WatchReport, WatchStatus};
use crate::piece::Piece;
use crate::range;
use crate::rules;
use crate::side::{ChatMonth, Clips, Meta, Milestones, Names, PART_TOL, Resume, StreamRec, Streams};
use crate::totals::Totals;

/// A current month over this size is compacted at the first write of a run.
const COMPACT_OVER: u64 = 256 * 1024;
/// Parsed watch months kept for queries.
const CACHED_MONTHS: usize = 3;

pub type Now = dyn Fn() -> i64 + Send + Sync;

/// What is read once: meta, names, milestones and where each stream's record lives.
pub(crate) struct Index {
    pub meta: Meta,
    pub names: Names,
    pub milestones: Milestones,
    /// Stream key -> the month file holding its record.
    pub homes: HashMap<String, String>,
    /// VOD id -> stream key.
    pub links: HashMap<String, String>,
}

#[derive(Default)]
struct Dirty {
    meta: bool,
    names: bool,
    milestones: bool,
    streams: BTreeSet<String>,
    clips: BTreeSet<String>,
}

/// What a write did.
#[derive(Debug, Default)]
pub struct Written {
    /// Something new is on disk or waiting in memory.
    pub changed: bool,
    /// Milestones crossed now (not the silent first check).
    pub reached: Vec<WatchMilestone>,
}

/// A VOD the app saw in a list or opened (V115-ST10).
#[derive(Clone, Debug, Default)]
pub struct VodFact {
    pub id: String,
    /// `archive`, `highlight` or `upload`.
    pub kind: String,
    pub published_secs: i64,
    pub length_s: f64,
}

/// V115-ST11 One emote of a sent message, as chat found it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SentEmote {
    /// `twitch`, `seventv`, `bttv`, `ffz` or `cyextv`.
    pub provider: String,
    pub id: String,
    pub name: String,
    /// V115-ST24 Chat drew it moving (its `animated` look).
    pub animated: bool,
}

impl SentEmote {
    pub fn new(provider: &str, id: &str, name: &str, animated: bool) -> Self {
        Self { provider: provider.into(), id: id.into(), name: name.into(), animated }
    }
}

pub struct Store {
    pub(crate) paths: Paths,
    pub(crate) off: Box<Offset>,
    now: Box<Now>,
    pub(crate) health: Health,
    pub(crate) index: Option<Index>,
    pub(crate) totals: Option<Totals>,
    primed: bool,
    dedup: Dedup,
    streams: BTreeMap<String, Streams>,
    clips: BTreeMap<String, Clips>,
    /// Chat counts not written yet: (account, month).
    chat: BTreeMap<(String, String), ChatMonth>,
    dirty: Dirty,
    cache: Vec<(String, Vec<Piece>)>,
    started: bool,
    backed_up: Option<Date>,
    /// Recent deletes, for pieces measured before them that arrive after.
    erased: delete::Erased,
}

impl Store {
    /// No IO.
    pub fn new(root: PathBuf, off: Box<Offset>, now: Box<Now>) -> Self {
        Self {
            paths: Paths::new(root),
            off,
            now,
            health: Health::default(),
            index: None,
            totals: None,
            primed: false,
            dedup: Dedup::default(),
            streams: BTreeMap::new(),
            clips: BTreeMap::new(),
            chat: BTreeMap::new(),
            dirty: Dirty::default(),
            cache: Vec::new(),
            started: false,
            backed_up: None,
            erased: delete::Erased::default(),
        }
    }

    pub fn now(&self) -> i64 {
        (self.now)()
    }

    pub(crate) fn today(&self) -> Date {
        clock::local_day(self.now(), &*self.off)
    }

    fn day_label(&self) -> String {
        clock::day_key(self.today())
    }

    pub(crate) fn index(&mut self) -> &mut Index {
        if self.index.is_none() {
            let day = self.day_label();
            let p = self.paths.clone();
            let meta = files::read_json::<Meta>(&p, &p.file(files::META), &day, &mut self.health);
            let names = files::read_json::<Names>(&p, &p.file(files::NAMES), &day, &mut self.health);
            let milestones = files::read_json::<Milestones>(&p, &p.file(files::MILESTONES), &day, &mut self.health);
            let mut homes = HashMap::new();
            let mut links = HashMap::new();
            for m in p.streams_months() {
                let s = files::read_json::<Streams>(&p, &p.streams(&m), &day, &mut self.health);
                for k in s.streams.keys() {
                    homes.insert(k.clone(), m.clone());
                }
                links.extend(s.vods);
            }
            self.index = Some(Index { meta, names, milestones, homes, links });
        }
        self.index.as_mut().expect("just set")
    }

    /// All-time totals, from one scan.
    pub(crate) fn totals(&mut self) -> &mut Totals {
        if self.totals.is_none() {
            self.write_chat().ok();
            let day = self.day_label();
            let p = self.paths.clone();
            self.index();
            let mut t = Totals::default();
            for m in p.watch_months() {
                let mut pieces = self.month_pieces(&m);
                self.resolve_all(&mut pieces);
                t.add_month(&pieces, &*self.off);
            }
            for a in p.chat_accounts() {
                for m in p.chat_months(&a) {
                    let month = files::read_json::<ChatMonth>(&p, &p.chat(&a, &m), &day, &mut self.health);
                    t.add_chat(&a, &month, &self.index.as_ref().expect("index").names);
                }
            }
            self.totals = Some(t);
        }
        self.totals.as_mut().expect("just set")
    }

    /// `@login` channel keys and linked `v<id>` stream keys, as the reads show them.
    pub(crate) fn resolve_all(&mut self, pieces: &mut [Piece]) {
        let ix = self.index();
        for p in pieces {
            let c = ix.names.resolve(&p.c);
            if c != p.c {
                p.c = c.to_owned();
            }
            if let Some(Stream::Vod(id)) = keys::parse(&p.t)
                && let Some(k) = ix.links.get(id)
            {
                p.t = k.clone();
            }
        }
    }

    /// One month's pieces as stored, through the cache.
    pub(crate) fn month_pieces(&mut self, month: &str) -> Vec<Piece> {
        if let Some(i) = self.cache.iter().position(|(m, _)| m == month) {
            let hit = self.cache.remove(i);
            let out = hit.1.clone();
            self.cache.push(hit);
            return out;
        }
        let day = self.day_label();
        let pieces = files::read_watch(&self.paths, &self.paths.watch(month), &day, &mut self.health);
        self.cache.push((month.to_owned(), pieces.clone()));
        if self.cache.len() > CACHED_MONTHS {
            self.cache.remove(0);
        }
        pieces
    }

    /// The query cache goes (2 min after the last query).
    pub fn drop_cache(&mut self) {
        self.cache = Vec::new();
    }

    /// Side files or chat counts wait to be written.
    pub fn pending(&self) -> bool {
        let d = &self.dirty;
        d.meta || d.names || d.milestones || !d.streams.is_empty() || !d.clips.is_empty() || !self.chat.is_empty()
    }

    // ---- Writing ----

    /// Totals ready; the first check of a run marks what is already passed, without cards.
    fn prime(&mut self) {
        self.totals();
        if self.primed {
            return;
        }
        let (now, today) = (self.now(), self.today());
        let t = self.totals.as_ref().expect("totals");
        let ix = self.index.as_mut().expect("index");
        if !milestones::check(t, &mut ix.milestones.reached, now, today).is_empty() {
            self.dirty.milestones = true;
        }
        self.primed = true;
    }

    fn crossed(&mut self) -> Vec<WatchMilestone> {
        let (now, today) = (self.now(), self.today());
        let t = self.totals.as_ref().expect("totals");
        let ix = self.index.as_mut().expect("index");
        let fresh = milestones::check(t, &mut ix.milestones.reached, now, today);
        if fresh.is_empty() {
            return Vec::new();
        }
        self.dirty.milestones = true;
        let since = ix.meta.since.as_deref().and_then(clock::parse_day);
        fresh.iter().filter_map(|id| milestones::describe(id, now, &ix.names, since, t, &*self.off)).collect()
    }

    /// Retention and compaction at the first write of a run and of a month; daily copies.
    fn housekeeping(&mut self, keep: KeepFor) -> io::Result<()> {
        let now = self.now();
        let today = self.today();
        let cur = clock::utc_month(now);
        let mut gone = false;
        if !self.started {
            self.started = true;
            if let Some(oldest) = retain::oldest_kept(clock::parse_month(&cur).unwrap_or(today), keep) {
                gone |= retain::apply(&self.paths, &oldest)?;
            }
            let path = self.paths.watch(&cur);
            if std::fs::metadata(&path).is_ok_and(|m| m.len() > COMPACT_OVER) {
                self.compact_month(&cur)?;
            }
        }
        let last = self.index().meta.last.clone();
        if last.as_deref() != Some(cur.as_str()) {
            if let Some(prev) = last.filter(|p| p.as_str() < cur.as_str()) {
                self.compact_month(&prev)?;
                if let Some(oldest) = retain::oldest_kept(clock::parse_month(&cur).unwrap_or(today), keep) {
                    gone |= retain::apply(&self.paths, &oldest)?;
                }
            }
            self.index().meta.last = Some(cur.clone());
            self.dirty.meta = true;
        }
        if gone {
            self.after_removal();
        }
        if self.backed_up != Some(today) {
            self.backed_up = Some(today);
            let mut list = vec![
                self.paths.file(files::META),
                self.paths.file(files::NAMES),
                self.paths.file(files::MILESTONES),
                self.paths.watch(&cur),
                self.paths.streams(&cur),
                self.paths.clips(&cur),
            ];
            list.extend(self.paths.chat_accounts().iter().map(|a| self.paths.chat(a, &cur)));
            backup::daily(&self.paths, &clock::day_key(today), &list)?;
        }
        Ok(())
    }

    /// Files went (retention, delete): everything read is read again on need.
    pub(crate) fn after_removal(&mut self) {
        self.cache.clear();
        self.totals = None;
        self.streams.clear();
        self.clips.clear();
        self.dirty.streams.clear();
        self.dirty.clips.clear();
        if let Some(ix) = self.index.take() {
            // Keep what only memory has; the rest is read again.
            let (meta, names, milestones) = (ix.meta, ix.names, ix.milestones);
            self.index();
            let ix = self.index.as_mut().expect("index");
            ix.meta = meta;
            ix.names = names;
            ix.milestones = milestones;
        }
    }

    pub(crate) fn compact_month(&mut self, month: &str) -> io::Result<()> {
        let day = self.day_label();
        let path = self.paths.watch(month);
        let pieces = files::read_watch(&self.paths, &path, &day, &mut self.health);
        if pieces.is_empty() {
            return Ok(());
        }
        let out = compact::compact(pieces, &self.index().names);
        files::write_watch(&path, month, &out, &self.health)?;
        self.cache.retain(|(m, _)| m != month);
        Ok(())
    }

    fn streams_month(&mut self, month: &str) -> &mut Streams {
        if !self.streams.contains_key(month) {
            let day = self.day_label();
            let s = files::read_json::<Streams>(&self.paths, &self.paths.streams(month), &day, &mut self.health);
            self.streams.insert(month.to_owned(), s);
        }
        self.streams.get_mut(month).expect("just set")
    }

    fn clips_month(&mut self, month: &str) -> &mut Clips {
        if !self.clips.contains_key(month) {
            let day = self.day_label();
            let c = files::read_json::<Clips>(&self.paths, &self.paths.clips(month), &day, &mut self.health);
            self.clips.insert(month.to_owned(), c);
        }
        self.clips.get_mut(month).expect("just set")
    }

    /// The record of a stream key, made in `home` when new.
    fn rec(&mut self, key: &str, home: &str) -> &mut StreamRec {
        let month = self.index().homes.entry(key.to_owned()).or_insert_with(|| home.to_owned()).clone();
        self.dirty.streams.insert(month.clone());
        self.streams_month(&month).streams.entry(key.to_owned()).or_default()
    }

    /// V115-ST10 A VOD id belongs to a stream from now on; a record the VOD had on its own
    /// moves into the stream's.
    fn link(&mut self, vod: &str, key: &str) {
        if self.index().links.contains_key(vod) {
            return;
        }
        let Some(home) = self.index().homes.get(key).cloned() else { return };
        self.index().links.insert(vod.to_owned(), key.to_owned());
        self.streams_month(&home).vods.insert(vod.to_owned(), key.to_owned());
        let own = keys::vod(vod);
        let moved = match self.index().homes.remove(&own) {
            Some(m) => {
                self.dirty.streams.insert(m.clone());
                self.streams_month(&m).streams.remove(&own)
            }
            None => None,
        };
        let rec = self.rec(key, &home);
        rec.vod = Some(vod.to_owned());
        if let Some(m) = moved {
            rec.absorb(m);
        }
    }

    /// The stream key a piece is filed under, with its record made or updated.
    fn file_stream(&mut self, r: &WatchReport, p: &Piece) -> String {
        let piece_month = clock::utc_month(p.s);
        match r.kind {
            WatchKind::Live => {
                let st = match keys::parse(&p.t) {
                    Some(Stream::Live { started, .. }) => started,
                    _ => 0,
                };
                // V115-ST10 No known start: the time counts for the channel, but no stream
                // record, so different broadcasts never merge into one with made-up parts.
                if st <= 0 {
                    return p.t.clone();
                }
                let home = clock::utc_month(st * 1000);
                let rec = self.rec(&p.t, &home);
                rec.c.clone_from(&p.c);
                rec.st = st;
                if let Some(t) = r.title.as_ref().filter(|t| !t.is_empty()) {
                    rec.ti = Some(t.clone());
                }
                if let Some(up) = r.uptime_s.filter(|u| u.is_finite() && *u > 0.0) {
                    rec.up = Some(rec.up.map_or(up, |x| x.max(up)));
                }
                if p.g.is_some() {
                    rec.g.clone_from(&p.g);
                }
                if let Some(v) = r.vod_id.as_deref().filter(|v| !v.is_empty()) {
                    self.link(v, &p.t);
                }
                p.t.clone()
            }
            WatchKind::Vod => {
                let id = match keys::parse(&p.t) {
                    Some(Stream::Vod(id)) => id.to_owned(),
                    _ => return p.t.clone(),
                };
                let info = r.vod.clone().unwrap_or_default();
                let published = keys::rfc3339_secs(&info.published_at);
                let mut key = self.index().links.get(&id).cloned();
                if key.is_none()
                    && let Some(at) = published
                {
                    let ix = self.index();
                    let found = keys::match_vod(
                        ix.homes.keys().filter_map(|k| match keys::parse(k) {
                            Some(Stream::Live { channel, started }) => Some((k.as_str(), channel, started)),
                            _ => None,
                        }),
                        &p.c,
                        &info.kind,
                        at,
                    );
                    if let Some(k) = found {
                        self.link(&id, &k);
                        key = Some(k);
                    }
                }
                let len = f64::from(info.length_s);
                match key {
                    Some(k) => {
                        let home = self.index().homes.get(&k).cloned().unwrap_or(piece_month);
                        let rec = self.rec(&k, &home);
                        if len > 0.0 {
                            rec.len = Some(rec.len.map_or(len, |x| x.max(len)));
                        }
                        k
                    }
                    None => {
                        let home = published.map_or(piece_month, |s| clock::utc_month(s * 1000));
                        let rec = self.rec(&p.t, &home);
                        rec.c.clone_from(&p.c);
                        rec.st = published.unwrap_or(p.s / 1000);
                        rec.vod = Some(id);
                        if !info.title.is_empty() {
                            rec.ti = Some(info.title);
                        }
                        if !info.kind.is_empty() {
                            rec.vk = Some(info.kind);
                        }
                        if len > 0.0 {
                            rec.len = Some(len);
                        }
                        if p.g.is_some() {
                            rec.g.clone_from(&p.g);
                        }
                        p.t.clone()
                    }
                }
            }
            WatchKind::Clip => p.t.clone(),
        }
    }

    fn remember(&mut self, key: &str, r: &WatchReport, at: i64) {
        let ix = self.index();
        let n = ix.names.channels.entry(key.to_owned()).or_default();
        if !r.channel.login.is_empty() {
            n.login = r.channel.login.to_ascii_lowercase();
        }
        if !r.channel.name.is_empty() {
            n.name.clone_from(&r.channel.name);
        }
        if let Some(a) = r.channel.avatar.as_ref().filter(|a| !a.is_empty()) {
            n.avatar = Some(a.clone());
        }
        n.seen = n.seen.max(at);
        self.dirty.names = true;
    }

    /// Adds what a fresh piece of watching saw to its stream's or clip's record.
    fn summarize(&mut self, r: &WatchReport, f: &Piece) {
        if f.k == WatchKind::Clip {
            let Some(clip) = &r.clip else { return };
            let month = clock::utc_month(f.s);
            self.dirty.clips.insert(month.clone());
            let rec = self.clips_month(&month).clips.entry(clip.slug.clone()).or_default();
            rec.c = r.channel.login.to_ascii_lowercase();
            rec.cn.clone_from(&r.channel.name);
            rec.ti.clone_from(&clip.title);
            rec.g.clone_from(&f.g);
            if clip.length_s.is_finite() && clip.length_s > 0.0 {
                rec.len = clip.length_s;
            }
            rec.secs += f.ms() as f64 / 1000.0;
            rec.last = rec.last.max(f.e);
            return;
        }
        if matches!(keys::parse(&f.t), Some(Stream::Live { started, .. }) if started <= 0) {
            return;
        }
        let home = self.index().homes.get(&f.t).cloned().unwrap_or_else(|| clock::utc_month(f.s));
        let rec = self.rec(&f.t, &home);
        rec.w += f.ms();
        if let Some((a, b)) = f.media() {
            let parts = if f.k == WatchKind::Live { &mut rec.pl } else { &mut rec.pv };
            range::insert(parts, a, b, PART_TOL);
            if rec.r.is_none_or(|x| f.e >= x.e) {
                rec.r = Some(Resume { e: f.e, at: b });
            }
        }
    }

    /// V115-ST2 Takes what the windows measured: drops what the rules say, takes out what
    /// another window already counted for the same stream, appends once per month file.
    pub fn watch(&mut self, reports: &[WatchReport], s: &StatsSettings) -> io::Result<Written> {
        let now = self.now();
        let accepted: Vec<(&WatchReport, Piece)> = reports.iter().filter_map(|r| rules::accept(r, s, now).map(|p| (r, p))).collect();
        if accepted.is_empty() {
            return Ok(Written::default());
        }
        self.index();
        self.housekeeping(s.keep)?;
        self.prime();
        let today = self.day_label();
        if self.index().meta.since.is_none() {
            self.index().meta.since = Some(today);
            self.dirty.meta = true;
        }
        // What is new, found on a copy of the dedup: nothing counts before it is on disk.
        let mut trial = self.dedup.clone();
        let mut todo: Vec<(&WatchReport, Vec<Piece>)> = Vec::with_capacity(accepted.len());
        let mut lines: BTreeMap<String, Vec<Piece>> = BTreeMap::new();
        for (r, mut p) in accepted {
            p.t = self.file_stream(r, &p);
            self.remember(&p.c, r, p.e);
            // V115-ST14 Measured before a delete, sent after: the deleted part stays gone.
            let names = &self.index.as_ref().expect("index").names;
            let fresh: Vec<Piece> = self.erased.trim(p, now, names).iter().flat_map(|q| trial.take(q)).collect();
            for f in &fresh {
                lines.entry(clock::utc_month(f.s)).or_default().push(f.clone());
            }
            todo.push((r, fresh));
        }
        // V115-ST2 Append first. Only what is on disk is counted: a failed append leaves the
        // dedup, totals and records as they were, so the page's retry counts once. A month in
        // a newer format is never written, so its pieces never count.
        let mut on_disk: BTreeSet<String> = BTreeSet::new();
        let mut failed = None;
        for (month, pieces) in &lines {
            let path = self.paths.watch(month);
            if self.health.frozen.contains(&path) {
                continue;
            }
            if let Err(e) = files::append_watch(&path, month, pieces, &self.health) {
                failed.get_or_insert(e);
                continue;
            }
            on_disk.insert(month.clone());
            if let Some((_, cached)) = self.cache.iter_mut().find(|(m, _)| m == month) {
                cached.extend(pieces.iter().cloned());
            }
        }
        for (r, fresh) in todo {
            let mut counted = false;
            for piece in fresh.iter().filter(|f| on_disk.contains(&clock::utc_month(f.s))) {
                // The same pieces again on the real dedup: they were fresh against it.
                for f in self.dedup.take(piece) {
                    counted = true;
                    let overall = self.dedup.overall(f.s, f.e);
                    let off = &*self.off;
                    let names = &self.index.as_ref().expect("index").names;
                    // Totals by the id once known, as a rebuild resolves them (clips' `@login`).
                    let resolved = Piece { c: names.resolve(&f.c).to_owned(), ..f.clone() };
                    let t = self.totals.as_mut().expect("totals");
                    t.add_piece(&resolved);
                    for (s, e) in overall {
                        t.add_overall(s, e, off);
                    }
                    self.summarize(r, &f);
                }
            }
            if let Some(clip) = r.clip.as_ref().filter(|c| c.play && counted) {
                let month = clock::utc_month(r.start_ms);
                self.dirty.clips.insert(month.clone());
                self.clips_month(&month).clips.entry(clip.slug.clone()).or_default().plays += 1;
            }
        }
        if let Some(e) = failed {
            return Err(e);
        }
        Ok(Written { changed: true, reached: self.crossed() })
    }

    /// V115-ST20 The login and display name of a channel chatted in, as the room knows them
    /// now (latest wins; the id keeps its data). A channel never watched gets its name here.
    /// V115-ST27 With its picture when the app has one at hand (latest wins).
    pub fn chat_channel(&mut self, channel: &str, login: &str, name: &str, avatar: Option<&str>) {
        let names = &mut self.index().names;
        let mut changed = names.learn(channel, login, name);
        changed |= avatar.is_some_and(|a| names.learn_avatar(channel, a));
        if changed {
            self.dirty.names = true;
        }
    }

    /// V115-ST11 One message the app sent and Twitch confirmed: counted for the account and
    /// channel on today's local date, with its emotes. Never the text. V115-ST25 also under
    /// the local hour of the send (the offset in force now, so DST and +05:30 are right).
    pub fn chat_sent(&mut self, account: &str, channel: &str, emotes: &[SentEmote]) -> Written {
        if account.is_empty() || channel.is_empty() {
            return Written::default();
        }
        self.index();
        self.prime();
        let (today, hour) = clock::local_day_hour(self.now(), &*self.off);
        let day = clock::day_key(today);
        if self.index().meta.since.is_none() {
            self.index().meta.since = Some(day.clone());
            self.dirty.meta = true;
        }
        let month = self.chat.entry((account.to_owned(), clock::month_of(today))).or_default();
        let d = month.days.entry(day).or_default();
        *d.ch.entry(channel.to_owned()).or_default() += 1;
        *d.hr.entry(channel.to_owned()).or_default().entry(hour).or_default() += 1;
        for e in emotes {
            let key = format!("{}:{}", e.provider, e.id);
            *d.em.entry(key.clone()).or_default() += 1;
            if e.provider != "twitch" {
                month.an.insert(key.clone(), e.animated);
            }
            month.names.insert(key, e.name.clone());
        }
        let t = self.totals.as_mut().expect("totals").chat.entry(account.to_owned()).or_default();
        t.all += 1;
        *t.channels.entry(channel.to_owned()).or_default() += 1;
        Written { changed: true, reached: self.crossed() }
    }

    /// V115-ST10 VODs seen in a list or opened: archive VODs whose start matches a recorded
    /// stream of that channel are linked to it. Local only. True when anything changed.
    pub fn learn_vods(&mut self, channel: &str, vods: &[VodFact]) -> bool {
        if vods.is_empty() {
            return false;
        }
        let mut changed = false;
        for v in vods.iter().filter(|v| v.kind == "archive" && !v.id.is_empty()) {
            if let Some(k) = self.index().links.get(&v.id).cloned() {
                changed |= self.set_len(&k, v.length_s);
                continue;
            }
            let ix = self.index();
            let found = keys::match_vod(
                ix.homes.keys().filter_map(|k| match keys::parse(k) {
                    Some(Stream::Live { channel, started }) => Some((k.as_str(), channel, started)),
                    _ => None,
                }),
                channel,
                &v.kind,
                v.published_secs,
            );
            if let Some(k) = found {
                self.link(&v.id, &k);
                self.set_len(&k, v.length_s);
                changed = true;
            }
        }
        changed
    }

    fn set_len(&mut self, key: &str, len: f64) -> bool {
        let Some(home) = self.index().homes.get(key).cloned() else { return false };
        if !(len.is_finite() && len > 0.0) {
            return false;
        }
        let rec = self.rec(key, &home);
        if rec.len.is_some_and(|l| l >= len) {
            return false;
        }
        rec.len = Some(len);
        true
    }

    fn write_chat(&mut self) -> io::Result<()> {
        let day = self.day_label();
        for ((account, month), add) in std::mem::take(&mut self.chat) {
            let path = self.paths.chat(&account, &month);
            let mut file = files::read_json::<ChatMonth>(&self.paths, &path, &day, &mut self.health);
            file.add(&add);
            files::write_json(&path, &file, &self.health)?;
        }
        Ok(())
    }

    /// Writes every side file and chat count that changed.
    pub fn flush(&mut self) -> io::Result<()> {
        self.write_chat()?;
        let Some(ix) = self.index.as_ref() else { return Ok(()) };
        let d = std::mem::take(&mut self.dirty);
        if d.meta {
            files::write_json(&self.paths.file(files::META), &ix.meta, &self.health)?;
        }
        if d.names {
            files::write_json(&self.paths.file(files::NAMES), &ix.names, &self.health)?;
        }
        if d.milestones {
            files::write_json(&self.paths.file(files::MILESTONES), &ix.milestones, &self.health)?;
        }
        for m in &d.streams {
            if let Some(s) = self.streams.get(m) {
                files::write_json(&self.paths.streams(m), s, &self.health)?;
            }
        }
        for m in &d.clips {
            if let Some(c) = self.clips.get(m) {
                files::write_json(&self.paths.clips(m), c, &self.health)?;
            }
        }
        // Only the current month stays in memory for the next writes.
        let cur = clock::utc_month(self.now());
        self.streams.retain(|m, _| *m == cur);
        self.clips.retain(|m, _| *m == cur);
        Ok(())
    }

    /// V115-ST13 Status line: first day, folder size, whether anything is kept.
    pub fn status(&mut self, on: bool) -> WatchStatus {
        let has_data = self.paths.root.is_dir()
            && (!self.paths.watch_months().is_empty() || !self.paths.chat_accounts().is_empty() || self.pending());
        let since = if has_data { self.index().meta.since.clone() } else { None };
        WatchStatus { on, since, bytes: files::size(&self.paths.root), has_data, unreadable: self.health.unreadable }
    }
}

#[cfg(test)]
mod tests;
