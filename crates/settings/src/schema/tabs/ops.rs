//! Every change to the tab list (1.16-1.18, 1.22, U3, U5). Windows send a [`TabOp`];
//! the result is saved and sent to every window.

use std::fmt;

use serde::Deserialize;
use ts_rs::TS;

use super::order::neighbor;
use super::{ChatPosition, Column, FeedKind, GroupColor, PanelNode, Schema, Tab, TabChannel, TabLook, TabGroup, Tabs, Tile, TileShow, tree};

#[derive(Clone, Debug, Deserialize, TS)]
#[serde(tag = "op", rename_all = "camelCase")]
#[ts(export)]
pub enum TabOp {
    /// A new tab, or a new column in the tab `into` (U3). Shows it.
    Add {
        channel: TabChannel,
        show: TileShow,
        account: Option<String>,
        alias: Option<String>,
        into: Option<String>,
    },
    /// V110-F74 A new tab that is not shown: the active tab and `last_show` stay as they are
    /// (a raid's pop-out tab, which a pop-out window takes right away).
    AddQuiet {
        channel: TabChannel,
        show: TileShow,
        account: Option<String>,
    },
    /// H3 Several channels side by side in one new tab, as a grid. Only the first plays
    /// sound. Shows it. New single tabs keep starting from `last_show`.
    AddMany {
        channels: Vec<TabChannel>,
        show: TileShow,
        account: Option<String>,
    },
    /// V113-15 Stream Together: several channels into the open tab `tab`, the grid filled the
    /// way `AddMany` lays one out (new columns up to its width, then the shortest columns).
    /// Channels already in the tab are skipped; they come in muted. The active tab and
    /// `last_show` stay.
    AddInto {
        tab: String,
        channels: Vec<TabChannel>,
        show: TileShow,
        account: Option<String>,
    },
    /// 1.18 Another channel, stream/chat choice or account for a tile.
    Edit {
        tile: String,
        channel: TabChannel,
        show: TileShow,
        account: Option<String>,
    },
    /// V101-20 Stream only, chat only or both, from the tab menu. Unlike `Edit`, new tabs
    /// keep starting from `last_show`.
    Show { tile: String, show: TileShow },
    /// 1.22 `None` goes back to the channel names.
    Rename { tab: String, alias: Option<String> },
    Activate { tab: Option<String> },
    /// V114-31 Pin or unpin tabs. A newly pinned tab goes behind the tabs pinned before it.
    Pin { tabs: Vec<String>, pinned: bool },
    /// V114-32 The tabs' own colour. `None` follows the group.
    Colour { tabs: Vec<String>, color: Option<GroupColor> },
    /// V119-13 Every bar of the tab folded away, or all back.
    FoldBars { tab: String, folded: bool },
    /// V108-N19 The tab's chat text and emote size. `None` follows Settings.
    Look { tab: String, look: TabLook },
    /// U5 One tab or several.
    Close { tabs: Vec<String> },
    /// Closing the last tile closes its tab.
    CloseTile { tile: String },
    /// Puts `tab` before `before` (last if `None`), in `group`.
    Move {
        tab: String,
        before: Option<String>,
        group: Option<String>,
    },
    /// V115-P1 The bar in this order, as one edit (Sort tabs and its Undo): the same result as
    /// moving the tabs one at a time, each staying in its group. Ids of closed tabs are skipped,
    /// tabs not listed go behind in the order they have.
    Order { ids: Vec<String> },
    /// U3 Next to `target` on the side `zone`. The middle swaps the two.
    /// V119-14 A side splits only the target's own room, whatever stands above or below it.
    MoveTile { tile: String, target: String, zone: Zone },
    /// V119-14 Along a whole side of `tab`: full height or full width.
    MoveToSide { tile: String, tab: String, zone: Zone },
    /// U3 Into its own tab, before `before` (last if `None`).
    Detach { tile: String, before: Option<String> },
    /// U3 Into another tab, as its last column.
    SendTile { tile: String, tab: String },
    /// U3 Sizes after dragging a divider. Ignored if the layout changed meanwhile.
    Resize {
        tab: String,
        columns: Vec<f32>,
        rows: Vec<Vec<f32>>,
    },
    /// V119-14 The same for a tab whose tiles stand in a tree: the whole tree with its new sizes.
    /// Ignored if its tiles aren't exactly the tab's.
    ResizeTree { tab: String, tree: PanelNode },
    /// V118-84 A ready-made layout: the tab's tiles in these columns, rows even. Ignored if the
    /// tiles aren't exactly the tab's (one was closed or added meanwhile).
    Arrange { tab: String, columns: Vec<ArrangedColumn> },
    /// F4 A new tab showing a feed. Shows it.
    AddFeed {
        name: String,
        /// V106-07 `None` is a rules feed (Mentions, Custom feed).
        #[serde(default)]
        #[ts(optional)]
        kind: Option<FeedKind>,
    },
    /// F3 The filters a tile's chat shows messages through.
    Filters { tile: String, filters: Vec<String> },
    /// 3.11 Chat's share of the tile.
    Ratio { tile: String, ratio: f32 },
    /// V102-23 Where a tile's chat sits next to its stream. `None` follows Settings (2.1),
    /// which this never changes.
    ChatSide { tile: String, side: Option<ChatPosition> },
    /// V102-26 The mod view's share of a tile's stream area, its divider dragged. `None`
    /// goes back to the default.
    ModviewShare { tile: String, share: Option<f32> },
    /// V103-05 A tile's panels as arranged by hand. `None` goes back to the default.
    Layout { tile: String, layout: Option<PanelNode> },
    /// V102-23 Every chat in the tab back where Settings puts it, V102-26 every mod view
    /// divider back to its default, V103-05 every hand-made arrangement gone.
    ResetLayout { tab: String },
    /// The tile's player volume; V105-10 with the boost.
    Sound { tile: String, volume: f32, muted: bool, boost: bool },
    // captions-ui
    Captions { tile: String, enabled: bool, look: Option<crate::schema::CaptionLook> },
    /// U5 `None` takes the tabs out of their group.
    Group { tabs: Vec<String>, group: Option<String> },
    NewGroup {
        tabs: Vec<String>,
        name: String,
        color: GroupColor,
    },
    EditGroup {
        group: String,
        name: Option<String>,
        color: Option<GroupColor>,
        collapsed: Option<bool>,
    },
    /// Keeps the tabs, drops the group.
    Ungroup { group: String },
}

