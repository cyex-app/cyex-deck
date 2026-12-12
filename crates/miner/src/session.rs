//! V114-50 What a channel did in this session (since the miner started with this account):
//! the first balance seen, minutes watched, and points earned per reason. V114-51 adds the
//! whole list up for the header. Memory only.

use serde::Serialize;
use ts_rs::TS;

use crate::stats::{Kind, KindTotal};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    /// The first balance seen this session.
    pub first_balance: Option<u64>,
    /// Seconds the miner watched.
    pub watched_secs: u64,
    /// Points earned per reason, in the order first seen.
    pub earns: Vec<KindTotal>,
}

impl Session {
    /// A balance was read; the first one is what gains are counted from.
    pub fn note_balance(&mut self, balance: u64) {
        self.first_balance.get_or_insert(balance);
    }

    /// Balance now minus the first seen; unknown until both are known.
    pub fn gain(&self, balance: Option<u64>) -> Option<i64> {
        Some(balance? as i64 - self.first_balance? as i64)
    }

    pub fn add_secs(&mut self, secs: u64) {
        self.watched_secs += secs;
    }

    /// Whole minutes watched.
    pub fn minutes(&self) -> u32 {
        u32::try_from(self.watched_secs / 60).unwrap_or(u32::MAX)
    }

    /// One `points-earned` (or bet result), by reason.
    pub fn earn(&mut self, kind: Kind, points: i64) {
        match self.earns.iter_mut().find(|e| e.kind == kind) {
            Some(e) => {
                e.count += 1;
                e.points += points;
            }
            None => self.earns.push(KindTotal {
                kind,
                points,
                count: 1,
            }),
        }
    }
}

/// V114-51 The numbers over the channel table.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "MinerHeader")]
pub struct Header {
    /// Channels in the list (helpers left out).
    pub channels: u32,
    /// Of those, live.
    pub live: u32,
    /// Getting watch time now: the miner's slots and streams playing here (W1).
    pub watching: u32,
    /// Sum of the known balances.
    #[ts(type = "number")]
    pub total_points: u64,
    /// Sum of the channels' session gains.
    #[ts(type = "number")]
    pub session_gain: i64,
    /// When the miner started with this account (unix ms); null while it isn't running.
    #[ts(type = "number | null")]
    pub started_at: Option<i64>,
}

/// One channel as the header counts it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Row {
    pub helper: bool,
    pub live: bool,
    pub watching: bool,
    pub balance: Option<u64>,
    pub gain: Option<i64>,
}

pub fn header(rows: impl IntoIterator<Item = Row>, started_at: Option<i64>) -> Header {
    let mut h = Header {
        started_at,
        ..Header::default()
    };
    for r in rows {
        h.watching += u32::from(r.watching);
        h.total_points += r.balance.unwrap_or(0);
        h.session_gain += r.gain.unwrap_or(0);
        if !r.helper {
            h.channels += 1;
            h.live += u32::from(r.live);
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v114_50_gain_counts_from_the_first_balance_seen() {
        let mut s = Session::default();
        assert_eq!(s.gain(Some(100)), None);
        s.note_balance(1_000);
        s.note_balance(1_200);
        assert_eq!(s.gain(Some(1_250)), Some(250));
        // Bets can take more than was earned.
        assert_eq!(s.gain(Some(400)), Some(-600));
        assert_eq!(s.gain(None), None);
    }

    #[test]
    fn v114_50_minutes_and_earns_by_reason() {
        let mut s = Session::default();
        s.add_secs(20);
        s.add_secs(100);
        assert_eq!(s.minutes(), 2);
        s.earn(Kind::Watch, 10);
        s.earn(Kind::Chest, 50);
        s.earn(Kind::Watch, 12);
        assert_eq!(
            s.earns,
            [
                KindTotal {
                    kind: Kind::Watch,
                    points: 22,
                    count: 2
                },
                KindTotal {
                    kind: Kind::Chest,
                    points: 50,
                    count: 1
                },
            ]
        );
    }

    #[test]
    fn v114_51_header_adds_up_and_leaves_helpers_out_of_the_counts() {
        let rows = [
            Row {
                live: true,
                watching: true,
                balance: Some(100),
                gain: Some(20),
                ..Row::default()
            },
            Row {
                balance: Some(50),
                gain: Some(-5),
                ..Row::default()
            },
            Row {
                helper: true,
                live: true,
                watching: true,
                balance: Some(7),
                gain: Some(1),
            },
        ];
        let h = header(rows, Some(5));
        assert_eq!(
            h,
            Header {
                channels: 2,
                live: 1,
                watching: 2,
                total_points: 157,
                session_gain: 16,
                started_at: Some(5)
            }
        );
        assert_eq!(header([], None), Header::default());
    }
}
