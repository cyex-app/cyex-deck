//! V114-52 Recent bets, newest first, for the Miner view: the last [`RECENT`] placed this
//! run (memory only) and how each one ended.

use std::collections::VecDeque;

use serde::Serialize;
use ts_rs::TS;

/// Bets kept.
pub const RECENT: usize = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BetState")]
pub enum State {
    /// Placed, no result yet.
    #[default]
    Open,
    Won,
    Lost,
    Refunded,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RecentBet")]
pub struct Bet {
    /// The prediction's id.
    pub event_id: String,
    pub channel_id: String,
    /// The channel's display name.
    pub channel: String,
    /// The prediction's title.
    pub title: String,
    /// The outcome bet on.
    pub outcome: String,
    /// Points bet.
    #[ts(type = "number")]
    pub points: u64,
    pub state: State,
    /// What it brought, net: payout minus the bet when won, minus the bet when lost, 0 when
    /// refunded; null while open.
    #[ts(type = "number | null")]
    pub result_points: Option<i64>,
    /// When it was placed (unix ms).
    #[ts(type = "number")]
    pub at: i64,
}

/// Adds a bet at the front, keeping [`RECENT`].
pub fn push(list: &mut VecDeque<Bet>, bet: Bet) {
    list.retain(|b| b.event_id != bet.event_id);
    list.push_front(bet);
    list.truncate(RECENT);
}

/// A result came: `result` is Twitch's `WIN`, `LOSE` or `REFUND`, `won` the payout. True when
/// a bet changed.
pub fn resolve(list: &mut VecDeque<Bet>, event_id: &str, result: &str, won: u64) -> bool {
    let Some(b) = list.iter_mut().find(|b| b.event_id == event_id) else {
        return false;
    };
    let placed = b.points as i64;
    let (state, net) = match result {
        "WIN" => (State::Won, won as i64 - placed),
        "LOSE" => (State::Lost, -placed),
        "REFUND" => (State::Refunded, 0),
        _ => return false,
    };
    if b.state == state && b.result_points == Some(net) {
        return false;
    }
    b.state = state;
    b.result_points = Some(net);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bet(id: &str, points: u64) -> Bet {
        Bet {
            event_id: id.into(),
            points,
            ..Bet::default()
        }
    }

    #[test]
    fn v114_52_newest_first_and_capped() {
        let mut list = VecDeque::new();
        for i in 0..RECENT + 20 {
            push(&mut list, bet(&i.to_string(), 10));
        }
        assert_eq!(list.len(), RECENT);
        assert_eq!(list[0].event_id, (RECENT + 19).to_string());
        assert_eq!(list[RECENT - 1].event_id, "20");
        // The same prediction twice keeps one line.
        push(&mut list, bet("50", 30));
        assert_eq!(list.len(), RECENT);
        assert_eq!((list[0].event_id.as_str(), list[0].points), ("50", 30));
    }

    #[test]
    fn v114_52_results_change_the_state() {
        let mut list = VecDeque::new();
        push(&mut list, bet("w", 100));
        push(&mut list, bet("l", 100));
        push(&mut list, bet("r", 100));
        assert_eq!(list[0].state, State::Open);
        assert!(resolve(&mut list, "w", "WIN", 250));
        assert!(resolve(&mut list, "l", "LOSE", 0));
        assert!(resolve(&mut list, "r", "REFUND", 100));
        let of = |id: &str| {
            list.iter()
                .find(|b| b.event_id == id)
                .map(|b| (b.state, b.result_points))
        };
        assert_eq!(of("w"), Some((State::Won, Some(150))));
        assert_eq!(of("l"), Some((State::Lost, Some(-100))));
        assert_eq!(of("r"), Some((State::Refunded, Some(0))));
        // Told twice, unknown ids and results: no change.
        assert!(!resolve(&mut list, "w", "WIN", 250));
        assert!(!resolve(&mut list, "x", "WIN", 1));
        assert!(!resolve(&mut list, "w", "ODD", 1));
    }
}
