//! V115-ST8 Channels and a channel's page, V115-ST9 categories and a category's page.

use std::collections::{BTreeMap, HashMap};

use time::Date;

use super::{Span, aggregate, channel_row, heat, secs, sorted_categories, sorted_channels};
use crate::clock::{self, Offset};
use crate::model::{
    WatchCategoryPage, WatchCategoryRow, WatchChannelPage, WatchChannelRow, WatchKind, WatchMonthBar, WatchRange, WatchStreamSort,
    WatchStretch,
};
use crate::piece::Piece;
use crate::range;
use crate::store::Store;

/// Pieces closer than this are one stretch.
const STRETCH_GAP_MS: i64 = 60_000;
const MONTHS: usize = 12;
const STREAMS: u32 = 20;

/// The last 12 local months, oldest first.
fn months_back(today: Date) -> Vec<Date> {
    let mut m = today.replace_day(1).unwrap_or(today);
    let mut out = vec![m];
    for _ in 1..MONTHS {
        m = clock::prev_month(m);
        out.push(m);
    }
    out.reverse();
    out
}

fn month_bars(pieces: &[Piece], today: Date, off: &Offset) -> Vec<WatchMonthBar> {
    let mut by: BTreeMap<String, i64> = months_back(today).into_iter().map(|m| (clock::month_of(m), 0)).collect();
    for (s, e) in range::union(pieces.iter().map(|p| (p.s, p.e)).collect(), 0) {
        clock::slices(s, e, off, |x| {
            if let Some(ms) = by.get_mut(&clock::month_of(x.day)) {
                *ms += x.ms;
            }
        });
    }
    by.into_iter().map(|(month, ms)| WatchMonthBar { month, secs: secs(ms) }).collect()
}

/// The parts of `pieces` inside `[from, to)`.
fn cut_to(pieces: &[Piece], from: i64, to: i64) -> Vec<Piece> {
    pieces.iter().filter(|p| p.e.min(to) > p.s.max(from)).map(|p| p.cut(p.s.max(from), p.e.min(to))).collect()
}

impl Store {
    /// The span of a range joined with the last 12 months (for the months bars).
    fn with_year(&self, span: &Span) -> Span {
        let today = self.today();
        let first = months_back(today)[0];
        Span { from: span.from.map(|f| f.min(first)), to: Some(span.to.map_or(today, |t| t.max(today))) }
    }

    pub fn channels(&mut self, r: &WatchRange) -> Vec<WatchChannelRow> {
        let span = self.span(r);
        let pieces = self.pieces_in(&span);
        let a = aggregate(&pieces, &*self.off);
        sorted_channels(&a, self.names())
    }

    pub fn categories(&mut self, r: &WatchRange) -> Vec<WatchCategoryRow> {
        let span = self.span(r);
        let pieces = self.pieces_in(&span);
        sorted_categories(&aggregate(&pieces, &*self.off))
    }

    /// `key` is an id or `@login`. `logins` names accounts for the chat counts.
    pub fn channel(&mut self, key: &str, r: &WatchRange, logins: &HashMap<String, String>) -> Option<WatchChannelPage> {
        let key = self.names().resolve(key).to_owned();
        let today = self.today();
        let span = self.span(r);
        let (from, to) = self.bounds(&span);
        let wide = self.with_year(&span);
        let mine: Vec<Piece> = self.pieces_in(&wide).into_iter().filter(|p| p.c == key).collect();
        let total = self.totals().channels.get(&key).cloned();
        if total.is_none() && mine.is_empty() && !self.names().channels.contains_key(&key) {
            return None;
        }
        let in_range = cut_to(&mine, from, to);
        let off = &*self.off;
        let a = aggregate(&in_range, off);
        let kind = |k: WatchKind| {
            secs(range::length(&range::union(in_range.iter().filter(|p| p.k == k).map(|p| (p.s, p.e)).collect(), 0)))
        };
        let longest = range::union(in_range.iter().map(|p| (p.s, p.e)).collect(), STRETCH_GAP_MS)
            .into_iter()
            .max_by_key(|(s, e)| e - s)
            .map(|(s, e)| WatchStretch { secs: secs(e - s), day: clock::day_key(clock::local_day(s, off)) });
        let months = month_bars(&mine, today, off);
        let names = &self.index.as_ref().expect("index").names;
        let row = a.channels.get(&key).map_or_else(|| super::channel_ref(&key, names), |c| channel_row(&key, c, names));
        let mut categories = sorted_categories(&a);
        for c in &mut categories {
            c.channels = 1;
        }
        let streams = self.streams(Some(&key), WatchStreamSort::Newest, 0, STREAMS).rows;
        let chat = self.chat_for_channel(&key, &span, logins);
        Some(WatchChannelPage {
            all_secs: total.as_ref().map_or(0, |t| secs(t.ms)),
            range_secs: secs(a.overall),
            live_secs: kind(WatchKind::Live),
            vod_secs: kind(WatchKind::Vod),
            clip_secs: kind(WatchKind::Clip),
            days: row.days,
            longest,
            first_day: total.map(|t| clock::day_key(clock::local_day(t.first, &*self.off))),
            months,
            heat: heat(&a.heat),
            categories,
            streams,
            chat,
            row,
        })
    }

    /// `None` is "No category".
    pub fn category(&mut self, name: Option<&str>, r: &WatchRange) -> Option<WatchCategoryPage> {
        let today = self.today();
        let span = self.span(r);
        let (from, to) = self.bounds(&span);
        let wide = self.with_year(&span);
        let mine: Vec<Piece> = self.pieces_in(&wide).into_iter().filter(|p| p.g.as_deref() == name).collect();
        let all_ms = match name {
            Some(n) => self.totals().categories.get(n).copied(),
            None => None,
        };
        if mine.is_empty() && all_ms.is_none() {
            return None;
        }
        let in_range = cut_to(&mine, from, to);
        let off = &*self.off;
        let a = aggregate(&in_range, off);
        let months = month_bars(&mine, today, off);
        let key = name.map(str::to_owned);
        let row = a.categories.get(&key).map_or_else(
            || WatchCategoryRow { name: key.clone(), ..WatchCategoryRow::default() },
            |c| super::category_row(&key, c),
        );
        let all_secs = all_ms.map_or_else(|| secs(range::length(&range::union(mine.iter().map(|p| (p.s, p.e)).collect(), 0))), secs);
        let channels = sorted_channels(&a, &self.index.as_ref().expect("index").names);
        Some(WatchCategoryPage { row, all_secs, months, heat: heat(&a.heat), channels })
    }
}
