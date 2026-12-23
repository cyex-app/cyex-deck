//! V110-F02 The watchdog's decisions, in plain values: no windows, no clocks of its own.

use std::time::{Duration, Instant};

/// No frame for this long while shown: the window may have stopped painting.
pub const STALL: Duration = Duration::from_secs(3);
/// After a nudge, frames get this long to come back before the page reloads.
pub const RETRY: Duration = Duration::from_secs(3);
/// At most one watchdog reload per window in this time.
pub const RELOAD_GAP: Duration = Duration::from_secs(120);
/// A (re)loading page gets this long before its first ping counts as late.
pub(super) const LOAD_GRACE: Duration = Duration::from_secs(10);
/// L133 No frame and no answer to a script for this long while it should paint: the page hangs.
pub const HUNG: Duration = Duration::from_secs(10);
/// V118-22 The same on Windows, where a page read back from the disk (after hibernation, on a
/// full machine) isn't told apart from a hung one: ending a healthy page costs more than waiting.
pub const WINDOWS_HUNG: Duration = Duration::from_secs(25);

/// What the watchdog does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    None,
    Nudge,
    Reload,
}

/// What a page told the watchdog.
#[derive(Clone, Copy, Debug)]
pub struct Page {
    /// Its last frame ping, or when it was last given a fresh start (shown, loaded, dragged,
    /// resumed). May lie ahead (load grace).
    pub frame: Instant,
    /// `document.visibilityState` at its last ping.
    pub visible: bool,
    /// When it last answered a script.
    pub answer: Option<Instant>,
    /// When the watchdog last nudged it.
    pub nudged: Option<Instant>,
    /// It was visible when nudged. The nudge hides and shows the webview, so the page may
    /// say "hidden" right after; a stall that began visible still ends in a reload.
    pub nudged_visible: bool,
    /// V118-12 The first input or focus since its last frame (Linux; `None` elsewhere).
    pub input: Option<Instant>,
}

impl Page {
    pub(super) fn fresh(at: Instant, visible: bool) -> Self {
        Self {
            frame: at,
            visible,
            answer: None,
            nudged: None,
            nudged_visible: false,
            input: None,
        }
    }

    /// V118-12 The user moved, typed or came back to the window at `now`.
    pub(super) fn touched(&mut self, now: Instant) {
        if self.input.is_none_or(|i| i < self.frame) {
            self.input = Some(now);
        }
    }
}

/// What Windows says about the window and the system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gate {
    /// Minimized, hidden or in the tray.
    pub minimized: bool,
    /// Asleep, monitor off or session locked: nothing paints anyway.
    pub suspended: bool,
    /// A window drag or resize runs.
    pub dragging: bool,
    /// The window the user works in.
    pub foreground: bool,
    /// V118-12 Wayland: a compositor with its outputs off (DPMS, no lock) sends no frames and
    /// says nothing about it.
    pub wayland: bool,
}

/// The page has sent no frame for `STALL` where it should have: shown, the system awake,
/// no drag, and its page visible (or hidden although its window is in front).
pub fn stalled(p: &Page, g: &Gate, now: Instant) -> bool {
    !g.minimized
        && !g.suspended
        && !g.dragging
        && (p.visible || g.foreground)
        && now.saturating_duration_since(p.frame) >= STALL
}

/// V110-F02 The watchdog's step for one page. Nothing unless it stalled and answered a
/// script since the stall began (a page that doesn't answer is hung, F01's case). Then a
/// nudge; a visible page still without frames `RETRY` after it reloads. A hidden page is
/// only nudged, once per stall. V118-12 On Wayland a page that answers reloads only when the
/// user is there (`used`).
pub fn decide(p: &Page, g: &Gate, now: Instant) -> Step {
    if !stalled(p, g, now) {
        return Step::None;
    }
    let since = p.frame.checked_add(STALL).unwrap_or(p.frame);
    if !p.answer.is_some_and(|a| a >= since) {
        return Step::None;
    }
    match p.nudged.filter(|&n| n >= p.frame) {
        None => Step::Nudge,
        Some(n)
            if (p.visible || p.nudged_visible)
                && now.saturating_duration_since(n) >= RETRY
                && (!g.wayland || used(p, now)) =>
        {
            Step::Reload
        }
        Some(_) => Step::None,
    }
}

