//! V115-ST12 All-time totals for milestones and the total cards: built once per run by one
//! scan of the month files (off the UI thread), then kept up to date by each write.

use std::collections::{BTreeMap, HashMap};

use time::Date;

use crate::clock::{self, Offset};
use crate::piece::Piece;
use crate::range;
use crate::side::{ChatMonth, Names};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelTotal {
    pub ms: i64,
    pub first: i64,
    pub last: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatTotal {
    pub all: u64,
    pub channels: HashMap<String, u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    /// Wall time watched, two streams at once counted once.
    pub all_ms: i64,
    /// The same per local day.
    pub days: BTreeMap<Date, i64>,
    pub channels: HashMap<String, ChannelTotal>,
    /// Named categories only.
    pub categories: HashMap<String, i64>,
    /// Per account.
    pub chat: HashMap<String, ChatTotal>,
}

/// A day counts for "days in a row" from 5 min on.
pub const STREAK_DAY_MS: i64 = 5 * 60_000;

impl Totals {
    /// One month's pieces (already resolved to id keys).
    pub fn add_month(&mut self, pieces: &[Piece], off: &Offset) {
        let all = range::union(pieces.iter().map(|p| (p.s, p.e)).collect(), 0);
        for (s, e) in all {
            self.add_overall(s, e, off);
        }
        let mut by_channel: HashMap<&str, Vec<(i64, i64)>> = HashMap::new();
        let mut by_category: HashMap<&str, Vec<(i64, i64)>> = HashMap::new();
        for p in pieces {
            by_channel.entry(&p.c).or_default().push((p.s, p.e));
            if let Some(g) = &p.g {
                by_category.entry(g).or_default().push((p.s, p.e));
            }
        }
        for (c, v) in by_channel {
            let u = range::union(v, 0);
            let (first, last) = (u.first().map_or(0, |x| x.0), u.last().map_or(0, |x| x.1));
            self.add_channel(c, range::length(&u), first, last);
        }
        for (g, v) in by_category {
            *self.categories.entry(g.to_owned()).or_default() += range::length(&range::union(v, 0));
        }
    }

    pub fn add_overall(&mut self, s: i64, e: i64, off: &Offset) {
        self.all_ms += e - s;
        clock::slices(s, e, off, |x| *self.days.entry(x.day).or_default() += x.ms);
    }

    pub fn add_channel(&mut self, c: &str, ms: i64, first: i64, last: i64) {
        let t = self.channels.entry(c.to_owned()).or_insert(ChannelTotal { ms: 0, first, last });
        t.ms += ms;
        t.first = t.first.min(first);
        t.last = t.last.max(last);
    }

    /// A piece written now (its overall share comes separately, after dedup across streams).
    pub fn add_piece(&mut self, p: &Piece) {
        self.add_channel(&p.c, p.ms(), p.s, p.e);
        if let Some(g) = &p.g {
            *self.categories.entry(g.clone()).or_default() += p.ms();
        }
    }

    pub fn add_chat(&mut self, account: &str, month: &ChatMonth, names: &Names) {
        let t = self.chat.entry(account.to_owned()).or_default();
        for d in month.days.values() {
            for (c, n) in &d.ch {
                let n = u64::from(*n);
                t.all += n;
                *t.channels.entry(names.resolve(c).to_owned()).or_default() += n;
            }
        }
    }

    /// Days in a row with 5 min or more, ending today or yesterday; and the first of them.
    pub fn streak(&self, today: Date) -> (u32, Option<Date>) {
        let watched = |d: Date| self.days.get(&d).is_some_and(|ms| *ms >= STREAK_DAY_MS);
        let mut day = if watched(today) {
            today
        } else {
            match today.previous_day() {
                Some(y) if watched(y) => y,
                _ => return (0, None),
            }
        };
        let mut n = 1;
        while let Some(prev) = day.previous_day().filter(|p| watched(*p)) {
            day = prev;
            n += 1;
        }
        (n, Some(day))
    }

    /// Sum of local days `from..=to`.
    pub fn between(&self, from: Date, to: Date) -> i64 {
        self.days.range(from..=to).map(|(_, ms)| ms).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::parse_day;

    #[test]
    fn streak_counts_back_from_today_or_yesterday() {
        let mut t = Totals::default();
        let today = parse_day("2026-12-13").unwrap();
        for back in 1..=8 {
            t.days.insert(today.checked_sub(time::Duration::days(back)).unwrap(), STREAK_DAY_MS);
        }
        // A short day breaks nothing before it but doesn't count.
        t.days.insert(today.checked_sub(time::Duration::days(9)).unwrap(), 60_000);
        let (n, from) = t.streak(today);
        assert_eq!(n, 8);
        assert_eq!(from.map(crate::clock::day_key).as_deref(), Some("2026-12-05"));
        t.days.insert(today, STREAK_DAY_MS);
        assert_eq!(t.streak(today).0, 9);
        assert_eq!(t.streak(today.checked_add(time::Duration::days(3)).unwrap()).0, 0);
    }
}
