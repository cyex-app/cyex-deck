//! V113-14 One stored Twitch session per account in the app: where each step's Twitch login
//! happens and what is kept after it. Pure, so every order is unit tested; the windows
//! (`sign_in`, `twitch`, `seventv`) ask here.
//!
//! The session is the account's Twitch pages profile (`twitch::profile_dir`). A step for an
//! account that's here runs in it; a login typed elsewhere in the app (a new account's private
//! sign-in window, 7TV's private window) is copied into it once the account is confirmed.
//! "Open in: Browser" sends Twitch's own sign-ins to the browser, which keeps its own login;
//! 7TV can't use that one (V108-7T), so it uses the app's session, or asks once and keeps it.

use crate::auth::open::Place;

/// A step that may need a Twitch login. `Extra` and `Pages` complete the table (and its
/// tests): the sign-in window asks as `SignIn` (same rule), the Twitch window is the profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub enum Step {
    /// "Sign in with Twitch" (Helix): add an account, or sign in again.
    SignIn,
    /// Extra Twitch features: the code on twitch.tv/activate.
    Extra,
    /// "Connect Twitch pages": always the account's window.
    Pages,
    /// 7TV's own sign-in window.
    SevenTv,
    /// V117-25 cyex cosmetics' Twitch check (an ID token): the same rule as 7TV's.
    Cyex,
}

/// Where the step's Twitch page opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runs {
    /// The user's browser, with its own login.
    Browser,
    /// A private, signed-out app window: nothing of it stays unless it's adopted.
    Private,
    /// The account's Twitch pages profile: its login is the session.
    Profile,
}

/// What happens to the window's Twitch login once the step went through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Nothing,
    /// Already in the profile: it counts as connected once `auth-token` is there.
    Confirm,
    /// Copied into the profile (twitch.tv cookies, V108-K1).
    Adopt,
}

/// `known`: the account is here, with a profile folder. `held`: its profile holds a Twitch
/// login (`auth-token`, checked, not the marker). A new account always starts signed out.
pub fn runs(step: Step, place: Place, known: bool, held: bool) -> Runs {
    match step {
        Step::SignIn | Step::Extra if place == Place::Browser => Runs::Browser,
        Step::SignIn | Step::Extra | Step::Pages => {
            if known {
                Runs::Profile
            } else {
                Runs::Private
            }
        }
        // V113-14 Whenever the profile holds a login, whatever "Open in" says (was: only when
        // the Twitch pages were marked connected).
        Step::SevenTv | Step::Cyex if known && held => Runs::Profile,
        Step::SevenTv | Step::Cyex => Runs::Private,
    }
}

pub fn keep(runs: Runs, step: Step) -> Keep {
    match (runs, step) {
        (Runs::Browser, _) => Keep::Nothing,
        // 7TV borrowed a login that was there already.
        (Runs::Profile, Step::SevenTv | Step::Cyex) => Keep::Nothing,
        (Runs::Profile, _) => Keep::Confirm,
        (Runs::Private, _) => Keep::Adopt,
    }
}

/// The step went through for another Twitch user than the account (a sign-in's other-user
/// error, 7TV's "other account"): a login in the profile is that user's, so it goes and the
/// next try starts signed out. Elsewhere nothing of it was kept.
pub fn clears_on_other_user(runs: Runs) -> bool {
    runs == Runs::Profile
}

