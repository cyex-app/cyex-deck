//! V115-ST14 Delete: everything, from a time on, or one channel. Pieces across the edge are
//! cut; streams and clips with nothing left go; chat days and milestones in it go. Any
//! delete empties the backups, so a copy can't bring the data back.

use std::collections::HashMap;
use std::io;

use super::files;
use super::{Store, backup};
use crate::clock;
use crate::keys::{self, Stream};
use crate::milestones;
use crate::model::{WatchDelete, WatchKind};
use crate::piece::Piece;
use crate::range;
use crate::side::{ChatMonth, Clips, Names, PART_TOL, Resume, StreamRec, Streams};

/// How long a delete's mark stays: windows hold up to a minute of pieces plus the open one
/// (a minute), and a failed send is tried again within seconds.
const ERASED_KEEP_MS: i64 = 10 * 60_000;
/// Marks kept at most; the oldest goes first.
const ERASED_MAX: usize = 16;

/// What one delete took from pieces measured before it: `[from, at)`, of every channel or of
/// one (its key and `@login` alias).
#[derive(Clone, Debug)]
struct Mark {
    at: i64,
    from: i64,
    channel: Option<(String, String)>,
}

/// V115-ST14 Deletes the pieces still on their way can't undo: windows send what they measured
/// before the delete afterwards, and those parts are cut off here. In memory, a few minutes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Erased {
    marks: Vec<Mark>,
}

impl Erased {
    fn add(&mut self, mark: Mark) {
        self.prune(mark.at);
        if self.marks.len() >= ERASED_MAX {
            self.marks.remove(0);
        }
        self.marks.push(mark);
    }

    fn prune(&mut self, now: i64) {
        self.marks.retain(|m| now - m.at < ERASED_KEEP_MS);
    }

    /// What of `p` no delete took.
    pub(crate) fn trim(&mut self, p: Piece, now: i64, names: &Names) -> Vec<Piece> {
        self.prune(now);
        let mut out = vec![p];
        for m in &self.marks {
            let hit = |c: &str| m.channel.as_ref().is_none_or(|(key, alias)| c == key || c == alias || names.resolve(c) == key);
            out = out
                .into_iter()
                .flat_map(|p| {
                    if !hit(&p.c) || p.e <= m.from || p.s >= m.at {
                        return vec![p];
                    }
                    range::subtract(p.s, p.e, &[(m.from, m.at)]).into_iter().map(|(s, e)| p.cut(s, e)).collect()
                })
                .collect();
        }
        out
    }
}

impl Store {
    pub fn delete(&mut self, scope: &WatchDelete) -> io::Result<()> {
        self.flush()?;
        let at = self.now();
        match scope {
            WatchDelete::All => {
                match std::fs::remove_dir_all(&self.paths.root) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
                let off = std::mem::replace(&mut self.off, Box::new(|_| 0));
                let now = std::mem::replace(&mut self.now, Box::new(|| 0));
                let mut erased = std::mem::take(&mut self.erased);
                erased.add(Mark { at, from: i64::MIN, channel: None });
                *self = Store::new(self.paths.root.clone(), off, now);
                self.erased = erased;
                return Ok(());
            }
            WatchDelete::Since { ms } => {
                self.delete_since(*ms)?;
                self.erased.add(Mark { at, from: *ms, channel: None });
            }
            WatchDelete::Channel { key } => {
                let names = &self.index().names;
                let id = names.resolve(key).to_owned();
                let alias = keys::channel_key(None, &names.login(&id));
                self.delete_channel(key)?;
                self.erased.add(Mark { at, from: i64::MIN, channel: Some((id, alias)) });
            }
        }
        backup::empty(&self.paths)?;
        self.after_removal();
        self.dedup.clear();
        // Re-reached ones are marked again without a card.
        self.primed = false;
        Ok(())
    }

    /// Rewrites every month through `f` (pieces as stored).
    fn rewrite_watch(&mut self, mut f: impl FnMut(Vec<Piece>) -> Vec<Piece>) -> io::Result<()> {
        let day = clock::day_key(self.today());
        let p = self.paths.clone();
        for m in p.watch_months() {
            let path = p.watch(&m);
            let before = files::read_watch(&p, &path, &day, &mut self.health);
            let n = before.len();
            let after = f(before.clone());
            if after.len() != n || after != before {
                files::write_watch(&path, &m, &after, &self.health)?;
            }
        }
        self.cache.clear();
        Ok(())
    }

    fn delete_since(&mut self, ms: i64) -> io::Result<()> {
        self.rewrite_watch(|v| {
            v.into_iter().filter(|p| p.s < ms).map(|p| if p.e > ms { p.cut(p.s, ms) } else { p }).collect()
        })?;
        let first_day = clock::day_key(clock::local_day(ms, &*self.off));
        self.rewrite_chat(|_, month| {
            month.days.retain(|d, _| *d < first_day);
        })?;
        self.rebuild_records(|_, _| true)?;
        self.index().milestones.reached.retain(|_, at| *at < ms);
        self.write_index()
    }

