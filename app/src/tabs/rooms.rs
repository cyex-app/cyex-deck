//! 1.10 Every tile that shows chat keeps its room joined, on screen or not. The miner's chats
//! (08) are only sat in (V118-21 `chat::sit_in`). Both count toward the account's 100. V102-26 Tiles
//! that show only the stream join nothing; their role comes from Twitch's answer instead.
//! V113-35 A chat folded away with Hide chat stays joined, so Show chat needs no rejoin.

use cyex_settings::Partition;
use cyex_settings::schema::Tabs;
use tauri::{AppHandle, Manager};

use crate::settings::Settings;

pub fn sync(app: &AppHandle) {
    // V108-N21 Held back until the user has picked which tabs come back.
    if super::resume::awaiting(app) {
        return;
    }
    let tabs: Tabs = app.state::<Settings>().read(Partition::Tabs);
    crate::chat::hold(app, &held(&tabs));
    // V118-21 After the tabs' rooms: a chat in both is the tab's.
    crate::chat::sit_in(app, &crate::miner::chat_rooms(app));

    let accounts = crate::auth::accounts(app);
    let stream_only = tabs
        .tiles()
        .filter(|t| t.show.player && !t.show.chat && !t.chat_kept() && !t.channel.login.is_empty() && !t.channel.id.is_empty())
        .filter_map(|t| {
            let account = t.account.as_deref().filter(|a| accounts.get(a).is_some())?;
            Some((account.to_owned(), t.channel.login.clone(), t.channel.id.clone()))
        })
        .collect();
    crate::chat::roles::watch(app, stream_only);
    // V117-03 Shared chat follows the tabs' chats only.
    crate::chat::shared::on_tabs(app);
}

/// V117-03 The channels whose chat a tab keeps joined (the miner's own chats left out), lower case.
pub fn chat_logins(app: &AppHandle) -> std::collections::HashSet<String> {
    let tabs: Tabs = app.state::<Settings>().read(Partition::Tabs);
    held(&tabs).into_iter().map(|(_, l)| l.to_ascii_lowercase()).collect()
}

/// The rooms the tabs keep joined: every tile showing its chat, and every chat folded away (V113-35).
fn held(tabs: &Tabs) -> Vec<(Option<String>, String)> {
    tabs.tiles()
        .filter(|t| (t.show.chat || t.chat_kept()) && !t.channel.login.is_empty())
        .map(|t| (t.account.clone(), t.channel.login.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::held;
    use cyex_settings::schema::{Column, Tab, TabChannel, Tabs, Tile, TileShow};

    fn tile(login: &str, player: bool, chat: bool, folded: bool) -> Tile {
        Tile {
            id: login.into(),
            channel: TabChannel {
                id: format!("u{login}"),
                login: login.into(),
                name: login.into(),
            },
            show: TileShow { player, chat },
            chat_folded: folded,
            ..Tile::default()
        }
    }

    fn tabs(tiles: Vec<Tile>) -> Tabs {
        Tabs {
            tabs: vec![Tab {
                id: "t".into(),
                columns: vec![Column {
                    size: 1.0,
                    tiles,
                }],
                ..Tab::default()
            }],
            ..Tabs::default()
        }
    }

    fn logins(t: &Tabs) -> Vec<String> {
        held(t).into_iter().map(|(_, l)| l).collect()
    }

    #[test]
    fn a_folded_chat_stays_joined() {
        // Shown, then collapsed with Hide chat: the same room either way, so no part and no rejoin.
        assert_eq!(logins(&tabs(vec![tile("a", true, true, false)])), ["a"]);
        assert_eq!(logins(&tabs(vec![tile("a", true, false, true)])), ["a"]);
    }

    #[test]
    fn stream_only_tiles_join_nothing() {
        // Made stream-only (dialog, Stream Together): no room (V102-26).
        assert!(logins(&tabs(vec![tile("b", true, false, false)])).is_empty());
        // A stale fold on a chat-only tile is just the chat.
        assert_eq!(logins(&tabs(vec![tile("c", false, true, true)])), ["c"]);
    }
}
