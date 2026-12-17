//! V116-11 Whether a channel is open somewhere in the app: a tab's chat (shown, folded away
//! or asleep: the tab list says so, not what is mounted), or a chat view in any window (a
//! `#channel` window, a pop-out). A global mention from such a channel belongs to that chat
//! and its tab, not to the Global mentions list. Rooms only the miner sits in don't count.

use cyex_settings::Partition;
use cyex_settings::schema::{TabChannel, Tabs};
use tauri::{AppHandle, Manager};

use super::Chat;
use crate::settings::Settings;

/// `id`: the channel's user id when the line has it (`room-id`); `login` otherwise, and for
/// views, which go by login.
pub fn open(app: &AppHandle, id: Option<&str>, login: &str) -> bool {
    // V108-N21 Tabs waiting for "Reopen your tabs?" aren't open yet: their chats are off.
    if !crate::tabs::resume_pending(app) && in_tabs(&app.state::<Settings>().read(Partition::Tabs), id, login) {
        return true;
    }
    app.try_state::<Chat>()
        .is_some_and(|c| c.lock().views.values().any(|((_, l), _)| l.eq_ignore_ascii_case(login)))
}

/// A tab has this channel's chat, shown or folded away (stream-only tiles have none).
fn in_tabs(tabs: &Tabs, id: Option<&str>, login: &str) -> bool {
    tabs.tiles()
        .filter(|t| t.feed.is_none() && (t.show.chat || t.chat_kept()))
        .any(|t| same(&t.channel, id, login))
}

/// By id when both sides have one (a renamed channel keeps its id), else by login.
fn same(c: &TabChannel, id: Option<&str>, login: &str) -> bool {
    match id.filter(|i| !i.is_empty()) {
        Some(id) if !c.id.is_empty() => c.id == id,
        _ => !c.login.is_empty() && c.login.eq_ignore_ascii_case(login),
    }
}

#[cfg(test)]
mod tests {
    use cyex_settings::schema::{Column, Tab, Tile, TileShow};

    use super::*;

    fn tile(id: &str, login: &str, player: bool, chat: bool) -> Tile {
        Tile {
            channel: TabChannel { id: id.into(), login: login.into(), name: login.into() },
            show: TileShow { player, chat },
            ..Tile::default()
        }
    }

    fn tabs(tiles: Vec<Tile>) -> Tabs {
        // Each tile in a tab of its own, the last one in a group: where it sits doesn't matter.
        let n = tiles.len();
        Tabs {
            tabs: tiles
                .into_iter()
                .enumerate()
                .map(|(i, t)| Tab {
                    id: format!("t{i}"),
                    group: (i + 1 == n).then(|| "g".into()),
                    columns: vec![Column { tiles: vec![t], ..Column::default() }],
                    ..Tab::default()
                })
                .collect(),
            ..Tabs::default()
        }
    }

    // V116-11 The owner's case: satxris is a tab among others (Mentions, @ME feed tabs).
    #[test]
    fn v116_11_a_tabbed_channel_is_open_by_id_or_login() {
        let mut mentions = Tile { feed: Some("Mentions".into()), ..Tile::default() };
        mentions.channel.login = "satxris".into(); // a stray login on a feed tile isn't a chat
        let t = tabs(vec![mentions, tile("1", "xqc", true, true), tile("42", "satxris", true, true)]);
        assert!(in_tabs(&t, Some("42"), "satxris"));
        assert!(in_tabs(&t, None, "SatXris"), "no room-id: by login, any case");
        assert!(in_tabs(&t, Some("42"), "satxris_new"), "renamed: the id still matches");
        assert!(!in_tabs(&t, Some("43"), "satxris"), "same login, other id: someone else now");
        assert!(!in_tabs(&t, Some("7"), "other"));
        // A tile saved before its id was known goes by login.
        assert!(in_tabs(&tabs(vec![tile("", "satxris", false, true)]), Some("42"), "satxris"));
    }

    // V116-11 A folded chat is still the tab's chat; a stream-only tile has none, and a feed tab
    // isn't a channel.
    #[test]
    fn v116_11_only_tiles_with_a_chat_count() {
        let mut folded = tile("42", "satxris", true, false);
        folded.chat_folded = true;
        assert!(in_tabs(&tabs(vec![folded]), Some("42"), "satxris"));
        assert!(!in_tabs(&tabs(vec![tile("42", "satxris", true, false)]), Some("42"), "satxris"));
        assert!(!in_tabs(&Tabs::default(), Some("42"), "satxris"));
    }

    // V116-13 A word only the Global mentions list has, in a channel open here: the tab lights up
    // as for a mention, in the row's colour, and counts it once. Not open: a plain message.
    #[test]
    fn v116_13_an_open_chat_counts_a_global_word_as_its_mention() {
        use std::sync::Arc;

        use cyex_chat::build::Me;
        use cyex_chat::irc::Line;
        use cyex_chat::rules::Rules;
        use cyex_chat::tokenize::NoEmotes;
        use cyex_settings::schema::{Alert, Highlights, PhraseRule};

        use crate::chat::unread::{News, Unread, news};

        let h = Highlights {
            global: true,
            global_list: vec![PhraseRule {
                pattern: "cyex".into(),
                alert: Alert { color: "#aa0000".into(), show: true, ..Alert::default() },
                ..PhraseRule::default()
            }],
            ..Highlights::default()
        };
        let raw = "@id=m1;user-id=7;room-id=42;tmi-sent-ts=1000 :u7!u@u PRIVMSG #satxris :I just have cyex";
        let news_of = |home: bool| {
            let mut r = cyex_chat::Room::new("satxris", Some(Me::new("1", "me", "Me")));
            r.set_rules(Arc::new(Rules::new(&h)));
            r.set_home(home);
            news(&r.handle_line(&Line::parse(raw).unwrap(), 1_000, &NoEmotes))
        };
        assert_eq!(news_of(true), News { level: Unread::Mention, mentions: 1, color: Some(0xaa0000) });
        assert_eq!(news_of(false), News { level: Unread::Message, mentions: 0, color: None });
    }
}