/// V118-12 The user is at the window: input or focus since the last frame, and still no frame
/// `STALL` and `RETRY` later. Waking the screen is input too, and its frames need a moment.
fn used(p: &Page, now: Instant) -> bool {
    p.input.is_some_and(|i| i >= p.frame && now.saturating_duration_since(i) >= STALL + RETRY)
}

/// L133 The page stalled, hasn't answered a script since the stall began, and that for `HUNG`:
/// its web process hangs. WebKitGTK doesn't always say so (`is-web-process-responsive` stayed
/// true on a tester's Mint machine while the page was frozen for 30 s and more).
/// V117-26 `wait` is `hung_wait`: `HUNG`, longer while hangs repeat.
pub fn hung(p: &Page, g: &Gate, now: Instant, wait: Duration) -> bool {
    let since = p.frame.checked_add(STALL).unwrap_or(p.frame);
    stalled(p, g, now) && !p.answer.is_some_and(|a| a >= since) && now.saturating_duration_since(p.frame) >= wait
}

/// L145 The web process (shared by every window, L80) hangs: the main page hasn't answered a
/// script for `HUNG`, whatever its window shows. A pop-out or a window behind others on Wayland
/// sends no frames, so `hung` never saw those. Not while the system sleeps or is locked; `last`
/// may lie ahead (load grace).
pub fn process_hung(last: Instant, suspended: bool, now: Instant, wait: Duration) -> bool {
    !suspended && now.saturating_duration_since(last) >= wait
}

/// V118-25 The later of the last answer in time and a late one. The page's grace after a load
/// (a time ahead) stays.
pub fn later(answer: Option<Instant>, late: Option<Instant>) -> Option<Instant> {
    answer.max(late)
}

/// V118-25 A page that answered a probe within `HUNG`, however late, is slow and not hung: ending its
/// web process would start every chat and stream over and make it slower still.
pub fn answers_late(reply: Option<Instant>, now: Instant) -> bool {
    reply.is_some_and(|r| now.saturating_duration_since(r) < HUNG)
}

/// V117-26 How long the web process may not answer before a restart. A hang that came back
/// within `REPEAT_RESTART` of the last restart gets longer to clear on its own: a Mint tester's
/// page hung again every ~90 s and was restarted each time (the chat flickered and all six
/// streams started over), so a hang that would pass by itself was never seen to.
pub fn hung_wait(streak: u32, last_restart: Option<Instant>, now: Instant) -> Duration {
    let repeat = last_restart.is_some_and(|l| now.saturating_duration_since(l) < REPEAT_RESTART);
    match if repeat { streak } else { 0 } {
        0 => HUNG,
        1 => REPEAT_HUNG,
        _ => LONG_HUNG,
    }
}

/// V117-26 The wait after one repeat hang restart, and after two or more.
pub const REPEAT_HUNG: Duration = Duration::from_secs(30);
pub const LONG_HUNG: Duration = Duration::from_secs(60);

/// V117-26 The restarts in a row, counting the one at `at`: one more when the last was within
/// `REPEAT_RESTART`, else it starts over at 1.
pub fn next_streak(streak: u32, last_restart: Option<Instant>, at: Instant) -> u32 {
    if last_restart.is_some_and(|l| at.saturating_duration_since(l) < REPEAT_RESTART) { streak.saturating_add(1) } else { 1 }
}

/// L163 A web process that waits on the disk (state D, or pages read in since the last look) is
/// slow, not hung: on WSL a cold start read its files at 1-4 MB/s and stood still for 18-27 s,
/// then went on by itself, while a restart at `HUNG` left the page held with no video. It gets
/// up to this long; a real hang (no disk wait) still restarts at `HUNG`.
pub const DISK_HUNG: Duration = Duration::from_secs(60);

/// L163 Whether a hang restart waits because the web process waits on the disk.
pub fn disk_wait(on_disk: bool, quiet: Duration) -> bool {
    on_disk && quiet < DISK_HUNG
}

