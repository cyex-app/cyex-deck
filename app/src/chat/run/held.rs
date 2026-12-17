//! V116-14 A held Ctrl+Enter: the chat box sends the same line again while the keys are down,
//! one at a time, each awaiting its turn with the pacer. Releasing Enter ends the hold here, so
//! a line still waiting for its turn is dropped instead of going out after the keys are up. A
//! refusal from Twitch (duplicate, slow mode, rate limit) in that chat ends it too.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use serde::Deserialize;

/// A send of a held Ctrl+Enter, as the chat box names it.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Held {
    pub id: u32,
    /// The keydown's own line: it starts the hold and always goes out.
    #[serde(default)]
    pub first: bool,
}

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

/// The keydown's line of hold `id` in `view` is on its way: the hold starts, counting refusals
/// from `refusals`. A hold already known (its end overtook this line) stays as it is.
pub fn begin(view: u32, id: u32, refusals: u32) {
    let mut m = holds();
    if m.get(&view).is_none_or(|h| h.id != id) {
        m.insert(view, Hold { id, on: true, refusals });
    }
}

/// A repeat of hold `id` in `view`; without a `begin` the first one starts it, with the room's refusal count now.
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

    /// The keydown's line sets the count, so Twitch refusing that very line stops the repeats.
    #[test]
    fn the_count_starts_at_the_keydown() {
        let v = V + 3;
        begin(v, 9, 2);
        assert_eq!(join(v, 9, 3), Some(2));
        assert!(!on(v, 9, 3));
        // An end that overtook the keydown's line isn't undone by it.
        end(v + 1, 4);
        begin(v + 1, 4, 0);
        assert_eq!(join(v + 1, 4, 0), None);
        forget(v);
        forget(v + 1);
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
