//! V116-10 (from V108-N26) When to talk to Discord. It rate-limits activity updates (5 per 20 s),
//! so changes are coalesced (only the newest wanted state is sent) and spaced 5 s apart (V116-22: Discord's
//! window allows 5 per 20 s, so 5 s stays inside it and a stream switch shows within seconds), across
//! reconnects too. A missing Discord is retried quietly, backing off from 20 s to 2 min. An
//! activity on show is sent again once a minute: that is how a Discord that quit or restarted
//! is noticed (the write fails) and gets it back after a reconnect. Nothing to show clears
//! the activity and keeps the pipe for a while, so toggling doesn't reconnect each time.
//! Pure: the worker passes in the time.

use std::time::{Duration, Instant};

use super::decide::Shown;

/// Between two updates.
pub const SPACING: Duration = Duration::from_secs(5);
/// First wait after Discord wasn't there; doubles per miss up to `RETRY_MAX`.
pub const RETRY: Duration = Duration::from_secs(20);
pub const RETRY_MAX: Duration = Duration::from_secs(120);
/// How long a pipe showing nothing stays open.
pub const IDLE: Duration = Duration::from_secs(60);
/// An activity on show is sent again after this long, to see the pipe still works.
pub const REFRESH: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing to do until a change comes in.
    Idle,
    /// Look again after this long.
    Wait(Duration),
    Connect,
    /// Closing the pipe clears the activity at once.
    Disconnect,
    /// An activity, or `None` to clear it.
    Send(Option<Shown>),
}

#[derive(Default)]
pub struct Plan {
    wanted: Option<Shown>,
    /// What Discord shows over this pipe (a new pipe shows nothing).
    shown: Option<Shown>,
    connected: bool,
    /// The setting is on: keep checking that Discord is there, even with nothing to show.
    probe: bool,
    /// Kept across reconnects: a new pipe doesn't reset Discord's limit.
    last_send: Option<Instant>,
    retry_at: Option<Instant>,
    /// Connects that failed in a row.
    misses: u32,
    /// Since when the pipe has shown nothing.
    blank_since: Option<Instant>,
}

impl Plan {
    /// The newest wanted state replaces any earlier one that wasn't sent.
    pub fn want(&mut self, s: Option<Shown>) {
        self.wanted = s;
    }

    pub fn set_probe(&mut self, on: bool) {
        self.probe = on;
    }

    pub fn probing(&self) -> bool {
        self.probe
    }

    pub fn step(&self, now: Instant) -> Step {
        if !self.connected {
            if self.wanted.is_none() && !self.probe {
                return Step::Idle;
            }
            return match self.retry_at {
                Some(t) if t > now => Step::Wait(t - now),
                _ => Step::Connect,
            };
        }
        let next_send = self.last_send.map(|t| t + SPACING).filter(|&t| t > now);
        if self.shown == self.wanted {
            if self.wanted.is_some() {
                let again = self.last_send.map_or(now, |t| t + REFRESH);
                return if now >= again {
                    Step::Send(self.wanted.clone())
                } else {
                    Step::Wait(again - now)
                };
            }
            let close_at = self.blank_since.unwrap_or(now) + IDLE;
            return if now >= close_at {
                Step::Disconnect
            } else {
                Step::Wait(close_at - now)
            };
        }
        match next_send {
            None => Step::Send(self.wanted.clone()),
            // A clear that would have to wait: closing the pipe clears at once.
            Some(_) if self.wanted.is_none() => Step::Disconnect,
            Some(t) => Step::Wait(t - now),
        }
    }

    pub fn connected(&mut self, now: Instant) {
        self.connected = true;
        self.retry_at = None;
        self.misses = 0;
        self.shown = None;
        self.blank_since = Some(now);
    }

    pub fn connect_failed(&mut self, now: Instant) {
        let wait = RETRY.saturating_mul(1 << self.misses.min(8)).min(RETRY_MAX);
        self.misses = self.misses.saturating_add(1);
        self.retry_at = Some(now + wait);
    }