    fn delete_channel(&mut self, key: &str) -> io::Result<()> {
        let names = self.index().names.clone();
        let key = names.resolve(key).to_owned();
        let login = names.login(&key);
        let alias = keys::channel_key(None, &login);
        let gone = |c: &str| c == key || c == alias || names.resolve(c) == key;
        self.rewrite_watch(|v| v.into_iter().filter(|p| !gone(&p.c)).collect())?;
        self.rewrite_chat(|_, month| {
            for d in month.days.values_mut() {
                d.ch.retain(|c, _| !gone(c));
                d.hr.retain(|c, _| !gone(c));
            }
            month.days.retain(|_, d| !d.ch.is_empty() || !d.em.is_empty());
        })?;
        self.rebuild_records(|_, rec| !gone(&rec.c))?;
        let day = clock::day_key(self.today());
        let p = self.paths.clone();
        for m in p.clips_months() {
            let path = p.clips(&m);
            let mut c = files::read_json::<Clips>(&p, &path, &day, &mut self.health);
            let n = c.clips.len();
            c.clips.retain(|_, r| !r.c.eq_ignore_ascii_case(&login));
            if c.clips.len() != n {
                write_or_remove(&path, &c, c.clips.is_empty(), &self.health)?;
            }
        }
        let ix = self.index();
        ix.milestones.reached.retain(|id, _| milestones::channel_of(id).is_none_or(|c| !gone(c)));
        ix.names.channels.retain(|k, _| !gone(k));
        self.write_index()
    }

    fn write_index(&mut self) -> io::Result<()> {
        let ix = self.index();
        let (names, ms) = (ix.names.clone(), ix.milestones.clone());
        files::write_json(&self.paths.file(files::NAMES), &names, &self.health)?;
        files::write_json(&self.paths.file(files::MILESTONES), &ms, &self.health)
    }

    fn rewrite_chat(&mut self, mut f: impl FnMut(&str, &mut ChatMonth)) -> io::Result<()> {
        let day = clock::day_key(self.today());
        let p = self.paths.clone();
        for a in p.chat_accounts() {
            for m in p.chat_months(&a) {
                let path = p.chat(&a, &m);
                let mut month = files::read_json::<ChatMonth>(&p, &path, &day, &mut self.health);
                let before = month.clone();
                f(&a, &mut month);
                if month != before {
                    write_or_remove(&path, &month, month.is_empty(), &self.health)?;
                }
            }
        }
        Ok(())
    }

    /// Streams and clips recounted from the pieces left; those with nothing left go.
    fn rebuild_records(&mut self, keep: impl Fn(&str, &StreamRec) -> bool) -> io::Result<()> {
        let day = clock::day_key(self.today());
        let p = self.paths.clone();
        let mut by_stream: HashMap<String, Vec<Piece>> = HashMap::new();
        let mut clips: HashMap<(String, String), (f64, i64)> = HashMap::new();
        for m in p.watch_months() {
            let mut pieces = files::read_watch(&p, &p.watch(&m), &day, &mut self.health);
            self.resolve_all(&mut pieces);
            for piece in pieces {
                if let Some(Stream::Clip(slug)) = keys::parse(&piece.t) {
                    let c = clips.entry((clock::utc_month(piece.s), slug.to_owned())).or_default();
                    c.0 += piece.ms() as f64 / 1000.0;
                    c.1 = c.1.max(piece.e);
                } else {
                    by_stream.entry(piece.t.clone()).or_default().push(piece);
                }
            }
        }
        for m in p.streams_months() {
            let path = p.streams(&m);
            let mut s = files::read_json::<Streams>(&p, &path, &day, &mut self.health);
            let before = s.clone();
            s.streams.retain(|k, rec| {
                if !keep(k, rec) {
                    return false;
                }
                recount(rec, by_stream.get(k).map_or(&[], Vec::as_slice));
                rec.w > 0
            });
            let streams = &s.streams;
            s.vods.retain(|_, k| streams.contains_key(k));
            if s != before {
                write_or_remove(&path, &s, s.streams.is_empty(), &self.health)?;
            }
        }
        for m in p.clips_months() {
            let path = p.clips(&m);
            let mut c = files::read_json::<Clips>(&p, &path, &day, &mut self.health);
            let before = c.clone();
            c.clips.retain(|slug, rec| match clips.get(&(m.clone(), slug.clone())) {
                Some((secs, last)) => {
                    rec.secs = *secs;
                    rec.last = *last;
                    true
                }
                None => false,
            });
            if c != before {
                write_or_remove(&path, &c, c.clips.is_empty(), &self.health)?;
            }
        }
        Ok(())
    }
}

/// A stream record's numbers again from its pieces.
fn recount(rec: &mut StreamRec, pieces: &[Piece]) {
    rec.w = pieces.iter().map(Piece::ms).sum();
    rec.pl.clear();
    rec.pv.clear();
    rec.r = None;
    for p in pieces {
        if let Some((a, b)) = p.media() {
            let parts = if p.k == WatchKind::Live { &mut rec.pl } else { &mut rec.pv };
            range::insert(parts, a, b, PART_TOL);
            if rec.r.is_none_or(|r| p.e >= r.e) {
                rec.r = Some(Resume { e: p.e, at: b });
            }
        }
    }
}

fn write_or_remove<T: serde::Serialize>(path: &std::path::Path, v: &T, empty: bool, health: &files::Health) -> io::Result<()> {
    if empty { files::remove_file(path) } else { files::write_json(path, v, health) }
}
