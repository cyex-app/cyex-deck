//! V119-26 A shown check window without a page: loaded again once, then given up. Times are since
//! the window opened. A page that did come up is never touched again (the user may be typing).

use std::time::Duration;

/// How long a page may take to come up, each time.
const PAGE_WITHIN: Duration = Duration::from_secs(10);

/// `true` when nothing can be seen on the page.
pub(super) const EMPTY_JS: &str = "(() => { if (location.protocol === 'chrome-error:') return true; \
const b = document.body; if (!b) return true; if ((b.innerText || '').trim()) return false; \
return ![...b.querySelectorAll('input, button, img, svg, canvas, iframe')].some((e) => { \
const r = e.getBoundingClientRect(); return r.width > 8 && r.height > 8; }); })()";

/// Whether the page is there. What can be seen on it counts, also while a picture still loads (the
/// login form is up long before `Finished`); a page that can't say counts once it finished.
pub(super) fn is_there(empty: Option<&str>, finished: bool) -> bool {
    match empty.map(str::trim) {
        Some("true") => false,
        Some("false") => true,
        _ => finished,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Next {
    /// The page is there.
    Stay,
    /// Load it once more.
    Again,
    End,
}

#[derive(Debug, Default)]
pub(super) struct Watch {
    /// When the current load began.
    since: Duration,
    again: bool,
    there: bool,
}

impl Watch {
    /// No page was seen yet.
    pub(super) fn waits(&self) -> bool {
        !self.there
    }

    /// Time to look whether the page is there.
    pub(super) fn due(&self, t: Duration) -> bool {
        !self.there && t >= self.since + PAGE_WITHIN
    }

    pub(super) fn step(&mut self, there: bool, t: Duration) -> Next {
        if there {
            self.there = true;
            return Next::Stay;
        }
        if self.again {
            return Next::End;
        }
        self.again = true;
        self.since = t;
        Next::Again
    }
}

/// How long a page may take to go on by itself after the login.
const GOES_ON: Duration = Duration::from_secs(6);
/// The same once Twitch was asked again.
const GOES_ON_AGAIN: Duration = Duration::from_secs(12);

/// V119-26 After the login Twitch's page should go on to the answer by itself. When it stays
/// ("kept loading"), Twitch is asked once more, now signed in; then the pop-up says it's stuck.
#[derive(Debug, Default)]
pub(super) struct AfterLogin {
    since: Option<Duration>,
    again: bool,
    told: bool,
}

impl AfterLogin {
    /// `held`: the window holds a login. `asks`: Twitch's own consent page is up and waits for the
    /// user. `refused`: Twitch just wanted a page that doesn't open here.
    pub(super) fn step(&mut self, held: bool, asks: bool, refused: bool, t: Duration) -> Next {
        if !held || asks {
            self.since = None;
            return Next::Stay;
        }
        let since = *self.since.get_or_insert(t);
        let limit = if self.again { GOES_ON_AGAIN } else { GOES_ON };
        if self.told || !(refused || t >= since + limit) {
            return Next::Stay;
        }
        self.since = Some(t);
        if self.again {
            self.told = true;
            return Next::End;
        }
        self.again = true;
        Next::Again
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    #[test]
    fn v119_26_no_page_loads_again_once_then_ends() {
        let mut w = Watch::default();
        assert!(!w.due(Duration::from_millis(9_900)));
        assert!(w.due(S(10)));
        assert_eq!(w.step(false, S(10)), Next::Again);
        assert!(!w.due(S(19)));
        assert!(w.due(S(20)));
        assert_eq!(w.step(false, S(20)), Next::End);
    }

    #[test]
    fn v119_26_a_login_that_goes_nowhere_asks_again_then_says_so() {
        let mut a = AfterLogin::default();
        assert_eq!(a.step(false, false, false, S(100)), Next::Stay, "still typing");
        assert_eq!(a.step(true, false, false, S(101)), Next::Stay);
        assert_eq!(a.step(true, false, false, S(106)), Next::Stay);
        assert_eq!(a.step(true, false, false, S(107)), Next::Again);
        assert_eq!(a.step(true, false, false, S(118)), Next::Stay);
        assert_eq!(a.step(true, false, false, S(119)), Next::End);
        assert_eq!(a.step(true, false, false, S(200)), Next::Stay, "said once");
        // A page refused after the login: at once, both times.
        let mut a = AfterLogin::default();
        assert_eq!(a.step(true, false, true, S(50)), Next::Again);
        assert_eq!(a.step(true, false, true, S(51)), Next::End);
        // Twitch's consent page waits for the user, however long.
        let mut a = AfterLogin::default();
        assert_eq!(a.step(true, true, false, S(50)), Next::Stay);
        assert_eq!(a.step(true, true, false, S(250)), Next::Stay);
        assert_eq!(a.step(true, false, false, S(251)), Next::Stay, "counted from there");
    }

    #[test]
    fn v119_26_a_login_form_counts_while_a_picture_still_loads() {
        assert!(is_there(Some("false"), false), "something to see, not finished");
        assert!(!is_there(Some("true"), true), "finished with nothing on it");
        assert!(is_there(None, true) && !is_there(None, false), "no answer: whether it finished");
        let mut w = Watch::default();
        assert_eq!(w.step(is_there(Some("false"), false), S(10)), Next::Stay);
        assert!(!w.due(S(299)), "never loaded again under someone typing");
    }

    #[test]
    fn v119_26_a_page_that_came_up_is_left_alone() {
        let mut w = Watch::default();
        assert_eq!(w.step(true, S(10)), Next::Stay);
        assert!(!w.due(S(299)), "the user may be typing");
        // Up on the second try.
        let mut w = Watch::default();
        assert_eq!(w.step(false, S(12)), Next::Again);
        assert!(!w.due(S(21)), "10 s from the second load");
        assert_eq!(w.step(true, S(22)), Next::Stay);
        assert!(!w.due(S(200)));
    }
}