    /// The pipe closed on its own (Discord quit) or stopped answering: try again after a pause.
    pub fn lost(&mut self, now: Instant) {
        self.connected = false;
        self.shown = None;
        self.retry_at = Some(now + RETRY);
    }

    pub fn disconnected(&mut self) {
        self.connected = false;
        self.shown = None;
        self.retry_at = None;
    }

    pub fn sent(&mut self, s: Option<Shown>, now: Instant) {
        self.blank_since = if s.is_none() { Some(now) } else { None };
        self.shown = s;
        self.last_send = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discord_activity::decide::Channel;

    fn w(login: &str) -> Shown {
        Shown::Channel(Channel {
            id: login.into(),
            login: login.into(),
            name: login.into(),
            picture: None,
        })
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn idle_without_a_want() {
        assert_eq!(Plan::default().step(Instant::now()), Step::Idle);
    }

    #[test]
    fn probing_connects_with_nothing_to_show_and_rechecks_after_idle() {
        let t0 = Instant::now();
        let mut p = Plan::default();
        p.set_probe(true);
        assert_eq!(p.step(t0), Step::Connect);
        p.connect_failed(t0);
        assert_eq!(p.step(t0 + secs(5)), Step::Wait(RETRY - secs(5)));
        assert_eq!(p.step(t0 + RETRY), Step::Connect);
        p.connected(t0);
        assert_eq!(p.step(t0 + secs(5)), Step::Wait(IDLE - secs(5)));
        assert_eq!(p.step(t0 + IDLE), Step::Disconnect);
        p.disconnected();
        assert_eq!(p.step(t0 + IDLE), Step::Connect);
        p.set_probe(false);
        assert_eq!(p.step(t0 + IDLE), Step::Idle);
    }

    #[test]
    fn connects_then_sends_at_once_and_refreshes_a_minute_later() {
        let t0 = Instant::now();
        let mut p = Plan::default();
        p.want(Some(w("a")));
        assert_eq!(p.step(t0), Step::Connect);
        p.connected(t0);
        assert_eq!(p.step(t0), Step::Send(Some(w("a"))));
        p.sent(Some(w("a")), t0);
        assert_eq!(p.step(t0 + secs(20)), Step::Wait(REFRESH - secs(20)));
        assert_eq!(p.step(t0 + REFRESH), Step::Send(Some(w("a"))));
    }

    #[test]
    fn changes_are_spaced_and_coalesced() {
        let t0 = Instant::now();
        let mut p = Plan::default();
        p.want(Some(w("a")));
        p.connected(t0);
        p.sent(Some(w("a")), t0);
        p.want(Some(w("b")));
        p.want(Some(w("c")));
        assert_eq!(p.step(t0 + secs(2)), Step::Wait(secs(3)));
        assert_eq!(p.step(t0 + SPACING), Step::Send(Some(w("c"))));
    }

    #[test]
    fn two_quick_switches_send_only_the_newest_five_seconds_after_the_first() {
        let t0 = Instant::now();
        let mut p = Plan::default();
        p.want(Some(w("a")));
        p.connected(t0);
        assert_eq!(p.step(t0), Step::Send(Some(w("a"))));
        p.sent(Some(w("a")), t0);
        p.want(Some(w("b")));
        assert_eq!(p.step(t0 + secs(1)), Step::Wait(secs(4)));
        p.want(Some(w("c")));
        assert_eq!(p.step(t0 + secs(4)), Step::Wait(secs(1)));
        assert_eq!(p.step(t0 + secs(5)), Step::Send(Some(w("c"))));
        p.sent(Some(w("c")), t0 + secs(5));
        assert_eq!(p.step(t0 + secs(6)), Step::Wait(REFRESH - secs(1)));
    }

    #[test]
    fn switching_back_before_the_send_sends_nothing_new() {
        let t0 = Instant::now();
        let mut p = Plan::default();
        p.want(Some(w("a")));
        p.connected(t0);
        p.sent(Some(w("a")), t0);
        p.want(Some(w("b")));
        p.want(Some(w("a")));
        assert_eq!(p.step(t0 + secs(1)), Step::Wait(REFRESH - secs(1)));
    }

    #[test]
    fn generic_to_generic_is_no_change() {
        let t0 = Instant::now();
        let mut p = Plan::default();
        p.want(Some(Shown::Generic));
        p.connected(t0);
        p.sent(Some(Shown::Generic), t0);
        p.want(Some(Shown::Generic));
        assert!(matches!(p.step(t0 + secs(1)), Step::Wait(_)));
    }

    #[test]
    fn nothing_wanted_clears_and_keeps_the_pipe_a_while() {
        let t0 = Instant::now();
        let mut p = Plan::default();
        p.want(Some(w("a")));
        p.connected(t0);
        p.sent(Some(w("a")), t0);
        let t1 = t0 + SPACING;
        p.want(None);
        assert_eq!(p.step(t1), Step::Send(None));
        p.sent(None, t1);
        assert_eq!(p.step(t1 + secs(10)), Step::Wait(IDLE - secs(10)));
        // Back on within the minute: same pipe, spaced from the clear.
        p.want(Some(w("a")));
        assert_eq!(p.step(t1 + secs(2)), Step::Wait(secs(3)));
        assert_eq!(p.step(t1 + SPACING), Step::Send(Some(w("a"))));
        p.sent(Some(w("a")), t1 + SPACING);
        p.want(None);
        let t2 = t1 + SPACING + SPACING;
        assert_eq!(p.step(t2), Step::Send(None));
        p.sent(None, t2);
        assert_eq!(p.step(t2 + IDLE), Step::Disconnect);
        p.disconnected();
        assert_eq!(p.step(t2 + IDLE), Step::Idle);
    }

    #[test]
    fn a_clear_inside_the_spacing_closes_and_the_next_start_is_spaced() {
        let t0 = Instant::now();
        let mut p = Plan::default();
        p.want(Some(w("a")));
        p.connected(t0);
        p.sent(Some(w("a")), t0);
        p.want(None);
        assert_eq!(p.step(t0 + secs(2)), Step::Disconnect);
        p.disconnected();
        p.want(Some(w("b")));
        assert_eq!(p.step(t0 + secs(3)), Step::Connect);
        p.connected(t0 + secs(3));
        assert_eq!(p.step(t0 + secs(3)), Step::Wait(secs(2)));
        assert_eq!(p.step(t0 + SPACING), Step::Send(Some(w("b"))));
    }

    #[test]
    fn a_missing_discord_is_retried_with_backoff() {
        let t0 = Instant::now();
        let mut p = Plan::default();
        p.want(Some(w("a")));
        let mut t = t0;
        let mut waits = Vec::new();
        for _ in 0..6 {
            assert_eq!(p.step(t), Step::Connect);
            p.connect_failed(t);
            let Step::Wait(d) = p.step(t) else {
                panic!("no wait")
            };
            waits.push(d.as_secs());
            t += d;
        }
        assert_eq!(waits, [20, 40, 80, 120, 120, 120]);
        p.connected(t);
        p.lost(t);
        assert_eq!(p.step(t), Step::Wait(RETRY));
        p.connect_failed(t + RETRY);
        assert_eq!(p.step(t + RETRY), Step::Wait(RETRY));
    }

    #[test]
    fn a_lost_pipe_reconnects_and_resends() {
        let t0 = Instant::now();
        let mut p = Plan::default();
        p.want(Some(w("a")));
        p.connected(t0);
        p.sent(Some(w("a")), t0);
        p.lost(t0 + REFRESH);
        assert_eq!(p.step(t0 + REFRESH), Step::Wait(RETRY));
        p.connected(t0 + REFRESH + RETRY);
        assert_eq!(p.step(t0 + REFRESH + RETRY), Step::Send(Some(w("a"))));
    }
}
