//! V115-ST10 Streams with their watched parts and resume point; clips.

use std::collections::HashMap;

use super::{channel_ref, secs};
use crate::keys::{self, Stream};
use crate::model::{WatchClipRow, WatchKind, WatchPart, WatchRange, WatchResume, WatchStreamList, WatchStreamRow, WatchStreamSort};
use crate::side::{ClipRec, Clips, Names, StreamRec, Streams};
use crate::store::Store;
use crate::store::files;

/// The resume point is "the end" within this of the known length.
pub const END_S: f64 = 30.0;
const MAX_LIMIT: u32 = 200;

pub(crate) fn stream_row(key: &str, rec: &StreamRec, names: &Names) -> WatchStreamRow {
    let c = names.resolve(&rec.c).to_owned();
    let furthest = rec.pl.iter().chain(&rec.pv).map(|p| p.1).fold(0.0_f64, f64::max);
    let known = rec.up.unwrap_or(0.0).max(rec.len.unwrap_or(0.0));
    let mut parts: Vec<WatchPart> = rec
        .pl
        .iter()
        .map(|(a, b)| WatchPart { from_s: *a, to_s: *b, kind: WatchKind::Live })
        .chain(rec.pv.iter().map(|(a, b)| WatchPart { from_s: *a, to_s: *b, kind: WatchKind::Vod }))
        .collect();
    parts.sort_by(|x, y| x.from_s.partial_cmp(&y.from_s).unwrap_or(std::cmp::Ordering::Equal));
    let resume = rec.r.map(|r| WatchResume {
        vod_id: rec.vod.clone(),
        at_s: r.at,
        at_end: known > 0.0 && r.at >= known - END_S,
    });
    WatchStreamRow {
        key: key.to_owned(),
        channel: channel_ref(&c, names),
        started_ms: rec.st * 1000,
        title: rec.ti.clone(),
        category: rec.g.clone(),
        secs: secs(rec.w),
        length_s: known.max(furthest),
        parts,
        resume,
    }
}

impl Store {
    /// Every stream record, side files written first.
    pub(crate) fn all_streams(&mut self) -> Vec<(String, StreamRec)> {
        let _ = self.flush();
        let day = crate::clock::day_key(self.today());
        let p = self.paths.clone();
        let mut out = Vec::new();
        for m in p.streams_months() {
            let s = files::read_json::<Streams>(&p, &p.streams(&m), &day, &mut self.health);
            out.extend(s.streams);
        }
        out
    }

    /// `channel`: an id or `@login`; `None` = all.
    pub fn streams(&mut self, channel: Option<&str>, sort: WatchStreamSort, offset: u32, limit: u32) -> WatchStreamList {
        let all = self.all_streams();
        let names = &self.index().names;
        let want = channel.map(|c| names.resolve(c).to_owned());
        let mut rows: Vec<WatchStreamRow> = all
            .iter()
            .filter(|(k, _)| matches!(keys::parse(k), Some(Stream::Live { .. } | Stream::Vod(_))))
            .filter(|(_, r)| r.w > 0)
            .filter(|(_, r)| want.as_deref().is_none_or(|w| names.resolve(&r.c) == w))
            .map(|(k, r)| stream_row(k, r, names))
            .collect();
        match sort {
            WatchStreamSort::Newest => rows.sort_by(|a, b| b.started_ms.cmp(&a.started_ms).then_with(|| a.key.cmp(&b.key))),
            WatchStreamSort::MostWatched => rows.sort_by(|a, b| b.secs.cmp(&a.secs).then_with(|| b.started_ms.cmp(&a.started_ms))),
        }
        let total = u32::try_from(rows.len()).unwrap_or(u32::MAX);
        let rows = rows.into_iter().skip(offset as usize).take(limit.min(MAX_LIMIT) as usize).collect();
        WatchStreamList { rows, total }
    }

    /// Clips watched in a range, last watched first.
    pub fn clips(&mut self, r: &WatchRange) -> Vec<WatchClipRow> {
        let span = self.span(r);
        let pieces = self.pieces_in(&span);
        let mut seen: HashMap<String, (i64, i64)> = HashMap::new();
        for p in pieces.iter().filter(|p| p.k == WatchKind::Clip) {
            if let Some(Stream::Clip(slug)) = keys::parse(&p.t) {
                let e = seen.entry(slug.to_owned()).or_default();
                e.0 += p.ms();
                e.1 = e.1.max(p.e);
            }
        }
        if seen.is_empty() {
            return Vec::new();
        }
        let _ = self.flush();
        let day = crate::clock::day_key(self.today());
        let p = self.paths.clone();
        let mut recs: HashMap<String, (ClipRec, u32)> = HashMap::new();
        for m in p.clips_months() {
            let c = files::read_json::<Clips>(&p, &p.clips(&m), &day, &mut self.health);
            for (slug, rec) in c.clips.into_iter().filter(|(s, _)| seen.contains_key(s)) {
                let plays = rec.plays;
                match recs.get_mut(&slug) {
                    Some((old, n)) => {
                        *n += plays;
                        if rec.last >= old.last {
                            *old = rec;
                        }
                    }
                    None => {
                        recs.insert(slug, (rec, plays));
                    }
                }
            }
        }
        let names = &self.index().names;
        let mut rows: Vec<WatchClipRow> = seen
            .into_iter()
            .map(|(slug, (ms, last))| {
                let (rec, plays) = recs.remove(&slug).unwrap_or_default();
                let name = if rec.cn.is_empty() { names.id_of_login(&rec.c).map_or(rec.c.clone(), |id| names.name(id)) } else { rec.cn };
                WatchClipRow {
                    slug,
                    title: rec.ti,
                    channel_login: rec.c,
                    channel_name: name,
                    category: rec.g,
                    length_s: rec.len,
                    plays,
                    secs: secs(ms),
                    last_ms: last,
                }
            })
            .collect();
        rows.sort_by(|a, b| b.last_ms.cmp(&a.last_ms).then_with(|| a.slug.cmp(&b.slug)));
        rows
    }
}