/// L146 Pages that load this soon after a hang restart start their players held.
pub const HOLD_AFTER: Duration = Duration::from_secs(30);

/// L163 A second hang restart this soon after the one before is a repeat.
pub const REPEAT_RESTART: Duration = Duration::from_secs(10 * 60);

/// L146 Whether a page loading `now` starts its players held: a hang restart ran under
/// `HOLD_AFTER` ago (the reloaded page and the windows L138 reloads with it). L163 Only when
/// holding helps: the restart is a repeat (`prev` under `REPEAT_RESTART` before it). A first
/// restart for another reason (a slow first start on a busy disk) plays on, as the user had
/// asked. L165 Never while the sound system doesn't answer: the page holds what would wait on it
/// (`soundGate`), so the video plays without sound instead of waiting for a click.
pub fn held_after(restart: Option<Instant>, prev: Option<Instant>, sound_stalled: bool, now: Instant) -> bool {
    let Some(r) = restart else { return false };
    let soon = now.saturating_duration_since(r) < HOLD_AFTER;
    let repeat = prev.is_some_and(|p| r.saturating_duration_since(p) < REPEAT_RESTART);
    soon && repeat && !sound_stalled
}

/// L148 While the sound system doesn't answer, a hung page restarts at most this often (it
/// comes back with the note, L165 playing without sound), not every 30 s: a restart right after would most
/// likely hang the same way. A page that hangs for another reason still restarts, later.
pub const STALL_RESTART_GAP: Duration = Duration::from_secs(120);

/// L148 Whether a hang restart may run: always outside a sound-system stall, else not within
/// `STALL_RESTART_GAP` of the last one.
pub fn may_restart(sound_stalled: bool, last: Option<Instant>, now: Instant) -> bool {
    !sound_stalled || last.is_none_or(|l| now.saturating_duration_since(l) >= STALL_RESTART_GAP)
}

/// V110-F16 The step when the reload was refused: a nudge, but only once per `RELOAD_GAP`.
pub(super) fn skipped_reload(nudges: &mut RateLimit, at: Instant) -> Step {
    if nudges.take(at) { Step::Nudge } else { Step::None }
}

/// V118-10 A page that didn't answer, was restarted and never drew a frame since: its process
/// isn't the problem (WebView2's browser process may hang), so the app starts again.
pub(super) fn restart_app(tries: u32, p: &Page, g: &Gate, now: Instant) -> bool {
    tries > 0 && hung(p, g, now, WINDOWS_HUNG)
}

/// At most one go per `gap`.
#[derive(Clone, Copy, Debug)]
pub struct RateLimit {
    gap: Duration,
    last: Option<Instant>,
}

impl RateLimit {
    pub const fn new(gap: Duration) -> Self {
        Self { gap, last: None }
    }

    /// Whether a go is allowed now; takes it when so.
    pub fn take(&mut self, now: Instant) -> bool {
        if self
            .last
            .is_some_and(|l| now.saturating_duration_since(l) < self.gap)
        {
            return false;
        }
        self.last = Some(now);
        true
    }

