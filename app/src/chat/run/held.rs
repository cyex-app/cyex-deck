//! V116-14 A held Ctrl+Enter: the chat box sends the same line again while the keys are down,
//! one at a time, each awaiting its turn with the pacer. Releasing Enter ends the hold here, so
//! a line still waiting for its turn is dropped instead of going out after the keys are up. A
//! refusal from Twitch (duplicate, slow mode, rate limit) in that chat ends it too.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

/// The last hold of each chat view: its id (the box picks one per hold), whether it is still
/// on, and the room's refusal count when it began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hold {
    id: u32,
    on: bool,
    refusals: u32,
}

static HOLDS: LazyLock<Mutex<HashMap<u32, Hold>>> = LazyLock::new(Default::default);

fn holds() -> MutexGuard<'static, HashMap<u32, Hold>> {
    HOLDS.lock().unwrap_or_else(|p| p.into_inner())
}

/// A send of hold `id` in `view`; the first one starts it, with the room's refusal count now.
/// The count when the hold began, or `None` when it already ended (its end overtook this send),
/// so nothing goes out.
pub fn join(view: u32, id: u32, refusals: u32) -> Option<u32> {
    let mut m = holds();
    match m.get(&view) {
        Some(h) if h.id == id => h.on.then_some(h.refusals),
        _ => {
            m.insert(view, Hold { id, on: true, refusals });
            Some(refusals)
        }
    }
}

/// Enter came up (or the box lost the keys): hold `id` in `view` ends.
pub fn end(view: u32, id: u32) {
    let mut m = holds();
    match m.get_mut(&view) {
        Some(h) if h.id == id => h.on = false,
        // Ended before its first send arrived: that send finds it over.
        _ => {
            m.insert(view, Hold { id, on: false, refusals: 0 });
        }
    }
}

/// A chat view closed.
pub fn forget(view: u32) {
    holds().remove(&view);
}

/// Whether a send of hold `id` may still go out, with the room's refusal count now.
pub fn on(view: u32, id: u32, refusals: u32) -> bool {
    holds().get(&view).is_some_and(|h| h.id == id && h.on && h.refusals == refusals)
}

/// Whether hold `id` in `view` was ended by its keys (not by a refusal).
pub fn released(view: u32, id: u32) -> bool {
    holds().get(&view).is_some_and(|h| h.id == id && !h.on)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Views far from the app's own, so tests running at once don't meet.
    const V: u32 = 4_000_001;

    #[test]
    fn a_hold_runs_until_its_end() {
        assert_eq!(join(V, 7, 0), Some(0));
        // Later sends keep the count the hold began with.
        assert_eq!(join(V, 7, 2), Some(0));
        assert!(on(V, 7, 0));
        end(V, 7);
        assert!(!on(V, 7, 0));
        assert!(released(V, 7));
        // A send of it that arrives late stays home.
        assert_eq!(join(V, 7, 0), None);
        // The next hold starts fresh.
        assert_eq!(join(V, 8, 0), Some(0));
        assert!(on(V, 8, 0));
        forget(V);
    }

    #[test]
    fn an_end_before_the_first_send_wins() {
        let v = V + 1;
        end(v, 3);
        assert_eq!(join(v, 3, 0), None);
        forget(v);
    }

    #[test]
    fn a_refusal_ends_it() {
        let v = V + 2;
        assert_eq!(join(v, 1, 4), Some(4));
        assert!(on(v, 1, 4));
        assert!(!on(v, 1, 5));
        assert!(!released(v, 1));
        forget(v);
    }
}
