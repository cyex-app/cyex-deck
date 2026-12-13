//! V115-ST6 Overview, V115-ST7 History and a day.

use std::collections::HashMap;

use time::Date;

use super::{Agg, Span, aggregate, days_back, heat, secs, sorted_categories, sorted_channels};
use crate::clock;
use crate::model::{WatchChip, WatchDay, WatchDayRow, WatchGroup, WatchOverview, WatchPiece, WatchRange, WatchTotals};
use crate::range;
use crate::side::{ChatMonth, Names};
use crate::store::Store;
use crate::store::files;

const TOP: usize = 10;
const CHIPS: usize = 4;
const RECENT_DAYS: i64 = 7;

/// Channel and category.
type Group<'a> = (&'a str, Option<&'a str>);

/// One day's row: total and its top channels.
fn day_row(day: Date, ms: i64, a: &Agg, names: &Names) -> WatchDayRow {
    let mut chips: Vec<(&String, i64)> =
        a.channels.iter().filter_map(|(k, c)| c.days.get(&day).filter(|ms| **ms > 0).map(|ms| (k, *ms))).collect();
    chips.sort_by(|x, y| y.1.cmp(&x.1).then_with(|| x.0.cmp(y.0)));
    let more = u32::try_from(chips.len().saturating_sub(CHIPS)).unwrap_or(0);
    let channels = chips
        .into_iter()
        .take(CHIPS)
        .map(|(k, ms)| WatchChip {
            key: k.clone(),
            login: names.known_login(k),
            name: names.known_name(k),
            avatar: names.channels.get(k).and_then(|n| n.avatar.clone()),
            secs: secs(ms),
        })
        .collect();
    WatchDayRow { day: clock::day_key(day), secs: secs(ms), channels, more }
}

/// Newest first, days with watching only.
fn day_rows(a: &Agg, names: &Names) -> Vec<WatchDayRow> {
    a.days.iter().rev().filter(|(_, ms)| **ms > 0).map(|(d, ms)| day_row(*d, *ms, a, names)).collect()
}

impl Store {
    pub fn overview(&mut self, r: &WatchRange) -> WatchOverview {
        let today = self.today();
        let t = self.totals();
        let year = today.replace_day(1).ok().and_then(|d| d.replace_month(time::Month::January).ok()).unwrap_or(today);
        let totals = WatchTotals {
            today: secs(t.between(today, today)),
            days7: secs(t.between(days_back(today, 6), today)),
            days30: secs(t.between(days_back(today, 29), today)),
            year: secs(t.between(year, today)),
            all: secs(t.all_ms),
        };
        let span = self.span(r);
        let pieces = self.pieces_in(&span);
        let a = aggregate(&pieces, &*self.off);
        let recent_span = Span { from: Some(days_back(today, RECENT_DAYS - 1)), to: Some(today) };
        let recent = if span == recent_span { None } else { Some(aggregate(&self.pieces_in(&recent_span), &*self.off)) };
        let names = self.names();
        let mut channels = sorted_channels(&a, names);
        channels.truncate(TOP);
        let mut categories = sorted_categories(&a);
        categories.truncate(TOP);
        let days = day_rows(recent.as_ref().unwrap_or(&a), names);
        WatchOverview { totals, range_secs: secs(a.overall), heat: heat(&a.heat), channels, categories, days }
    }

    /// The days of a local month (`yyyy-mm`), newest first.
    pub fn history(&mut self, month: &str) -> Vec<WatchDayRow> {
        let Some(first) = clock::parse_month(month) else { return Vec::new() };
        let last = clock::next_month(first).previous_day().unwrap_or(first);
        let pieces = self.pieces_in(&Span { from: Some(first), to: Some(last) });
        let a = aggregate(&pieces, &*self.off);
        day_rows(&a, self.names())
    }

    /// One local day (`yyyy-mm-dd`): its pieces, merged groups and messages.
    pub fn day(&mut self, day: &str) -> Option<WatchDay> {
        let d = clock::parse_day(day)?;
        let mut pieces = self.pieces_in(&Span { from: Some(d), to: Some(d) });
        pieces.sort_by_key(|p| p.s);
        let a = aggregate(&pieces, &*self.off);
        let messages = self.messages_on(d);
        if a.overall == 0 && messages == 0 {
            return None;
        }
        let mut grouped: HashMap<Group<'_>, Vec<(i64, i64)>> = HashMap::new();
        for p in &pieces {
            grouped.entry((&p.c, p.g.as_deref())).or_default().push((p.s, p.e));
        }
        let names = &self.index.as_ref().expect("index").names;
        let mut groups: Vec<WatchGroup> = grouped
            .into_iter()
            .map(|((c, g), v)| WatchGroup {
                channel: c.to_owned(),
                login: names.known_login(c),
                name: names.known_name(c),
                avatar: names.channels.get(c).and_then(|n| n.avatar.clone()),
                category: g.map(str::to_owned),
                secs: secs(range::length(&range::union(v, 0))),
            })
            .collect();
        groups.sort_by(|x, y| y.secs.cmp(&x.secs).then_with(|| x.name.cmp(&y.name)));
        let list = pieces
            .iter()
            .map(|p| WatchPiece {
                start_ms: p.s,
                end_ms: p.e,
                kind: p.k,
                channel: p.c.clone(),
                login: names.known_login(&p.c),
                name: names.known_name(&p.c),
                category: p.g.clone(),
            })
            .collect();
        Some(WatchDay { day: clock::day_key(d), secs: secs(a.overall), pieces: list, groups, messages })
    }

    /// Messages sent on a local day, every account.
    fn messages_on(&mut self, d: Date) -> u32 {
        let _ = self.flush();
        let (key, month) = (clock::day_key(d), clock::month_of(d));
        let today = clock::day_key(self.today());
        let p = self.paths.clone();
        p.chat_accounts()
            .iter()
            .map(|a| {
                let m = files::read_json::<ChatMonth>(&p, &p.chat(a, &month), &today, &mut self.health);
                m.days.get(&key).map_or(0, |x| x.messages())
            })
            .sum()
    }
}
