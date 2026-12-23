//! V117-04 A ping (sound, flash, pop-up) only for a line the user can find: its chat is open
//! (a tab or a chat window), or it lands in a feed that shows somewhere (a feed tab, the Global
//! mentions tab, a pop-out). V118-07 That second half is for Global mentions rows, which ask for
//! every channel. A chat's own rules ping only where the chat is open ([`chat`]): with a Mentions
//! tab, every room only the miner sits in used to ping for the user's words and regexes.

use cyex_settings::Partition;
use cyex_settings::schema::{FeedKind, Highlights, Tabs};
use tauri::{AppHandle, Manager};

use crate::settings::Settings;

/// V118-07 Whether the chat rules' match in `channel` may ping: only a chat the user has open.
/// A room joined for the miner alone keeps its lines in the feeds, silently.
pub fn chat(app: &AppHandle, channel: &str) -> bool {
    super::tabbed::open(app, None, channel)
}

/// Whether a Global mentions line of `channel` (`room_id` when known) that goes to `routes` can be seen.
pub fn visible(app: &AppHandle, channel: &str, room_id: Option<&str>, routes: &[String]) -> bool {
    if super::tabbed::open(app, room_id, channel) {
        return true;
    }
    if routes.is_empty() {
        return false;
    }
    let settings = app.state::<Settings>();
    let tabs: Tabs = settings.read(Partition::Tabs);
    let global_tab = settings.read::<Highlights>(Partition::Highlights).global_tab;
    seen(false, routes, |r| feed_shown(&tabs, global_tab, r) || super::feeds::viewed(app, r))
}

/// Open in the app, or in a feed that `shown` says shows.
fn seen(open: bool, routes: &[String], shown: impl Fn(&str) -> bool) -> bool {
    open || routes.iter().any(|r| shown(r))
}

/// A feed with a tab: a feed tile, or Global mentions' own tab in the title bar.
fn feed_shown(tabs: &Tabs, global_tab: bool, route: &str) -> bool {
    let route = route.trim();
    let same = |f: &str| f.trim().eq_ignore_ascii_case(route);
    (global_tab && same(super::global::TAB_FEED))
        || tabs.tiles().any(|t| t.feed_kind == FeedKind::Rules && t.feed.as_deref().is_some_and(same))
}

#[cfg(test)]
mod tests {
    use cyex_settings::schema::{Column, Tab, Tile};

    use super::*;

    fn with_feeds(feeds: &[&str]) -> Tabs {
        let tiles = feeds.iter().map(|f| Tile { feed: Some((*f).into()), ..Tile::default() }).collect();
        Tabs { tabs: vec![Tab { id: "t".into(), columns: vec![Column { tiles, ..Column::default() }], ..Tab::default() }], ..Tabs::default() }
    }

    /// The Linux report: no Mentions tab, Global mentions on. A miner room's "your name" line
    /// went only to Mentions and still played the sound.
    #[test]
    fn v117_04_a_line_only_in_a_feed_without_a_tab_is_not_visible() {
        let none = with_feeds(&[]);
        assert!(!feed_shown(&none, true, "Mentions"), "no Mentions tab");
        assert!(feed_shown(&none, true, " global mentions "), "the title bar tab");
        assert!(!feed_shown(&none, false, "Global mentions"), "that tab turned off");
        let tabs = with_feeds(&["Mentions", "Deck"]);
        assert!(feed_shown(&tabs, false, "mentions"));
        assert!(feed_shown(&tabs, false, "Deck "));
        assert!(!feed_shown(&tabs, false, "Pings"));
    }

    /// The same line, room path: open chat yes; miner room into Mentions without a tab no;
    /// into Global mentions or a feed tab yes.
    #[test]
    fn v117_04_a_ping_needs_an_open_chat_or_a_shown_feed() {
        let r = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        let none = with_feeds(&[]);
        fn shown(t: &Tabs, g: bool) -> impl Fn(&str) -> bool + '_ {
            move |f| feed_shown(t, g, f)
        }
        assert!(seen(true, &[], shown(&none, true)), "its chat is open");
        assert!(!seen(false, &r(&["Mentions"]), shown(&none, true)), "miner room, no Mentions tab");
        assert!(!seen(false, &[], shown(&none, true)), "a sound-only rule in a miner room");
        assert!(seen(false, &r(&["Mentions", "Global mentions"]), shown(&none, true)));
        let deck = with_feeds(&["Deck"]);
        assert!(seen(false, &r(&["Deck"]), shown(&deck, false)));
    }

    #[test]
    fn v117_04_only_rule_feeds_count() {
        let mut tabs = with_feeds(&["Mentions"]);
        tabs.tabs[0].columns[0].tiles[0].feed_kind = FeedKind::Whispers;
        assert!(!feed_shown(&tabs, false, "Mentions"));
    }
}
