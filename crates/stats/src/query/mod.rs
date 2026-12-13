//! V115-ST6..ST12 Queries. They read month files (through a small cache), cut pieces to the
//! range's local days and add them up: per channel and category as the union of their
//! pieces, overall as the union of everything (two streams at once count once).

mod channel;
mod chat;
mod overview;
mod streams;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use time::{Date, Duration};

use crate::clock::{self, Offset};
use crate::model::{WatchCategoryRow, WatchChannelRow, WatchMilestones, WatchRange};
use crate::piece::Piece;
use crate::range;
use crate::side::Names;
use crate::store::Store;
use crate::milestones;

/// Local days, both included; `None` is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub from: Option<Date>,
    pub to: Option<Date>,
}

pub(crate) fn secs(ms: i64) -> u64 {
    u64::try_from((ms + 500) / 1000).unwrap_or(0)
}

pub(crate) fn days_back(d: Date, n: i64) -> Date {
    d.checked_sub(Duration::days(n)).unwrap_or(d)
}

#[derive(Default)]
pub(crate) struct ChannelAgg {
    pub ms: i64,
    pub days: BTreeMap<Date, i64>,
    pub last: i64,
}

#[derive(Default)]
pub(crate) struct CategoryAgg {
    pub ms: i64,
    pub channels: BTreeSet<String>,
    pub last: i64,
}

/// Everything a page adds up from a set of pieces.
pub(crate) struct Agg {
    pub overall: i64,
    /// Monday 00:00 first.
    pub heat: [i64; 168],
    pub days: BTreeMap<Date, i64>,
    pub channels: HashMap<String, ChannelAgg>,
    pub categories: HashMap<Option<String>, CategoryAgg>,
}

pub(crate) fn aggregate(pieces: &[Piece], off: &Offset) -> Agg {
    let mut a = Agg { overall: 0, heat: [0; 168], days: BTreeMap::new(), channels: HashMap::new(), categories: HashMap::new() };
    for (s, e) in range::union(pieces.iter().map(|p| (p.s, p.e)).collect(), 0) {
        clock::slices(s, e, off, |x| {
            a.overall += x.ms;
            a.heat[usize::from(x.weekday) * 24 + usize::from(x.hour)] += x.ms;
            *a.days.entry(x.day).or_default() += x.ms;
        });
    }
    let mut by_channel: HashMap<&str, Vec<(i64, i64)>> = HashMap::new();
    let mut by_category: HashMap<Option<&str>, Vec<(i64, i64)>> = HashMap::new();
    for p in pieces {
        by_channel.entry(&p.c).or_default().push((p.s, p.e));
        by_category.entry(p.g.as_deref()).or_default().push((p.s, p.e));
        let g = a.categories.entry(p.g.clone()).or_default();
        g.channels.insert(p.c.clone());
        g.last = g.last.max(p.e);
    }
    for (c, v) in by_channel {
        let ch = a.channels.entry(c.to_owned()).or_default();
        for (s, e) in range::union(v, 0) {
            ch.last = ch.last.max(e);
            clock::slices(s, e, off, |x| {
                ch.ms += x.ms;
                *ch.days.entry(x.day).or_default() += x.ms;
            });
        }
    }
    for (g, v) in by_category {
        let cat = a.categories.entry(g.map(str::to_owned)).or_default();
        cat.ms += range::length(&range::union(v, 0));
    }
    a
}

pub(crate) fn heat(h: &[i64; 168]) -> Vec<u64> {
    h.iter().map(|ms| secs(*ms)).collect()
}

pub(crate) fn channel_row(key: &str, a: &ChannelAgg, names: &Names) -> WatchChannelRow {
    let mut row = channel_ref(key, names);
    row.secs = secs(a.ms);
    row.days = u32::try_from(a.days.values().filter(|ms| **ms > 0).count()).unwrap_or(u32::MAX);
    row.last_ms = a.last;
    row
}

/// Name, login and picture of a channel key, no numbers.
pub(crate) fn channel_ref(key: &str, names: &Names) -> WatchChannelRow {
    WatchChannelRow {
        key: key.to_owned(),
        // V115-ST20 Empty when unknown: the page looks the name up, never shows the id.
        login: names.known_login(key),
        name: names.known_name(key),
        avatar: names.channels.get(key).and_then(|n| n.avatar.clone()),
        ..WatchChannelRow::default()
    }
}

