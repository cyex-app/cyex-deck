//! V118-29 A safety net for hangs without a known cause (Linux, NVIDIA's own driver only): after the
//! watchdog had to end a page that never answered, the NEXT start of the app goes without WebKit's
//! DMABUF renderer. The app never restarts itself for it. A second hang with it on means it doesn't
//! help: off again, and not tried again. The note is only good for one app and driver version, so an
//! update of either starts over. Whether it helps is unproven. The rules are here, the files in `linux.rs`.

/// What this machine runs; the note counts only for exactly this.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct On {
    pub app: String,
    pub driver: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    /// A page hung: go without the renderer from the next start on.
    Try,
    /// It hung without the renderer as well: never mind.
    NoHelp,
}

/// The note's text: state, app version, driver version, one per line.
pub(super) fn write(state: State, on: &On) -> String {
    let word = if state == State::Try { "try" } else { "no help" };
    format!("{word}\n{}\n{}\n", on.app, on.driver)
}

/// The state the note holds for this app and driver. Another version, or a broken note: none.
pub(super) fn read(note: &str, on: &On) -> Option<State> {
    let mut l = note.lines();
    let state = match l.next()? {
        "try" => State::Try,
        "no help" => State::NoHelp,
        _ => return None,
    };
    (l.next()? == on.app && l.next()? == on.driver).then_some(state)
}

/// Whether a start goes without the renderer because of the note. `chosen`: the user set the switch,
/// or another rule of ours turns the renderer off already.
pub(super) fn applies(state: Option<State>, chosen: bool) -> bool {
    state == Some(State::Try) && !chosen
}

/// What to note after a real hang, or `None` to leave the note. `by_note`: this run is without the
/// renderer because of the note; `off`: it is without it for whatever reason.
pub(super) fn after_hang(state: Option<State>, by_note: bool, off: bool) -> Option<State> {
    match state {
        Some(State::Try) if by_note => Some(State::NoHelp),
        // Hangs again before the next start, or was given up: nothing new.
        Some(_) => None,
        // Without the renderer already (the user, X11, the green picture): nothing to try.
        None if off => None,
        None => Some(State::Try),
    }
}

/// The line for `--diagnose`, the debug report and the start log; `None` when there is nothing to say.
pub(super) fn line(state: Option<State>, by_note: bool) -> Option<&'static str> {
    match state {
        Some(State::Try) if by_note => {
            Some("after a hang: web view without DMA-BUF renderer, until an update of the app or the driver (to undo, start with WEBKIT_DISABLE_DMABUF_RENDERER=0)")
        }
        Some(State::Try) => Some("after a hang: the next start goes without the DMA-BUF renderer, unless that is chosen already"),
        Some(State::NoHelp) => Some("after a hang: going without the DMA-BUF renderer didn't help, so it is not used"),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(app: &str, driver: &str) -> On {
        On { app: app.into(), driver: driver.into() }
    }

    #[test]
    fn v118_29_a_hang_changes_the_next_start_and_a_second_one_ends_it() {
        let here = on("0.1.17", "580.196.07");
        // The first hang: noted, this run goes on as it is.
        let s = after_hang(None, false, false);
        assert_eq!(s, Some(State::Try));
        // More hangs in the same run change nothing.
        assert_eq!(after_hang(s, false, false), None);
        let s = read(&write(s.unwrap(), &here), &here);
        assert!(applies(s, false));
        // A hang without the renderer: off again, for good on this version.
        let s = after_hang(s, true, true);
        assert_eq!(s, Some(State::NoHelp));
        let s = read(&write(s.unwrap(), &here), &here);
        assert!(!applies(s, false));
        assert_eq!(after_hang(s, false, false), None);
    }

    #[test]
    fn v118_29_an_update_of_the_app_or_the_driver_starts_over() {
        let old = on("0.1.17", "580.196.07");
        for state in [State::Try, State::NoHelp] {
            let note = write(state, &old);
            assert_eq!(read(&note, &old), Some(state));
            assert_eq!(read(&note, &on("0.1.18", "580.196.07")), None);
            assert_eq!(read(&note, &on("0.1.17", "590.10")), None);
        }
        for broken in ["", "try", "try\n0.1.17", "maybe\n0.1.17\n580.196.07"] {
            assert_eq!(read(broken, &old), None, "{broken}");
        }
    }

    #[test]
    fn v118_29_the_users_choice_and_our_other_rules_come_first() {
        assert!(!applies(Some(State::Try), true));
        assert!(!applies(None, false));
        // Hung without the renderer for another reason: the note would try nothing new.
        assert_eq!(after_hang(None, false, true), None);
        // The user turned it back on (`=0`) and it hangs: the note stays, it was never tried.
        assert_eq!(after_hang(Some(State::Try), false, false), None);
    }

    #[test]
    fn v118_29_the_log_says_that_it_is_on_and_why() {
        assert!(line(Some(State::Try), true).unwrap().starts_with("after a hang: web view without"));
        assert!(line(Some(State::Try), false).unwrap().contains("next start"));
        assert!(line(Some(State::NoHelp), false).unwrap().contains("didn't help"));
        assert_eq!(line(None, false), None);
    }
}
