//! V115-ST2 The same stream in two windows counts once: the wall time already written for a
//! stream key in the last 3 h is taken out of a new piece before it is written. The overall
//! total is kept the same way across all streams (two at once count once).

use std::collections::HashMap;

use crate::piece::Piece;
use crate::range;

pub const KEEP_MS: i64 = 3 * 3_600_000;

#[derive(Clone, Default)]
pub struct Dedup {
    streams: HashMap<String, Vec<(i64, i64)>>,
    all: Vec<(i64, i64)>,
    newest: i64,
}

impl Dedup {
    /// The parts of `p` not yet counted for its stream, recorded as counted now.
    pub fn take(&mut self, p: &Piece) -> Vec<Piece> {
        self.newest = self.newest.max(p.e);
        self.prune();
        let taken = self.streams.entry(p.t.clone()).or_default();
        let fresh: Vec<Piece> = range::subtract(p.s, p.e, taken).into_iter().map(|(s, e)| p.cut(s, e)).collect();
        range::insert(taken, p.s, p.e, 0);
        fresh
    }

    /// Wall time of `[s, e)` not yet in the overall total, as intervals; recorded.
    pub fn overall(&mut self, s: i64, e: i64) -> Vec<(i64, i64)> {
        let fresh = range::subtract(s, e, &self.all);
        range::insert(&mut self.all, s, e, 0);
        fresh
    }

    fn prune(&mut self) {
        let edge = self.newest - KEEP_MS;
        self.streams.retain(|_, v| {
            v.retain(|&(_, e)| e > edge);
            !v.is_empty()
        });
        self.all.retain(|&(_, e)| e > edge);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::WatchKind;

    fn piece(t: &str, s: i64, e: i64) -> Piece {
        Piece { s, e, k: WatchKind::Live, c: "1".into(), g: None, t: t.into(), a: Some(s as f64 / 1000.0), b: Some(e as f64 / 1000.0) }
    }

    #[test]
    fn overlap_of_one_stream_counts_once() {
        let mut d = Dedup::default();
        assert_eq!(d.take(&piece("x", 0, 60_000)).len(), 1);
        let second = d.take(&piece("x", 30_000, 90_000));
        assert_eq!(second.len(), 1);
        assert_eq!((second[0].s, second[0].e), (60_000, 90_000));
        assert_eq!(second[0].a, Some(60.0));
        assert!(d.take(&piece("x", 10_000, 50_000)).is_empty());
        // Another stream at the same time is its own.
        assert_eq!(d.take(&piece("y", 0, 60_000)).len(), 1);
    }

    #[test]
    fn overall_counts_two_streams_once() {
        let mut d = Dedup::default();
        assert_eq!(range::length(&d.overall(0, 3_600_000)), 3_600_000);
        assert_eq!(range::length(&d.overall(1_800_000, 5_400_000)), 1_800_000);
    }

    #[test]
    fn forgets_after_three_hours() {
        let mut d = Dedup::default();
        d.take(&piece("x", 0, 60_000));
        d.take(&piece("z", KEEP_MS + 120_000, KEEP_MS + 180_000));
        // Long gone: counts again (only a resend this late could hit it).
        assert_eq!(d.take(&piece("x", 0, 60_000)).len(), 1);
    }
}
