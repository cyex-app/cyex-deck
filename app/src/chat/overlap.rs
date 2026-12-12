//! V114-44 With a Mentions tab, a mention an open chat put in Mentions doesn't show again
//! where global mentions go (the Global mentions tab or its picked feed). Matched by message
//! id whichever path comes first: an open chat's line reaches Mentions before the global list
//! sees it, the firehose now and then beats it. A global row's own feeds stay as they are.

use std::collections::VecDeque;
use std::time::Instant;

use cyex_chat::mentions;
use cyex_settings::schema::{FeedKind, Tabs};

use super::mention::{known, remember};

/// Ids on each side, kept as long as the mention sound's dedupe keeps them.
#[derive(Default)]
pub(super) struct Overlap {
    /// Put in Mentions by an open chat.
    direct: VecDeque<(String, Instant)>,
    /// Shown where global mentions go.
    shown: VecDeque<(String, Instant)>,
}

impl Overlap {
    /// An open chat put `id` in Mentions. True when the global destination shows it already
    /// and should let it go.
    pub(super) fn direct(&mut self, id: &str, now: Instant) -> bool {
        remember(&mut self.direct, id, now);
        known(&mut self.shown, id, now)
    }

    /// The global destination would show `id`: false when Mentions has it, else it's noted.
    fn global(&mut self, id: &str, now: Instant) -> bool {
        if known(&mut self.direct, id, now) {
            return false;
        }
        remember(&mut self.shown, id, now);
        true
    }
}

/// Whether a tab shows the Mentions feed.
pub(super) fn mentions_tab(tabs: &Tabs) -> bool {
    tabs.tiles().any(|t| {
        t.feed_kind == FeedKind::Rules && t.feed.as_deref().is_some_and(|f| f.trim().eq_ignore_ascii_case(mentions::FEED))
    })
}

/// Whether `routes` has the Mentions feed.
pub(super) fn to_mentions(routes: &[String]) -> bool {
    routes.iter().any(|r| r.trim().eq_ignore_ascii_case(mentions::FEED))
}

/// Takes `dest` out of a global match's `routes` when Mentions has the message (`tab`: a
/// Mentions tab exists); true when it did. Otherwise a `dest` copy is noted.
pub(super) fn leave_out(
    routes: &mut Vec<String>,
    dest: Option<&str>,
    tab: bool,
    overlap: &mut Overlap,
    id: &str,
    now: Instant,
) -> bool {
    let Some(dest) = dest.map(str::trim) else { return false };
    let is_dest = |r: &String| r.trim().eq_ignore_ascii_case(dest);
    if !tab || !routes.iter().any(is_dest) || overlap.global(id, now) {
        return false;
    }
    routes.retain(|r| !is_dest(r));
    true
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use cyex_settings::schema::{Column, Tab, Tile};

    use super::*;

    const DEST: &str = "Global mentions";

    fn r(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    // V114-44 The open chat's copy came first: the global tab leaves it out, own feeds stay.
    #[test]
    fn direct_first_keeps_it_out_of_the_global_tab() {
        let (mut o, t) = (Overlap::default(), Instant::now());
        assert!(!o.direct("m1", t), "nothing shown yet");
        let mut routes = r(&[DEST, "Deck"]);
        assert!(leave_out(&mut routes, Some(DEST), true, &mut o, "m1", t + Duration::from_millis(5)));
        assert_eq!(routes, ["Deck"]);
        // Another message still goes.
        let mut routes = r(&[DEST]);
        assert!(!leave_out(&mut routes, Some(DEST), true, &mut o, "m2", t));
        assert_eq!(routes, [DEST]);
    }

    // V114-44 The firehose came first: its copy is shown, then taken out when Mentions gets it.
    #[test]
    fn global_first_is_taken_out_when_mentions_gets_it() {
        let (mut o, t) = (Overlap::default(), Instant::now());
        let mut routes = r(&[DEST]);
        assert!(!leave_out(&mut routes, Some(DEST), true, &mut o, "m1", t));
        assert_eq!(routes, [DEST]);
        assert!(o.direct("m1", t + Duration::from_millis(800)), "shown: take it out");
        assert!(!o.direct("m2", t + Duration::from_millis(800)));
    }

    // V114-44 No Mentions tab: global mentions go where they always went, and nothing is noted.
    #[test]
    fn without_a_mentions_tab_nothing_changes() {
        let (mut o, t) = (Overlap::default(), Instant::now());
        o.direct("m1", t);
        let mut routes = r(&[DEST, "Deck"]);
        assert!(!leave_out(&mut routes, Some(DEST), false, &mut o, "m1", t));
        assert_eq!(routes, [DEST, "Deck"]);
        assert!(!o.direct("m1", t), "not noted as shown");
        // No destination, or a row that only goes to its own feed: nothing to leave out.
        let mut routes = r(&["Deck"]);
        assert!(!leave_out(&mut routes, None, true, &mut o, "m1", t));
        assert!(!leave_out(&mut routes, Some(DEST), true, &mut o, "m1", t));
        assert_eq!(routes, ["Deck"]);
    }

    #[test]
    fn a_mentions_tab_is_a_rules_feed_named_mentions() {
        let feed = |name: &str, kind: FeedKind| Tile { feed: Some(name.into()), feed_kind: kind, ..Tile::default() };
        let tabs = |tile: Tile| Tabs {
            tabs: vec![Tab { columns: vec![Column { tiles: vec![tile], ..Column::default() }], ..Tab::default() }],
            ..Tabs::default()
        };
        assert!(mentions_tab(&tabs(feed(" mentions ", FeedKind::Rules))));
        assert!(!mentions_tab(&tabs(feed("Mentions", FeedKind::Live))));
        assert!(!mentions_tab(&tabs(feed("Deck", FeedKind::Rules))));
        assert!(!mentions_tab(&Tabs::default()));
        assert!(to_mentions(&r(&["Deck", "MENTIONS"])));
        assert!(!to_mentions(&r(&["Deck"])));
    }
}