/// V118-84 A column of a ready-made layout: its width share and its tiles, top to bottom.
#[derive(Clone, Debug, Deserialize, TS)]
#[ts(export)]
pub struct ArrangedColumn {
    pub size: f32,
    pub tiles: Vec<String>,
}

/// U3 Where a dragged tile lands on another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Zone {
    Left,
    Right,
    Top,
    Bottom,
    Center,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TabError(pub &'static str);

impl fmt::Display for TabError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for TabError {}

const GONE_TAB: TabError = TabError("That tab is closed.");
const GONE_TILE: TabError = TabError("That channel isn’t open anymore.");
const GONE_GROUP: TabError = TabError("That group is gone.");
const NO_TABS: TabError = TabError("Pick at least one tab.");
const NO_CHANNELS: TabError = TabError("Pick at least one channel.");

/// H3 A 3 by 3 grid at most.
pub const MAX_MULTI: usize = 9;

/// Where a tile sits.
#[derive(Clone, Copy, Debug)]
pub(super) struct At {
    pub tab: usize,
    pub column: usize,
    pub row: usize,
}

impl Tabs {
    /// Applies an edit, then repairs the list. Returns the id of a new tab or group.
    pub fn apply(&mut self, op: TabOp, new_id: &mut dyn FnMut() -> String) -> Result<Option<String>, TabError> {
        let made = self.run(op, new_id)?;
        self.sanitize();
        Ok(made)
    }

    fn run(&mut self, op: TabOp, new_id: &mut dyn FnMut() -> String) -> Result<Option<String>, TabError> {
        match op {
            TabOp::Add {
                channel,
                show,
                account,
                alias,
                into,
            } => {
                let tab_id = match into {
                    Some(tab) => {
                        self.tab_index(&tab)?;
                        tab
                    }
                    None => {
                        let id = self.fresh(new_id);
                        self.tabs.push(Tab {
                            id: id.clone(),
                            alias,
                            group: None,
                            columns: Vec::new(),
                            ..Tab::default()
                        });
                        id
                    }
                };
                let tile = Tile {
                    id: self.fresh(new_id),
                    channel,
                    show,
                    account,
                    ratio: self.last_ratio,
                    size: 1.0,
                    volume: self.last_volume,
                    muted: false,
                    boost: false,
                    feed: None,
                    feed_kind: FeedKind::Rules,
                    filters: Vec::new(),
                    chat_side: None,
                    modview_share: None,
                    layout: None,
                    chat_folded: false,
                    // captions-ui
                    captions: false,
                    caption_look: None,
                };
                let i = self.tab_index(&tab_id)?;
                let size = average_width(&self.tabs[i]);
                self.tabs[i].columns.push(Column::of(tile, size));
                self.last_show = show;
                self.active = Some(tab_id.clone());
                Ok(Some(tab_id))
            }
            TabOp::AddQuiet { channel, show, account } => {
                let (active, last_show) = (self.active.clone(), self.last_show);
                let made = self.run(
                    TabOp::Add {
                        channel,
                        show,
                        account,
                        alias: None,
                        into: None,
                    },
                    new_id,
                );
                self.active = active;
                self.last_show = last_show;
                made
            }
            TabOp::AddMany {
                channels,
                show,
                account,
            } => {
                if channels.is_empty() {
                    return Err(NO_CHANNELS);
                }
                let id = self.fresh(new_id);
                let count = channels.len().min(MAX_MULTI);
                let mut columns = vec![Column::default(); grid_columns(count)];
                let width = columns.len();
                for (i, channel) in channels.into_iter().take(MAX_MULTI).enumerate() {
                    let tile = Tile {
                        id: self.fresh(new_id),
                        channel,
                        show,
                        account: account.clone(),
                        ratio: self.last_ratio,
                        size: 1.0,
                        volume: self.last_volume,
                        muted: i > 0,
                        boost: false,
                        feed: None,
                        feed_kind: FeedKind::Rules,
                        filters: Vec::new(),
                        chat_side: None,
                        modview_share: None,
                        layout: None,
                        chat_folded: false,
                        // captions-ui
                        captions: false,
                        caption_look: None,
                    };
                    columns[i % width].tiles.push(tile);
                }
                self.tabs.push(Tab {
                    id: id.clone(),
                    alias: None,
                    group: None,
                    columns,
                    ..Tab::default()
                });
                self.active = Some(id.clone());
                Ok(Some(id))
            }
            TabOp::AddInto {
                tab,
                channels,
                show,
                account,
            } => {
                let i = self.tab_index(&tab)?;
                let room = MAX_MULTI.saturating_sub(tiles_in(&self.tabs[i]));
                let mut fresh: Vec<TabChannel> = Vec::new();
                for c in channels {
                    let known = self.tabs[i].columns.iter().flat_map(|col| &col.tiles).any(|t| t.feed.is_none() && t.channel.id == c.id);
                    if !known && !fresh.iter().any(|f| f.id == c.id) {
                        fresh.push(c);
                    }
                }
                fresh.truncate(room);
                if fresh.is_empty() {
                    return Err(NO_CHANNELS);
                }
                let made: Vec<Tile> = fresh
                    .into_iter()
                    .map(|channel| Tile {
                        id: self.fresh(new_id),
                        channel,
                        show,
                        account: account.clone(),
                        ratio: self.last_ratio,
                        size: 1.0,
                        volume: self.last_volume,
                        muted: true,
                        boost: false,
                        feed: None,
                        feed_kind: FeedKind::Rules,
                        filters: Vec::new(),
                        chat_side: None,
                        modview_share: None,
                        layout: None,
                        chat_folded: false,
                        // captions-ui
                        captions: false,
                        caption_look: None,
                    })
                    .collect();
                place_into(&mut self.tabs[i], made);
                Ok(None)
            }
            TabOp::Edit {
                tile,
                channel,
                show,
                account,
            } => {
                let at = self.locate(&tile)?;
                let t = self.tile_mut(at);
                // V113-35 A stream-only tile set up in the dialog joins nothing.
                if t.show != show || t.channel.login != channel.login || t.account != account {
                    t.chat_folded = false;
                }
                t.channel = channel;
                t.show = show;
                t.account = account;
                self.last_show = show;
                Ok(None)
            }
            TabOp::Show { tile, show } => {
                if !show.player && !show.chat {
                    return Ok(None);
                }
                let at = self.locate(&tile)?;
                let t = self.tile_mut(at);
                // V113-35 Hide chat folds it away, kept running; Show chat (or Hide stream) ends that.
                t.chat_folded = show.player && !show.chat && (t.show.chat || t.chat_folded);
                t.show = show;
                Ok(None)
            }
            TabOp::Rename { tab, alias } => {
                let i = self.tab_index(&tab)?;
                self.tabs[i].alias = alias;
                Ok(None)
            }
            TabOp::Look { tab, look } => {
                let i = self.tab_index(&tab)?;
                self.tabs[i].look = look;
                Ok(None)
            }
            TabOp::Pin { tabs, pinned } => {
                if !self.tabs.iter().any(|t| tabs.contains(&t.id)) {
                    return Err(NO_TABS);
                }
                // Unpinning keeps the place, which is the front of the unpinned. V114-31 Pinning keeps
                // the place too (so a group, even of one tab, doesn't jump to the bar's end), except
                // behind the tabs of its group (or the bar) pinned before, for pin order.
                if pinned {
                    let moving: Vec<String> =
                        self.tabs.iter().filter(|t| tabs.contains(&t.id) && !t.pinned).map(|t| t.id.clone()).collect();
                    for id in moving {
                        let from = self.tabs.iter().position(|t| t.id == id).expect("listed above");
                        let mut tab = self.tabs.remove(from);
                        tab.pinned = true;
                        let behind = self.tabs.iter().rposition(|t| t.pinned && t.group == tab.group).map(|i| i + 1);
                        self.tabs.insert(behind.unwrap_or(from), tab);
                    }
                } else {
                    for t in self.tabs.iter_mut().filter(|t| tabs.contains(&t.id)) {
                        t.pinned = false;
                    }
                }
                Ok(None)
            }
            TabOp::Colour { tabs, color } => {
                if !self.tabs.iter().any(|t| tabs.contains(&t.id)) {
                    return Err(NO_TABS);
                }
                for t in self.tabs.iter_mut().filter(|t| tabs.contains(&t.id)) {
                    t.color = color;
                }
                Ok(None)
            }
            TabOp::Activate { tab } => {
                if let Some(t) = &tab {
                    self.tab_index(t)?;
                }
                self.active = tab;
                Ok(None)
            }
            TabOp::Close { tabs } => {
                self.remove_tabs(&|id| tabs.iter().any(|t| t == id));
                Ok(None)
            }
            TabOp::CloseTile { tile } => {
                let at = self.locate(&tile)?;
                self.take(at);
                Ok(None)
            }
            TabOp::Move { tab, before, group } => {
                if let Some(g) = &group {
                    self.group_index(g)?;
                }
                let i = self.tab_index(&tab)?;
                let mut moved = self.tabs.remove(i);
                moved.group = group;
                let at = self.position(before.as_deref());
                self.tabs.insert(at, moved);
                Ok(None)
            }
            TabOp::Order { ids } => {
                self.order(&ids);
                Ok(None)
            }
            TabOp::MoveTile { tile, target, zone } => {
                self.move_tile(&tile, &target, zone)?;
                Ok(None)
            }
            TabOp::MoveToSide { tile, tab, zone } => {
                if zone != Zone::Center {
                    self.bring(&tile, &tab)?;
                    let i = self.tab_index(&tab)?;
                    tree::place(&mut self.tabs[i], &tile, None, zone);
                    self.active = Some(tab);
                }
                Ok(None)
            }
            TabOp::FoldBars { tab, folded } => {
                let i = self.tab_index(&tab)?;
                self.tabs[i].bars_folded = folded;
                Ok(None)
            }
            TabOp::ResizeTree { tab, tree } => {
                let i = self.tab_index(&tab)?;
                let mut want = tree::leaves(&tree);
                let mut have: Vec<&str> = self.tabs[i].tiles().map(|t| t.id.as_str()).collect();
                want.sort_unstable();
                have.sort_unstable();
                if want == have {
                    self.tabs[i].tree = Some(tree);
                }
                Ok(None)
            }
            TabOp::Detach { tile, before } => {
                let at = self.locate(&tile)?;
                if self.tabs[at.tab].tiles().count() == 1 {
                    let tab = self.tabs[at.tab].id.clone();
                    return self.run(TabOp::Move { tab, before, group: None }, new_id);
                }
                let mut moved = self.take(at);
                moved.size = 1.0;
                let id = self.fresh(new_id);
                let at = self.position(before.as_deref());
                self.tabs.insert(
                    at,
                    Tab {
                        id: id.clone(),
                        alias: None,
                        group: None,
                        columns: vec![Column::of(moved, 1.0)],
                        ..Tab::default()
                    },
                );
                self.active = Some(id.clone());
                Ok(Some(id))
            }
            TabOp::SendTile { tile, tab } => {
                let at = self.locate(&tile)?;
                let dest = self.tab_index(&tab)?;
                if at.tab == dest && self.tabs[dest].columns.len() == 1 {
                    return Ok(None);
                }
                let mut moved = self.take(at);
                moved.size = 1.0;
                let dest = self.tab_index(&tab)?;
                let size = average_width(&self.tabs[dest]);
                self.tabs[dest].columns.push(Column::of(moved, size));
                self.active = Some(tab);
                Ok(None)
            }
            TabOp::Resize { tab, columns, rows } => {
                let i = self.tab_index(&tab)?;
                let t = &mut self.tabs[i];
                let same_shape = columns.len() == t.columns.len()
                    && rows.len() == t.columns.len()
                    && rows.iter().zip(&t.columns).all(|(r, c)| r.len() == c.tiles.len());
                if same_shape {
                    for ((column, width), heights) in t.columns.iter_mut().zip(columns).zip(rows) {
                        column.size = width;
                        for (tile, height) in column.tiles.iter_mut().zip(heights) {
                            tile.size = height;
                        }
                    }
                }
                Ok(None)
            }
            TabOp::Arrange { tab, columns } => {
                let i = self.tab_index(&tab)?;
                arrange(&mut self.tabs[i], columns);
                Ok(None)
            }
            TabOp::AddFeed { name, kind } => {
                let kind = kind.unwrap_or_default();
                let name = kind.label().map(str::to_owned).unwrap_or_else(|| name.trim().to_owned());
                if name.is_empty() {
                    return Err(TabError("Give the feed a name."));
                }
                let key = name.to_lowercase();
                // Q1b One tab per kind; Custom feeds one per name (A2).
                if self.tiles().any(|t| {
                    t.feed.is_some()
                        && t.feed_kind == kind
                        && (kind != FeedKind::Rules || t.feed.as_deref().is_some_and(|f| f.trim().to_lowercase() == key))
                }) {
                    return Err(TabError("You have this feed already."));
                }
                let id = self.fresh(new_id);
                let tile = Tile {
                    id: self.fresh(new_id),
                    show: TileShow { player: false, chat: true },
                    feed: Some(name),
                    feed_kind: kind,
                    ..Tile::default()
                };
                self.tabs.push(Tab {
                    id: id.clone(),
                    alias: None,
                    group: None,
                    columns: vec![Column::of(tile, 1.0)],
                    ..Tab::default()
                });
                self.active = Some(id.clone());
                Ok(Some(id))
            }
            TabOp::Filters { tile, filters } => {
                let at = self.locate(&tile)?;
                self.tile_mut(at).filters = filters;
                Ok(None)
            }
            TabOp::Ratio { tile, ratio } => {
                let at = self.locate(&tile)?;
                self.tile_mut(at).ratio = ratio;
                self.last_ratio = ratio;
                Ok(None)
            }
            TabOp::ChatSide { tile, side } => {
                let at = self.locate(&tile)?;
                self.tile_mut(at).chat_side = side;
                Ok(None)
            }
            TabOp::ModviewShare { tile, share } => {
                let at = self.locate(&tile)?;
                self.tile_mut(at).modview_share = share;
                Ok(None)
            }
            TabOp::Layout { tile, layout } => {
                let at = self.locate(&tile)?;
                self.tile_mut(at).layout = layout;
                Ok(None)
            }
            TabOp::ResetLayout { tab } => {
                let i = self.tab_index(&tab)?;
                self.tabs[i].tree = None;
                for column in &mut self.tabs[i].columns {
                    for t in &mut column.tiles {
                        t.chat_side = None;
                        t.modview_share = None;
                        t.layout = None;
                    }
                }
                Ok(None)
            }
            // captions-ui
            TabOp::Captions { tile, enabled, look } => {
                let at = self.locate(&tile)?;
                let target = self.tile_mut(at);
                target.captions = enabled;
                target.caption_look = look.map(Box::new);
                Ok(None)
            }
            TabOp::Sound { tile, volume, muted, boost } => {
                let at = self.locate(&tile)?;
                let t = self.tile_mut(at);
                (t.volume, t.muted, t.boost) = (volume, muted, boost);
                // V105-10 New tiles start at 100 % at most, never boosted.
                self.last_volume = volume.min(1.0);
                Ok(None)
            }
            TabOp::Group { tabs, group } => {
                self.group(&tabs, group)?;
                Ok(None)
            }
            TabOp::NewGroup { tabs, name, color } => {
                if !self.tabs.iter().any(|t| tabs.contains(&t.id)) {
                    return Err(NO_TABS);
                }
                let id = self.fresh(new_id);
                self.groups.push(TabGroup {
                    id: id.clone(),
                    name,
                    color,
                    collapsed: false,
                });
                self.group(&tabs, Some(id.clone()))?;
                Ok(Some(id))
            }
            TabOp::EditGroup {
                group,
                name,
                color,
                collapsed,
            } => {
                let i = self.group_index(&group)?;
                let g = &mut self.groups[i];
                if let Some(name) = name {
                    g.name = name;
                }
                if let Some(color) = color {
                    g.color = color;
                }
                if let Some(collapsed) = collapsed {
                    g.collapsed = collapsed;
                }
                Ok(None)
            }
            TabOp::Ungroup { group } => {
                self.group_index(&group)?;
                for t in self.tabs.iter_mut().filter(|t| t.group.as_ref() == Some(&group)) {
                    t.group = None;
                }
                Ok(None)
            }
        }
    }

    fn tab_index(&self, id: &str) -> Result<usize, TabError> {
        self.tabs.iter().position(|t| t.id == id).ok_or(GONE_TAB)
    }

    fn group_index(&self, id: &str) -> Result<usize, TabError> {
        self.groups.iter().position(|g| g.id == id).ok_or(GONE_GROUP)
    }

    /// Index to insert at so the new tab lands before `before`, or last.
    fn position(&self, before: Option<&str>) -> usize {
        before
            .and_then(|b| self.tabs.iter().position(|t| t.id == b))
            .unwrap_or(self.tabs.len())
    }

    /// V115-P1 Moves tabs one at a time toward `want`, as a drag would: the first tab out of
    /// place goes before the one sitting there, in its own group, and the order rules run after
    /// each move. Stops when the bar matches or a move changed nothing (a pinned tab held its
    /// place).
    fn order(&mut self, want: &[String]) {
        for _ in 0..=want.len() {
            let now: Vec<String> = self.tabs.iter().map(|t| t.id.clone()).collect();
            let goal = super::order::restore(want, &now);
            let Some(at) = now.iter().zip(&goal).position(|(n, g)| n != g) else {
                return;
            };
            let from = self.tabs.iter().position(|t| t.id == goal[at]).expect("goal holds the bar's ids");
            let moved = self.tabs.remove(from);
            let to = self.position(Some(&now[at]));
            self.tabs.insert(to, moved);
            super::order::group_together(&mut self.tabs);
            super::order::pins_first(&mut self.tabs);
            if self.tabs.iter().map(|t| &t.id).eq(now.iter()) {
                return;
            }
        }
    }

    pub(super) fn locate(&self, tile: &str) -> Result<At, TabError> {
        for (tab, t) in self.tabs.iter().enumerate() {
            for (column, c) in t.columns.iter().enumerate() {
                if let Some(row) = c.tiles.iter().position(|x| x.id == tile) {
                    return Ok(At { tab, column, row });
                }
            }
        }
        Err(GONE_TILE)
    }

    fn tile_mut(&mut self, at: At) -> &mut Tile {
        &mut self.tabs[at.tab].columns[at.column].tiles[at.row]
    }

    /// Takes a tile out. An emptied column goes, and so does an emptied tab.
    fn take(&mut self, at: At) -> Tile {
        let tab = &mut self.tabs[at.tab];
        let column = &mut tab.columns[at.column];
        let tile = column.tiles.remove(at.row);
        if column.tiles.is_empty() {
            tab.columns.remove(at.column);
        }
        if tab.columns.is_empty() {
            let id = tab.id.clone();
            self.remove_tabs(&|t| t == id);
        }
        tile
    }

    fn remove_tabs(&mut self, closing: &dyn Fn(&str) -> bool) {
        if let Some(active) = self.active.clone()
            && closing(&active)
        {
            self.active = neighbor(&self.tabs, &active, closing);
        }
        self.tabs.retain(|t| !closing(&t.id));
    }

    fn move_tile(&mut self, tile: &str, target: &str, zone: Zone) -> Result<(), TabError> {
        if tile == target {
            return Ok(());
        }
        let from = self.locate(tile)?;
        let to = self.locate(target)?;
        let target_tab = self.tabs[to.tab].id.clone();
        if zone == Zone::Center {
            // Inside one tab once: twice would put them back.
            let tabs = if from.tab == to.tab { vec![from.tab] } else { vec![from.tab, to.tab] };
            for tab in tabs {
                if let Some(tree) = self.tabs[tab].tree.as_mut() {
                    tree::swap(tree, tile, target);
                }
            }
            let a = self.tile_mut(from).clone();
            let b = self.tile_mut(to).clone();
            *self.tile_mut(from) = Tile { size: a.size, ..b };
            *self.tile_mut(to) = Tile { size: b.size, ..a };
            self.active = Some(target_tab);
            return Ok(());
        }
        self.bring(tile, &target_tab)?;
        let i = self.tab_index(&target_tab)?;
        tree::place(&mut self.tabs[i], tile, Some(target), zone);
        self.active = Some(target_tab);
        Ok(())
    }

    /// V119-14 The tile is in `tab` afterwards: from another tab it comes as its last column.
    fn bring(&mut self, tile: &str, tab: &str) -> Result<(), TabError> {
        let at = self.locate(tile)?;
        let dest = self.tab_index(tab)?;
        if at.tab == dest {
            return Ok(());
        }
        let mut moved = self.take(at);
        moved.size = 1.0;
        let dest = self.tab_index(tab)?;
        let size = average_width(&self.tabs[dest]);
        self.tabs[dest].columns.push(Column::of(moved, size));
        Ok(())
    }

    /// U5 Joining tabs go to the end of their new group.
    fn group(&mut self, tabs: &[String], group: Option<String>) -> Result<(), TabError> {
        let first = self.tabs.iter().position(|t| tabs.contains(&t.id)).ok_or(NO_TABS)?;
        let Some(group) = group else {
            for t in self.tabs.iter_mut().filter(|t| tabs.contains(&t.id)) {
                t.group = None;
            }
            return Ok(());
        };
        self.group_index(&group)?;
        let (mut moving, rest): (Vec<Tab>, Vec<Tab>) =
            std::mem::take(&mut self.tabs).into_iter().partition(|t| tabs.contains(&t.id));
        self.tabs = rest;
        for t in &mut moving {
            t.group = Some(group.clone());
        }
        let at = self
            .tabs
            .iter()
            .rposition(|t| t.group.as_ref() == Some(&group))
            .map_or(first, |i| i + 1);
        self.tabs.splice(at..at, moving);
        Ok(())
    }
}

/// A new column's width: the average of the others, so it gets a fair share.
/// H3 Up to three side by side, then a square-ish grid filled row by row.
fn grid_columns(count: usize) -> usize {
    if count <= 3 {
        count
    } else {
        (count as f64).sqrt().ceil() as usize
    }
}

fn tiles_in(tab: &Tab) -> usize {
    tab.columns.iter().map(|c| c.tiles.len()).sum()
}

/// V113-15 New tiles into a tab as a grid: new columns while the tab is narrower than a grid
/// of all its tiles would be, then under the column with the fewest tiles (the leftmost of those).
fn place_into(tab: &mut Tab, made: Vec<Tile>) {
    let want = grid_columns(tiles_in(tab) + made.len()).max(tab.columns.len());
    for tile in made {
        if tab.columns.len() < want {
            let size = average_width(tab);
            tab.columns.push(Column::of(tile, size));
            continue;
        }
        let Some(col) = tab.columns.iter_mut().min_by_key(|c| c.tiles.len()) else { return };
        let size = col.tiles.iter().map(|t| t.size).sum::<f32>() / col.tiles.len().max(1) as f32;
        col.tiles.push(Tile { size, ..tile });
    }
}

/// V118-84 The same tiles, only their places and sizes change, so nothing restarts.
fn arrange(tab: &mut Tab, columns: Vec<ArrangedColumn>) {
    let mut want: Vec<&str> = columns.iter().flat_map(|c| &c.tiles).map(String::as_str).collect();
    let mut have: Vec<&str> = tab.tiles().map(|t| t.id.as_str()).collect();
    want.sort_unstable();
    have.sort_unstable();
    if want != have {
        return;
    }
    let mut tiles: Vec<Tile> = std::mem::take(&mut tab.columns).into_iter().flat_map(|c| c.tiles).collect();
    for ArrangedColumn { size, tiles: ids } in columns {
        let mut column = Column { size, tiles: Vec::new() };
        for id in ids {
            let at = tiles.iter().position(|t| t.id == id).expect("compared above");
            column.tiles.push(Tile { size: 1.0, ..tiles.swap_remove(at) });
        }
        // An empty one goes in `sanitize`.
        tab.columns.push(column);
    }
    tab.tree = None;
}

pub(super) fn average_width(tab: &Tab) -> f32 {
    if tab.columns.is_empty() {
        return 1.0;
    }
    tab.columns.iter().map(|c| c.size).sum::<f32>() / tab.columns.len() as f32
}

#[cfg(test)]
mod tests;
