//! V119-03 Whether something shows our tray icon, and when a window hidden in the tray has to
//! come back because nothing does any more. Pure; `linux.rs` asks the bus, `platform` acts.

use std::time::{Duration, Instant};

/// How long the tray may be away before a window hidden in it comes back: a restarting panel
/// takes a few seconds.
pub const GRACE: Duration = Duration::from_secs(15);

/// What to do about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Came,
    Went,
    /// Nothing shows the icon and the window is hidden: show the window.
    ShowWindow,
}

pub struct TrayHost {
    there: bool,
    /// This watcher once said it has a host, so its "no host" can be believed.
    knows_hosts: bool,
    /// When to look whether the window is hidden (the tray is away).
    due: Option<Instant>,
    /// The session was locked at the last look: GNOME's tray is off then and comes back after.
    was_away: bool,
}

impl TrayHost {
    pub fn new(there: bool) -> Self {
        Self { there, knows_hosts: false, due: None, was_away: false }
    }

    /// The bus answered: whether the watcher name is `owned`, and whether the watcher says a
    /// host shows its icons (`None`: no answer). KDE's watcher outlives its panel; a watcher
    /// that never named a host counts as a tray, as it always did.
    pub fn answer(&mut self, owned: bool, host: Option<bool>, now: Instant) -> Option<Act> {
        self.knows_hosts = owned && (self.knows_hosts || host == Some(true));
        let there = owned && !(self.knows_hosts && host == Some(false));
        if there == self.there {
            return None;
        }
        self.there = there;
        self.was_away = false;
        self.due = (!there).then(|| now + GRACE);
        Some(if there { Act::Came } else { Act::Went })
    }

    /// How long until `look` has something to do; `None`: nothing until the bus says more.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.due.map(|d| d.saturating_duration_since(now))
    }

    /// The time from `wait` is over. `away`: the session is locked or asleep. After that the tray
    /// gets the whole time again.
    pub fn look(&mut self, away: bool, hidden: bool, now: Instant) -> Option<Act> {
        if self.due.is_none_or(|d| now < d) {
            return None;
        }
        if away || self.was_away {
            self.was_away = away;
            self.due = Some(now + GRACE);
            return None;
        }
        self.due = None;
        hidden.then_some(Act::ShowWindow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t0: Instant, secs: u64) -> Instant {
        t0 + Duration::from_secs(secs)
    }

    #[test]
    fn v119_03_a_window_hidden_in_a_tray_that_went_comes_back() {
        let t = Instant::now();
        let mut h = TrayHost::new(true);
        assert_eq!(h.answer(true, Some(true), t), None);
        assert_eq!(h.wait(t), None);
        assert_eq!(h.answer(false, None, t), Some(Act::Went));
        assert_eq!(h.wait(at(t, 5)), Some(Duration::from_secs(10)));
        assert_eq!(h.look(false, true, at(t, 14)), None);
        assert_eq!(h.look(false, true, at(t, 15)), Some(Act::ShowWindow));
        // Once only.
        assert_eq!((h.wait(at(t, 16)), h.look(false, true, at(t, 60))), (None, None));
    }

    #[test]
    fn v119_03_an_open_window_stays_as_it_is() {
        let t = Instant::now();
        let mut h = TrayHost::new(true);
        h.answer(false, None, t);
        assert_eq!(h.look(false, false, at(t, 15)), None);
        assert_eq!(h.wait(at(t, 16)), None);
    }

    #[test]
    fn v119_03_a_panel_that_restarts_changes_nothing() {
        let t = Instant::now();
        let mut h = TrayHost::new(true);
        assert_eq!(h.answer(false, None, t), Some(Act::Went));
        assert_eq!(h.answer(true, None, at(t, 4)), Some(Act::Came));
        assert_eq!((h.wait(at(t, 5)), h.look(false, true, at(t, 20))), (None, None));
    }

    #[test]
    fn v119_03_kdes_watcher_without_its_panel_is_no_tray() {
        let t = Instant::now();
        let mut h = TrayHost::new(true);
        assert_eq!(h.answer(true, Some(true), t), None);
        assert_eq!(h.answer(true, Some(false), t), Some(Act::Went));
        assert_eq!(h.answer(true, Some(true), at(t, 3)), Some(Act::Came));
        // No answer to the question: the owned name counts.
        assert_eq!(h.answer(true, None, at(t, 4)), None);
    }

    #[test]
    fn v119_03_a_watcher_that_never_names_a_host_counts_as_a_tray() {
        let t = Instant::now();
        let mut h = TrayHost::new(true);
        assert_eq!(h.answer(true, Some(false), t), None);
        let mut late = TrayHost::new(false);
        assert_eq!(late.answer(true, Some(false), t), Some(Act::Came));
        // The next watcher starts without the last one's credit.
        let mut h = TrayHost::new(true);
        h.answer(true, Some(true), t);
        h.answer(false, None, t);
        assert_eq!(h.answer(true, Some(false), t), Some(Act::Came));
    }

    #[test]
    fn v119_03_a_locked_session_waits_and_starts_over_after() {
        let t = Instant::now();
        let mut h = TrayHost::new(true);
        h.answer(false, None, t);
        assert_eq!(h.look(true, true, at(t, 15)), None);
        assert_eq!(h.look(true, true, at(t, 30)), None);
        // Unlocked: once more the whole time, in case the tray comes back too.
        assert_eq!(h.look(false, true, at(t, 45)), None);
        assert_eq!(h.look(false, true, at(t, 60)), Some(Act::ShowWindow));
    }

    #[test]
    fn v119_03_no_tray_from_the_start_never_pops_the_window_up() {
        let t = Instant::now();
        let mut h = TrayHost::new(false);
        assert_eq!(h.answer(false, None, t), None);
        assert_eq!(h.look(false, true, at(t, 100)), None);
        assert_eq!(h.answer(true, Some(true), at(t, 101)), Some(Act::Came));
    }
}