/// Whether the user types a Twitch login in the app for this step (the browser's own login
/// doesn't count: it's the browser's). The tests count logins with it.
#[cfg(test)]
pub fn asks_login(runs: Runs, held: bool) -> bool {
    match runs {
        Runs::Browser => false,
        Runs::Private => true,
        Runs::Profile => !held,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// The app's view of the accounts: which are here and which profiles hold a login.
    #[derive(Default)]
    struct World {
        here: HashSet<&'static str>,
        held: HashSet<&'static str>,
        /// Logins typed in the app so far.
        logins: u32,
        /// Where each step ran, in order.
        trail: Vec<Runs>,
    }

    impl World {
        fn with(ids: &[&'static str]) -> Self {
            Self {
                here: ids.iter().copied().collect(),
                ..Self::default()
            }
        }

        /// Runs a step that goes through. A new account is here afterwards (its sign-in added it).
        fn step(&mut self, step: Step, place: Place, id: &'static str) -> Runs {
            let known = self.here.contains(id);
            let held = self.held.contains(id);
            let r = runs(step, place, known, held);
            if asks_login(r, held) {
                self.logins += 1;
            }
            match keep(r, step) {
                Keep::Nothing => {}
                Keep::Confirm | Keep::Adopt => {
                    self.held.insert(id);
                }
            }
            self.here.insert(id);
            self.trail.push(r);
            r
        }

        /// The step's login turned out to be another Twitch user's.
        fn other_user(&mut self, step: Step, place: Place, id: &'static str) {
            let r = runs(step, place, self.here.contains(id), self.held.contains(id));
            if asks_login(r, self.held.contains(id)) {
                self.logins += 1;
            }
            if clears_on_other_user(r) {
                self.held.remove(id);
            }
        }

        fn sign_out_pages(&mut self, id: &'static str) {
            self.held.remove(id);
        }

        fn remove(&mut self, id: &'static str) {
            self.held.remove(id);
            self.here.remove(id);
        }
    }

    use Place::{App, Browser};
    use Step::{Cyex, Extra, Pages, SevenTv, SignIn};

    #[test]
    fn v117_25_the_cyex_check_after_an_app_sign_in_asks_nothing() {
        let mut w = World::default();
        assert_eq!(w.step(SignIn, App, "1"), Runs::Private);
        // Expired cyex session later: hidden in the profile, no login typed.
        assert_eq!(w.step(Cyex, App, "1"), Runs::Profile);
        assert_eq!(w.logins, 1);
        // A code sign-in kept no login: the check asks once, then it's kept.
        let mut c = World::with(&["2"]);
        assert_eq!(c.step(Cyex, App, "2"), Runs::Private);
        assert_eq!(c.step(Cyex, App, "2"), Runs::Profile);
        assert_eq!(c.step(SevenTv, App, "2"), Runs::Profile);
        assert_eq!(c.logins, 1);
        // Another user's login in the profile goes.
        c.other_user(Cyex, App, "2");
        assert_eq!(c.step(Cyex, App, "2"), Runs::Private);
        // The browser sign-in's place doesn't matter for it.
        assert_eq!(runs(Cyex, Browser, true, true), Runs::Profile);
    }

    #[test]
    fn app_window_everything_in_order_is_one_login() {
        let mut w = World::with(&["1"]);
        for s in [SignIn, Extra, Pages, SevenTv] {
            w.step(s, App, "1");
        }
        assert_eq!(w.logins, 1);
        assert_eq!(w.trail, [Runs::Profile; 4]);
    }

    #[test]
    fn a_new_account_logs_in_once_then_reuses_it() {
        let mut w = World::default();
        assert_eq!(w.step(SignIn, App, "1"), Runs::Private);
        // Adopted once the id is known: every later step finds it.
        for s in [Extra, Pages, SevenTv] {
            assert_eq!(w.step(s, App, "1"), Runs::Profile);
        }
        assert_eq!(w.logins, 1);
    }

    #[test]
    fn seven_tv_first_is_kept_for_the_rest() {
        let mut w = World::with(&["1"]);
        assert_eq!(w.step(SevenTv, App, "1"), Runs::Private);
        assert_eq!(w.step(SignIn, App, "1"), Runs::Profile);
        assert_eq!(w.step(Extra, App, "1"), Runs::Profile);
        assert_eq!(w.step(Pages, App, "1"), Runs::Profile);
        assert_eq!(w.logins, 1);
    }

    #[test]
    fn pages_first_is_kept_for_the_rest() {
        let mut w = World::with(&["1"]);
        for s in [Pages, SevenTv, SignIn, Extra] {
            assert_eq!(w.step(s, App, "1"), Runs::Profile);
        }
        assert_eq!(w.logins, 1);
    }

    #[test]
    fn browser_mode_twitch_in_the_browser_and_7tv_asks_once() {
        let mut w = World::with(&["1"]);
        assert_eq!(w.step(SignIn, Browser, "1"), Runs::Browser);
        assert_eq!(w.step(Extra, Browser, "1"), Runs::Browser);
        assert_eq!(w.logins, 0, "the browser's own login");
        assert_eq!(w.step(SevenTv, Browser, "1"), Runs::Private);
        assert_eq!(w.logins, 1);
        // Kept: 7TV again and the Twitch pages don't ask.
        assert_eq!(w.step(SevenTv, Browser, "1"), Runs::Profile);
        assert_eq!(w.step(Pages, Browser, "1"), Runs::Profile);
        assert_eq!(w.logins, 1);
    }

    #[test]
    fn browser_mode_with_a_session_needs_no_login() {
        let mut w = World::with(&["1"]);
        w.step(Pages, Browser, "1");
        assert_eq!(w.logins, 1);
        assert_eq!(w.step(SevenTv, Browser, "1"), Runs::Profile);
        assert_eq!(w.logins, 1);
    }

    #[test]
    fn two_accounts_keep_two_sessions() {
        let mut w = World::with(&["1", "2"]);
        w.step(SignIn, App, "1");
        w.step(SignIn, App, "2");
        assert_eq!(w.logins, 2, "one each, never shared");
        for id in ["1", "2"] {
            assert_eq!(w.step(SevenTv, App, id), Runs::Profile);
            assert_eq!(w.step(Extra, App, id), Runs::Profile);
        }
        assert_eq!(w.logins, 2);
    }

    #[test]
    fn signing_out_or_removing_starts_over() {
        let mut w = World::with(&["1"]);
        w.step(SignIn, App, "1");
        w.sign_out_pages("1");
        // Still here: the profile again, signed out now.
        assert_eq!(w.step(Extra, App, "1"), Runs::Profile);
        assert_eq!(w.logins, 2);
        w.sign_out_pages("1");
        assert_eq!(w.step(SevenTv, App, "1"), Runs::Private);
        assert_eq!(w.logins, 3);
        w.remove("1");
        // Added again: a new account, signed out.
        assert_eq!(w.step(SignIn, App, "1"), Runs::Private);
        assert_eq!(w.logins, 4);
    }

    #[test]
    fn a_wrong_login_in_the_profile_is_not_reused() {
        let mut w = World::with(&["1"]);
        w.other_user(SignIn, App, "1");
        // Typed in the profile, but someone else's: the next step asks again.
        assert_eq!(w.step(SevenTv, App, "1"), Runs::Private);
        assert_eq!(w.logins, 2);
        // 7TV borrowing a login that turns out to be someone else's: gone too.
        let mut v = World::with(&["1"]);
        v.step(Pages, App, "1");
        v.other_user(SevenTv, App, "1");
        assert_eq!(v.step(SevenTv, App, "1"), Runs::Private);
        assert_eq!(v.logins, 2);
    }

    #[test]
    fn the_rules_one_by_one() {
        // A new account never gets a profile, not even for 7TV.
        assert_eq!(runs(SevenTv, App, false, true), Runs::Private);
        assert_eq!(runs(SignIn, App, false, false), Runs::Private);
        // The browser is only for Twitch's own sign-ins.
        assert_eq!(runs(Pages, Browser, true, false), Runs::Profile);
        assert_eq!(runs(SevenTv, Browser, true, true), Runs::Profile);
        assert_eq!(keep(Runs::Profile, SevenTv), Keep::Nothing);
        assert_eq!(keep(Runs::Profile, SignIn), Keep::Confirm);
        assert_eq!(keep(Runs::Private, SevenTv), Keep::Adopt);
        assert_eq!(keep(Runs::Browser, Extra), Keep::Nothing);
        assert!(clears_on_other_user(Runs::Profile));
        assert!(!clears_on_other_user(Runs::Private) && !clears_on_other_user(Runs::Browser));
        assert!(!asks_login(Runs::Profile, true));
        assert!(asks_login(Runs::Private, true));
    }
}