pub(crate) fn category_row(name: &Option<String>, a: &CategoryAgg) -> WatchCategoryRow {
    WatchCategoryRow {
        name: name.clone(),
        secs: secs(a.ms),
        channels: u32::try_from(a.channels.len()).unwrap_or(u32::MAX),
        last_ms: a.last,
    }
}

/// Most first, then by name.
pub(crate) fn sorted_channels(a: &Agg, names: &Names) -> Vec<WatchChannelRow> {
    let mut rows: Vec<WatchChannelRow> = a.channels.iter().filter(|(_, c)| c.ms > 0).map(|(k, c)| channel_row(k, c, names)).collect();
    rows.sort_by(|x, y| y.secs.cmp(&x.secs).then_with(|| x.name.to_lowercase().cmp(&y.name.to_lowercase())));
    rows
}

pub(crate) fn sorted_categories(a: &Agg) -> Vec<WatchCategoryRow> {
    let mut rows: Vec<WatchCategoryRow> = a.categories.iter().filter(|(_, c)| c.ms > 0).map(|(g, c)| category_row(g, c)).collect();
    rows.sort_by(|x, y| y.secs.cmp(&x.secs).then_with(|| x.name.cmp(&y.name)));
    rows
}

impl Store {
    /// The local days a range covers.
    pub fn span(&self, r: &WatchRange) -> Span {
        let today = self.today();
        let from = match r {
            WatchRange::Today => Some(today),
            WatchRange::Days7 => Some(days_back(today, 6)),
            WatchRange::Days30 => Some(days_back(today, 29)),
            WatchRange::Year => today.replace_day(1).ok().and_then(|d| d.replace_month(time::Month::January).ok()),
            WatchRange::All => None,
            WatchRange::Days { from, .. } => clock::parse_day(from),
        };
        let to = match r {
            WatchRange::Days { to, .. } => clock::parse_day(to),
            WatchRange::All => None,
            _ => Some(today),
        };
        Span { from, to }
    }

    /// UTC ms bounds of a span.
    pub(crate) fn bounds(&self, span: &Span) -> (i64, i64) {
        let from = span.from.map_or(i64::MIN, |d| clock::day_start(d, &*self.off));
        let to = span.to.and_then(Date::next_day).map_or(i64::MAX, |d| clock::day_start(d, &*self.off));
        (from, to)
    }

    /// Every piece in a span, resolved and cut to it.
    pub(crate) fn pieces_in(&mut self, span: &Span) -> Vec<Piece> {
        let (from, to) = self.bounds(span);
        let months = self.paths.watch_months();
        // A piece is filed under the UTC month of its start; a day before covers the offset.
        let lo = (from != i64::MIN).then(|| clock::utc_month(from - clock::DAY_MS));
        let hi = (to != i64::MAX).then(|| clock::utc_month(to));
        let mut out = Vec::new();
        for m in months {
            if lo.as_ref().is_some_and(|lo| m < *lo) || hi.as_ref().is_some_and(|hi| m > *hi) {
                continue;
            }
            for p in self.month_pieces(&m) {
                let (s, e) = (p.s.max(from), p.e.min(to));
                if e > s {
                    out.push(if (s, e) == (p.s, p.e) { p } else { p.cut(s, e) });
                }
            }
        }
        self.resolve_all(&mut out);
        out
    }

    pub(crate) fn names(&mut self) -> &Names {
        &self.index().names
    }

    /// V115-ST12 Reached, newest first; the 5 nearest next.
    pub fn milestones(&mut self) -> WatchMilestones {
        let today = self.today();
        self.totals();
        self.index();
        let ix = self.index.as_ref().expect("index");
        let t = self.totals.as_ref().expect("totals");
        let since = ix.meta.since.as_deref().and_then(clock::parse_day);
        let mut reached: Vec<_> = ix
            .milestones
            .reached
            .iter()
            .filter_map(|(id, at)| milestones::describe(id, *at, &ix.names, since, t, &*self.off))
            .collect();
        reached.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then_with(|| a.id.cmp(&b.id)));
        let next = milestones::next(t, &ix.milestones.reached, today, &ix.names);
        WatchMilestones { reached, next }
    }
}

#[cfg(test)]
mod tests;