    /// How long until the next go is allowed.
    pub fn left(&self, now: Instant) -> Duration {
        self.last.map_or(Duration::ZERO, |l| self.gap.saturating_sub(now.saturating_duration_since(l)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn a_skipped_reload_nudges_once_per_gap() {
        let t0 = Instant::now();
        let mut l = RateLimit::new(RELOAD_GAP);
        assert_eq!(skipped_reload(&mut l, t0), Step::Nudge);
        assert_eq!(skipped_reload(&mut l, t0 + secs(3)), Step::None);
        assert_eq!(skipped_reload(&mut l, t0 + secs(119)), Step::None);
        assert_eq!(skipped_reload(&mut l, t0 + secs(120)), Step::Nudge);
    }

    #[test]
    fn v118_10_the_wait_left_until_the_next_go() {
        let t0 = Instant::now();
        let mut l = RateLimit::new(secs(5));
        assert_eq!(l.left(t0), Duration::ZERO);
        assert!(l.take(t0));
        assert_eq!(l.left(t0 + secs(2)), secs(3));
        assert_eq!(l.left(t0 + secs(9)), Duration::ZERO);
        assert!(l.take(t0 + secs(5)));
    }

    #[test]
    fn v118_10_a_restart_that_brought_no_frame_restarts_the_app() {
        let t0 = Instant::now();
        let p = page(t0, None, None);
        assert!(!restart_app(0, &p, &shown(), t0 + secs(60)));
        assert!(!restart_app(1, &p, &shown(), t0 + secs(24)));
        assert!(restart_app(1, &p, &shown(), t0 + secs(25)));
        // The page answers scripts: it is alive, a nudge or reload is its way back.
        assert!(!restart_app(1, &page(t0, Some(5), None), &shown(), t0 + secs(10)));
        let minimized = Gate { minimized: true, ..shown() };
        assert!(!restart_app(1, &p, &minimized, t0 + secs(60)));
    }

    fn shown() -> Gate {
        Gate {
            foreground: true,
            ..Gate::default()
        }
    }

    /// A page whose last frame was at `t0`, answering `answer` s after it.
    fn page(t0: Instant, answer: Option<u64>, nudged: Option<u64>) -> Page {
        Page {
            frame: t0,
            visible: true,
            answer: answer.map(|a| t0 + secs(a)),
            nudged: nudged.map(|n| t0 + secs(n)),
            nudged_visible: nudged.is_some(),
            input: None,
        }
    }

    #[test]
    fn v118_12_wayland_without_frames_reloads_only_for_a_user() {
        let t0 = Instant::now();
        let wayland = Gate { wayland: true, ..shown() };
        let mut p = page(t0, Some(600), Some(3));
        // Outputs off: hours without a frame, the page answers.
        assert_eq!(decide(&p, &wayland, t0 + secs(3600)), Step::None);
        assert_eq!(decide(&p, &shown(), t0 + secs(3600)), Step::Reload);
        // Input from before the last frame doesn't count.
        p.input = Some(t0.checked_sub(secs(1)).unwrap());
        assert_eq!(decide(&p, &wayland, t0 + secs(3600)), Step::None);
        // The mouse wakes the screen: frames get 6 s, however much it moves on.
        p.touched(t0 + secs(3600));
        p.touched(t0 + secs(3604));
        assert_eq!(decide(&p, &wayland, t0 + secs(3605)), Step::None);
        assert_eq!(decide(&p, &wayland, t0 + secs(3606)), Step::Reload);
    }

    #[test]
    fn frames_coming_means_nothing() {
        let t0 = Instant::now();
        assert_eq!(
            decide(&page(t0, Some(2), None), &shown(), t0 + secs(2)),
            Step::None
        );
        assert_eq!(
            decide(
                &page(t0, Some(1), None),
                &shown(),
                t0 + Duration::from_millis(2999)
            ),
            Step::None
        );
    }

    #[test]
    fn a_stall_with_an_answer_nudges_then_reloads() {
        let t0 = Instant::now();
        assert_eq!(
            decide(&page(t0, Some(3), None), &shown(), t0 + secs(3)),
            Step::Nudge
        );
        // Nudged at 3 s: nothing until 3 s later, then the reload.
        assert_eq!(
            decide(&page(t0, Some(5), Some(3)), &shown(), t0 + secs(5)),
            Step::None
        );
        assert_eq!(
            decide(&page(t0, Some(6), Some(3)), &shown(), t0 + secs(6)),
            Step::Reload
        );
    }

    #[test]
    fn l133_no_answer_for_ten_seconds_is_a_hang() {
        let t0 = Instant::now();
        assert!(!hung(&page(t0, None, None), &shown(), t0 + Duration::from_millis(9999), HUNG));
        assert!(hung(&page(t0, None, None), &shown(), t0 + secs(10), HUNG));
        // An answer from before the stall doesn't count; one since it does.
        assert!(hung(&page(t0, Some(2), None), &shown(), t0 + secs(10), HUNG));
        assert!(!hung(&page(t0, Some(4), None), &shown(), t0 + secs(10), HUNG));
        // Minimized or asleep: not painting, so not hung.
        let minimized = Gate { minimized: true, ..shown() };
        assert!(!hung(&page(t0, None, None), &minimized, t0 + secs(30), HUNG));
    }

    #[test]
    fn no_answer_since_the_stall_is_not_ours() {
        let t0 = Instant::now();
        assert_eq!(decide(&page(t0, None, None), &shown(), t0 + secs(10)), Step::None);
        // An answer from before the stall doesn't count.
        assert_eq!(
            decide(&page(t0, Some(1), None), &shown(), t0 + secs(10)),
            Step::None
        );
    }

    #[test]
    fn minimized_asleep_or_dragged_waits() {
        let t0 = Instant::now();
        let p = page(t0, Some(9), None);
        let now = t0 + secs(10);
        for g in [
            Gate {
                minimized: true,
                ..shown()
            },
            Gate {
                suspended: true,
                ..shown()
            },
            Gate {
                dragging: true,
                ..shown()
            },
        ] {
            assert_eq!(decide(&p, &g, now), Step::None, "{g:?}");
        }
    }

    #[test]
    fn a_hidden_page_counts_only_in_the_front_window() {
        let t0 = Instant::now();
        let hidden = Page {
            visible: false,
            ..page(t0, Some(9), None)
        };
        assert!(!hidden.nudged_visible);
        let now = t0 + secs(10);
        // Covered by another window: Chromium hid it on purpose.
        assert_eq!(decide(&hidden, &Gate::default(), now), Step::None);
        assert_eq!(decide(&hidden, &shown(), now), Step::Nudge);
        let nudged = Page {
            nudged: Some(t0 + secs(4)),
            ..hidden
        };
        assert_eq!(decide(&nudged, &shown(), now), Step::None);
        // Visible when nudged, "hidden" after (the nudge hides and shows): still reloads.
        let flipped = Page {
            nudged_visible: true,
            ..nudged
        };
        assert_eq!(decide(&flipped, &shown(), now), Step::Reload);
    }

    #[test]
    fn a_frame_after_the_nudge_starts_a_new_stall() {
        let t0 = Instant::now();
        // Nudged at 3 s, frames back at 4 s, stalled again from 7 s.
        let p = Page {
            frame: t0 + secs(4),
            ..page(t0, Some(8), Some(3))
        };
        assert_eq!(decide(&p, &shown(), t0 + secs(8)), Step::Nudge);
    }

    #[test]
    fn load_grace_lies_ahead() {
        let t0 = Instant::now();
        let p = Page::fresh(t0 + LOAD_GRACE, true);
        assert!(!stalled(&p, &shown(), t0 + secs(12)));
        assert!(stalled(&p, &shown(), t0 + LOAD_GRACE + STALL));
    }

    #[test]
    fn reloads_at_most_every_two_minutes() {
        let t0 = Instant::now();
        let mut r = RateLimit::new(RELOAD_GAP);
        assert!(r.take(t0));
        assert!(!r.take(t0));
        assert!(!r.take(t0 + RELOAD_GAP - secs(1)));
        assert!(r.take(t0 + RELOAD_GAP));
        assert!(!r.take(t0 + RELOAD_GAP + secs(1)));
    }

    #[test]
    fn l145_the_process_hangs_after_ten_quiet_seconds() {
        let t0 = Instant::now();
        assert!(!process_hung(t0, false, t0 + secs(9), HUNG));
        assert!(process_hung(t0, false, t0 + HUNG, HUNG));
        // Asleep or locked: never.
        assert!(!process_hung(t0, true, t0 + secs(60), HUNG));
        // Load grace ahead.
        assert!(!process_hung(t0 + secs(10), false, t0 + secs(15), HUNG));
    }

    #[test]
    fn l146_pages_soon_after_a_restart_start_held() {
        let t0 = Instant::now();
        let r = t0 + secs(60);
        assert!(!held_after(None, Some(t0), false, r));
        assert!(held_after(Some(r), Some(t0), false, r + secs(5)));
        assert!(!held_after(Some(r), Some(t0), false, r + HOLD_AFTER));
    }

    #[test]
    fn l165_no_hold_for_the_sound_system() {
        let t0 = Instant::now();
        let r = t0 + secs(130);
        assert!(!held_after(Some(r), None, true, r + secs(5)), "first restart, server stalled");
        assert!(!held_after(Some(r), Some(t0), true, r + secs(5)), "a repeat while it stalls");
    }

    #[test]
    fn l163_a_first_restart_with_the_sound_system_fine_plays_on() {
        let t0 = Instant::now();
        let r = t0 + secs(700);
        assert!(!held_after(Some(r), None, false, r + secs(5)), "first restart");
        assert!(!held_after(Some(r), Some(t0), false, r + secs(5)), "the one before is old");
        assert!(held_after(Some(r), Some(r - secs(60)), false, r + secs(5)), "a repeat holds");
        assert!(!held_after(Some(r), Some(r - secs(60)), false, r + HOLD_AFTER), "not after HOLD_AFTER");
    }

    #[test]
    fn l148_restarts_slow_down_while_the_sound_system_stalls() {
        let t0 = Instant::now();
        assert!(may_restart(false, Some(t0), t0 + secs(1)));
        assert!(may_restart(true, None, t0));
        assert!(!may_restart(true, Some(t0), t0 + secs(119)));
        assert!(may_restart(true, Some(t0), t0 + STALL_RESTART_GAP));
    }

    #[test]
    fn l163_a_disk_bound_web_process_gets_until_disk_hung() {
        assert!(disk_wait(true, HUNG));
        assert!(disk_wait(true, DISK_HUNG - secs(1)));
        assert!(!disk_wait(true, DISK_HUNG));
        assert!(!disk_wait(false, HUNG));
    }

    /// V118-25 A page 5 s behind: every probe gives up after 2 s, its answer comes 3 s later. That was
    /// "no answer" for good, so 10 s later the web process was ended and the chat wiped.
    #[test]
    fn v118_25_a_page_that_answers_late_is_not_hung() {
        let t0 = Instant::now();
        let mut last = Some(t0);
        for tick in 1..60 {
            let now = t0 + secs(2 * tick);
            // Asked 5 s ago, answered now.
            let late = (tick > 2).then_some(now - secs(1));
            last = later(last, late);
            assert!(!process_hung(last.unwrap(), false, now, HUNG), "tick {tick}");
            assert!(tick <= 2 || answers_late(late, now));
        }
        // It stops for real: hung after HUNG, as before.
        let stop = last.unwrap();
        assert!(process_hung(later(last, Some(stop)).unwrap(), false, stop + HUNG, HUNG));
        assert!(!answers_late(Some(stop), stop + HUNG));
        // The grace after a load is ahead of any answer.
        assert_eq!(later(Some(t0 + secs(20)), Some(t0)), Some(t0 + secs(20)));
        assert_eq!(later(None, None), None);
    }

    #[test]
    fn v117_26_repeat_hangs_wait_longer_before_a_restart() {
        let t0 = Instant::now();
        // No restart yet, or the last one long ago: the usual wait.
        assert_eq!(hung_wait(0, None, t0), HUNG);
        assert_eq!(hung_wait(3, Some(t0), t0 + REPEAT_RESTART), HUNG);
        // The Mint loop: a restart every ~90 s.
        let mut streak = next_streak(0, None, t0);
        assert_eq!(streak, 1);
        assert_eq!(hung_wait(streak, Some(t0), t0 + secs(80)), REPEAT_HUNG);
        let t1 = t0 + secs(95);
        streak = next_streak(streak, Some(t0), t1);
        assert_eq!(streak, 2);
        assert_eq!(hung_wait(streak, Some(t1), t1 + secs(80)), LONG_HUNG);
        // A process that answers after 30 s is not hung under the longer wait.
        assert!(!process_hung(t1, false, t1 + secs(30), LONG_HUNG));
        assert!(process_hung(t1, false, t1 + LONG_HUNG, LONG_HUNG));
        // Quiet for 10 min: back to the start.
        let t2 = t1 + REPEAT_RESTART + secs(1);
        assert_eq!(next_streak(streak, Some(t1), t2), 1);
    }
}
