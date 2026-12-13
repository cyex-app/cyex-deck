//! V115-P1 What a tabs change touched, so its followers run only when their inputs did: a tab
//! switch, a volume or a divider dragged leaves the joined rooms, the live poll and the miner
//! alone.

use std::sync::Mutex;

use cyex_settings::Partition;
use cyex_settings::schema::Tabs;
use tauri::{AppHandle, Manager};

use crate::settings::Settings;

/// The tabs as the last change left them.
#[derive(Default)]
pub struct Last(Mutex<Option<Tabs>>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Delta {
    /// The shown tab.
    pub active: bool,
    /// Which channels sit in which tab, with which account, showing what: what the rooms,
    /// muted tabs, live poll and miner read.
    pub members: bool,
    /// Anything at all (order, names, groups, sizes, volumes).
    pub any: bool,
}

impl Delta {
    const ALL: Self = Self {
        active: true,
        members: true,
        any: true,
    };
}

/// (tab id, channel id, login, account, player, chat, chat kept, feed) of every tile.
type Member<'a> = (&'a str, &'a str, &'a str, Option<&'a str>, bool, bool, bool, Option<&'a str>);

/// Sorted, so moving tabs around changes nothing here.
fn members(t: &Tabs) -> Vec<Member<'_>> {
    let mut out: Vec<Member<'_>> = t
        .tabs
        .iter()
        .flat_map(|tab| {
            tab.tiles().map(move |x| {
                (
                    tab.id.as_str(),
                    x.channel.id.as_str(),
                    x.channel.login.as_str(),
                    x.account.as_deref(),
                    x.show.player,
                    x.show.chat,
                    x.chat_kept(),
                    x.feed.as_deref(),
                )
            })
        })
        .collect();
    out.sort_unstable();
    out
}

/// What differs between `old` (none before the first change) and `new`.
pub fn delta(old: Option<&Tabs>, new: &Tabs) -> Delta {
    let Some(old) = old else { return Delta::ALL };
    if old == new {
        return Delta {
            active: false,
            members: false,
            any: false,
        };
    }
    Delta {
        active: old.active != new.active,
        members: members(old) != members(new),
        any: true,
    }
}

pub fn init(app: &AppHandle) {
    let now: Tabs = app.state::<Settings>().read(Partition::Tabs);
    app.manage(Last(Mutex::new(Some(now))));
}

/// Compares the saved tabs with the last ones seen and keeps them. Read under the lock, so
/// changes are taken in the order they were saved.
pub fn take(app: &AppHandle) -> Delta {
    let Some(last) = app.try_state::<Last>() else {
        return Delta::ALL;
    };
    let mut last = last.0.lock().unwrap_or_else(|p| p.into_inner());
    let now: Tabs = app.state::<Settings>().read(Partition::Tabs);
    let d = delta(last.as_ref(), &now);
    *last = Some(now);
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyex_settings::schema::{Column, Tab, TabChannel, Tile, TileShow};

    fn tile(id: &str, login: &str) -> Tile {
        Tile {
            id: id.into(),
            channel: TabChannel {
                id: format!("u{login}"),
                login: login.into(),
                name: login.into(),
            },
            show: TileShow { player: true, chat: true },
            ..Tile::default()
        }
    }

    fn tab(id: &str, login: &str) -> Tab {
        Tab {
            id: id.into(),
            columns: vec![Column {
                size: 1.0,
                tiles: vec![tile(&format!("{id}-1"), login)],
            }],
            ..Tab::default()
        }
    }

    fn bar() -> Tabs {
        Tabs {
            tabs: vec![tab("a", "xqc"), tab("b", "jynxzi")],
            active: Some("a".into()),
            ..Tabs::default()
        }
    }

    const NONE: Delta = Delta {
        active: false,
        members: false,
        any: false,
    };

    #[test]
    fn a_tab_switch_touches_only_the_active_tab() {
        let old = bar();
        let mut new = old.clone();
        new.active = Some("b".into());
        assert_eq!(delta(Some(&old), &new), Delta { active: true, members: false, any: true });
        assert_eq!(delta(Some(&old), &old), NONE);
        assert_eq!(delta(None, &old), Delta::ALL);
    }

    #[test]
    fn order_sizes_and_sound_are_not_members() {
        let old = bar();
        let mut new = old.clone();
        new.tabs.reverse();
        new.tabs[0].alias = Some("main".into());
        let x = &mut new.tabs[1].columns[0].tiles[0];
        x.volume = 0.1;
        x.muted = true;
        x.ratio = 0.5;
        new.last_volume = 0.9;
        assert_eq!(delta(Some(&old), &new), Delta { active: false, members: false, any: true });
    }

    #[test]
    fn channels_accounts_and_chat_are_members() {
        let old = bar();
        let changes: [fn(&mut Tabs); 5] = [
            |t| t.tabs.push(tab("c", "ohnepixel")),
            |t| t.tabs[0].columns[0].tiles[0].account = Some("me".into()),
            |t| t.tabs[0].columns[0].tiles[0].show.chat = false,
            |t| t.tabs[1].columns[0].tiles[0].channel.login = "renamed".into(),
            // A tile sent to another tab.
            |t| {
                let x = t.tabs[1].columns.remove(0);
                t.tabs[0].columns.push(x);
            },
        ];
        for change in changes {
            let mut new = old.clone();
            change(&mut new);
            assert!(delta(Some(&old), &new).members, "{new:?}");
        }
    }
}
