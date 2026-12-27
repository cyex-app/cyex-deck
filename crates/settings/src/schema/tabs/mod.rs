//! Channel tabs (1.10, 1.15, 1.16, 1.17, 1.22, U3, U5). Channels are stored by user id;
//! their login and name are refreshed from Twitch (`resolve`). Every edit goes through
//! [`TabOp`], so all windows and the joined rooms follow the same list.

mod closed;
mod import;
mod ops;
mod order;
mod resolve;
mod tree;

pub use closed::Closed;
pub use import::{ImportColumn, ImportTab};
pub use ops::{TabError, TabOp, Zone};
pub use resolve::Resolved;

use std::collections::HashSet;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{ChatPosition, PanelNode, Schema, sanitize_panels};

/// Optional layout hints must never make the containing tabs list unreadable.
/// The columns hold all tiles even when a hint is malformed.
fn layout_hint<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    Ok(serde_json::from_value(serde_json::Value::deserialize(deserializer)?).unwrap_or_default())
}

/// 1.22
const MAX_ALIAS_CHARS: usize = 60;
const MAX_GROUP_NAME_CHARS: usize = 40;
/// F4
const MAX_FEED_CHARS: usize = 40;
/// F3
const MAX_TILE_FILTERS: usize = 10;
/// 3.11 Chat's share of a tile that also shows the stream.
pub const DEFAULT_RATIO: f32 = 0.28;
/// A player's starting volume, 0 to 1.
pub const DEFAULT_VOLUME: f32 = 0.5;
/// V105-10 Highest volume with the boost on (500 %).
pub const MAX_BOOST: f32 = 5.0;
const RATIO_RANGE: (f32, f32) = (0.1, 0.9);
/// U3 Relative sizes of columns and tiles.
const SIZE_RANGE: (f32, f32) = (0.05, 20.0);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Tabs {
    pub tabs: Vec<Tab>,
    /// U5
    pub groups: Vec<TabGroup>,
    /// The tab the main window shows. `None` shows a fixed view such as home.
    pub active: Option<String>,
    /// 1.16 What the last added or edited tile showed. New tabs start from it.
    pub last_show: TileShow,
    /// 3.11 Last chat share set by the user. New tiles start from it.
    pub last_ratio: f32,
    /// Last volume set in a player. New tiles start from it.
    pub last_volume: f32,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            groups: Vec::new(),
            active: None,
            last_show: TileShow::default(),
            last_ratio: DEFAULT_RATIO,
            last_volume: DEFAULT_VOLUME,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Tab {
    pub id: String,
    /// 1.22 Name set by the user. `None` shows the channel names.
    pub alias: Option<String>,
    /// U5
    pub group: Option<String>,
    /// U3 Left to right, each a stack of tiles.
    pub columns: Vec<Column>,
    /// V119-14 Where the tiles are when columns can't say it, e.g. one wide on top and three side
    /// by side below: a tree of tile ids. `None`: as in `columns`, which always has the tiles.
    #[serde(deserialize_with = "layout_hint", skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub tree: Option<PanelNode>,
    /// V119-13 The bars above the tab's streams and chats are folded away, all of them.
    #[serde(deserialize_with = "layout_hint", skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub bars_folded: bool,
    /// V108-N19 This tab's chats look different from Settings.
    pub look: TabLook,
    /// V114-31 Pinned tabs stay at the front of their group (or the bar), in pin order.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub pinned: bool,
    /// V114-32 The tab's own colour: a tint and the underline, over its group's colour. `None`
    /// follows the group. The highlight mark (V108-N11) is separate.
    #[ts(optional = nullable)]
    pub color: Option<GroupColor>,
}

/// V108-N19 Per-tab chat look. `None` follows Settings (`general.chatFontSize`,
/// `chat.emoteSize`); "Reset to default" clears both. Filters (F3) are already per tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct TabLook {
    /// Chat text size in px.
    #[serde(deserialize_with = "lenient")]
    #[ts(optional = nullable)]
    pub chat_size: Option<u8>,
    /// Emote size in percent.
    #[serde(deserialize_with = "lenient")]
    #[ts(optional = nullable)]
    pub emote_size: Option<u16>,
}

/// A size that isn't a whole number the type holds (negative, huge, text) reads as unset, so
/// one bad value can't fail the whole tabs file.
fn lenient<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: TryFrom<i64>,
{
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_i64().and_then(|n| T::try_from(n).ok()))
}

impl TabLook {
    /// Same limits as the settings they override.
    pub const CHAT_SIZE: std::ops::RangeInclusive<u8> = 9..=32;
    pub const EMOTE_SIZE: std::ops::RangeInclusive<u16> = 50..=300;

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn sanitize(&mut self) {
        self.chat_size = self.chat_size.map(|s| s.clamp(*Self::CHAT_SIZE.start(), *Self::CHAT_SIZE.end()));
        self.emote_size = self.emote_size.map(|s| s.clamp(*Self::EMOTE_SIZE.start(), *Self::EMOTE_SIZE.end()));
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Column {
    /// Width share within the tab.
    pub size: f32,
    pub tiles: Vec<Tile>,
}

impl Default for Column {
    fn default() -> Self {
        Self {
            size: 1.0,
            tiles: Vec::new(),
        }
    }
}

impl Column {
    fn of(tile: Tile, size: f32) -> Self {
        Self { size, tiles: vec![tile] }
    }
}

/// One channel inside a tab (U3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Tile {
    pub id: String,
    pub channel: TabChannel,
    /// 1.16
    pub show: TileShow,
    /// 1.17 Account user id. `None` reads anonymously.
    pub account: Option<String>,
    /// 3.11 Chat's share when the stream shows too.
    pub ratio: f32,
    /// Height share within its column.
    pub size: f32,
    /// The player's volume, 0 to 1, up to MAX_BOOST with the boost on; kept per tile so a muted stream stays muted.
    pub volume: f32,
    pub muted: bool,
    /// V105-10 The volume can go past 100 %.
    pub boost: bool,
    /// F4 A feed tab's name instead of a channel: shows what rules send there.
    pub feed: Option<String>,
    /// V106-07 Only for feed tiles.
    pub feed_kind: FeedKind,
    /// F3 Filter ids the chat shows messages through.
    pub filters: Vec<String>,
    /// V102-23 Where the chat sits next to the stream, dragged with the tab's panels
    /// unlocked. `None` follows Settings (2.1); "Reset layout" goes back to it.
    pub chat_side: Option<ChatPosition>,
    /// V102-26 The mod view's share of the stream area, its divider dragged. `None` is the
    /// default half; "Reset layout" goes back to it.
    pub modview_share: Option<f32>,
    /// V103-05 Panels arranged by hand with the tab unlocked (stream, chat, mod view):
    /// `None` is the layout above, `chat_side` and `modview_share`. "Reset layout" clears it.
    #[ts(optional = nullable)]
    pub layout: Option<PanelNode>,
    /// V113-35 The chat was folded away with Hide chat (the player's button or the tab menu): its
    /// room stays joined and its view stays loaded out of sight, so Show chat is instant. Only
    /// meant with the stream showing and the chat not; a tile made stream-only joins nothing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub chat_folded: bool,
    // captions-ui
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub captions: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub caption_look: Option<Box<super::CaptionLook>>,
}

impl Tile {
    /// V113-35 The chat is folded away but kept: joined and loaded, not shown.
    pub fn chat_kept(&self) -> bool {
        self.chat_folded && self.show.player && !self.show.chat
    }
}

impl Default for Tile {
    fn default() -> Self {
        Self {
            id: String::new(),
            channel: TabChannel::default(),
            show: TileShow::default(),
            account: None,
            ratio: DEFAULT_RATIO,
            size: 1.0,
            volume: DEFAULT_VOLUME,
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
        }
    }
}

/// V106-07 What a feed tab shows. `Rules` is F4's named feed (Mentions and Custom feeds).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FeedKind {
    #[default]
    Rules,
    Live,
    Automod,
    Whispers,
    /// V114-37
    Activity,
}

/// By hand: an unknown kind loads as `Rules` (serde's `other` must be the last variant).
impl<'de> Deserialize<'de> for FeedKind {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match String::deserialize(d)?.as_str() {
            "live" => Self::Live,
            "automod" => Self::Automod,
            "whispers" => Self::Whispers,
            "activity" => Self::Activity,
            _ => Self::Rules,
        })
    }
}

impl FeedKind {
    /// The tab's name when it isn't renamed (Q1c). `None` for `Rules`: the user names it.
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Rules => None,
            Self::Live => Some("Live notifications"),
            Self::Automod => Some("AutoMod"),
            Self::Whispers => Some("Whispers"),
            Self::Activity => Some("Activity"),
        }
    }
}

/// 1.15 Stored by user id. Login and name are the last ones Twitch reported.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct TabChannel {
    pub id: String,
    pub login: String,
    pub name: String,
}

/// 1.16 Stream and chat, just the stream, or just the chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct TileShow {
    pub player: bool,
    pub chat: bool,
}

impl Default for TileShow {
    fn default() -> Self {
        Self {
            player: true,
            chat: true,
        }
    }
}

/// U5 A named, colored run of tabs that can fold away.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct TabGroup {
    pub id: String,
    pub name: String,
    pub color: GroupColor,
    pub collapsed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum GroupColor {
    #[default]
    Grey,
    Blue,
    Red,
    Yellow,
    Green,
    Pink,
    Purple,
    Cyan,
}

impl Tabs {
    pub fn tab(&self, id: &str) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn tiles(&self) -> impl Iterator<Item = &Tile> {
        self.tabs.iter().flat_map(Tab::tiles)
    }

    /// Every channel id in a tab, once.
    pub fn channel_ids(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        self.tiles()
            .filter(|t| !t.channel.id.is_empty() && seen.insert(t.channel.id.as_str()))
            .map(|t| t.channel.id.clone())
            .collect()
    }

    fn ids(&self) -> HashSet<&str> {
        let tabs = self.tabs.iter().map(|t| t.id.as_str());
        let tiles = self.tiles().map(|t| t.id.as_str());
        let groups = self.groups.iter().map(|g| g.id.as_str());
        tabs.chain(tiles).chain(groups).collect()
    }

    /// A tab, tile or group id nothing uses yet.
    fn fresh(&self, new_id: &mut dyn FnMut() -> String) -> String {
        let taken = self.ids();
        loop {
            let id = new_id();
            if !id.is_empty() && !taken.contains(id.as_str()) {
                return id;
            }
        }
    }
}

impl Tab {
    pub fn tiles(&self) -> impl Iterator<Item = &Tile> {
        self.columns.iter().flat_map(|c| c.tiles.iter())
    }

    /// 1.22 The alias, or the channel names.
    pub fn label(&self) -> String {
        match &self.alias {
            Some(alias) => alias.clone(),
            None => self.tiles().map(|t| t.channel.name.as_str()).collect::<Vec<_>>().join(", "),
        }
    }
}

/// Random id for a tab, tile or group. Not for secrets.
pub fn random_id() -> String {
    let mut h = RandomState::new().build_hasher();
    h.write_u8(0);
    format!("{:010x}", h.finish() & 0xff_ffff_ffff)
}

impl Schema for Tabs {
    fn sanitize(&mut self) {
        let mut seen = HashSet::new();
        self.groups.retain_mut(|g| {
            g.name = clip(&g.name, MAX_GROUP_NAME_CHARS);
            !g.id.is_empty() && seen.insert(g.id.clone())
        });
        let groups: HashSet<String> = seen;

        let mut tab_ids = HashSet::new();
        let mut tile_ids = HashSet::new();
        self.tabs.retain_mut(|t| {
            if t.id.is_empty() || !tab_ids.insert(t.id.clone()) {
                return false;
            }
            t.alias = t.alias.take().map(|a| clip(&a, MAX_ALIAS_CHARS)).filter(|a| !a.is_empty());
            t.look.sanitize();
            if t.group.as_ref().is_some_and(|g| !groups.contains(g)) {
                t.group = None;
            }
            for column in &mut t.columns {
                column.size = clamp(column.size, SIZE_RANGE, 1.0);
                column.tiles.retain_mut(|tile| {
                    let empty = tile.channel.id.is_empty() && tile.feed.as_deref().is_none_or(|f| f.trim().is_empty());
                    if tile.id.is_empty() || empty || !tile_ids.insert(tile.id.clone()) {
                        return false;
                    }
                    sanitize_tile(tile);
                    true
                });
            }
            t.columns.retain(|c| !c.tiles.is_empty());
            normalize(t.columns.iter_mut().map(|c| &mut c.size));
            for column in &mut t.columns {
                normalize(column.tiles.iter_mut().map(|x| &mut x.size));
            }
            tree::settle(t);
            !t.columns.is_empty()
        });

        let used: HashSet<&str> = self.tabs.iter().filter_map(|t| t.group.as_deref()).collect();
        self.groups.retain(|g| used.contains(g.id.as_str()));
        order::group_together(&mut self.tabs);
        order::pins_first(&mut self.tabs);
        if self.active.as_ref().is_some_and(|a| self.tab(a).is_none()) {
            self.active = None;
        }
        self.last_ratio = clamp(self.last_ratio, RATIO_RANGE, DEFAULT_RATIO);
        self.last_volume = clamp(self.last_volume, (0.0, 1.0), DEFAULT_VOLUME);
        if !self.last_show.player && !self.last_show.chat {
            self.last_show.chat = true;
        }
    }
}

fn sanitize_tile(tile: &mut Tile) {
    // captions-ui
    if let Some(look) = &mut tile.caption_look {
        look.sanitize();
    }
    if !tile.show.player && !tile.show.chat {
        tile.show.chat = true;
    }
    tile.ratio = clamp(tile.ratio, RATIO_RANGE, DEFAULT_RATIO);
    tile.modview_share = tile.modview_share.filter(|s| s.is_finite()).map(|s| s.clamp(RATIO_RANGE.0, RATIO_RANGE.1));
    tile.layout = sanitize_panels(tile.layout.take());
    tile.size = clamp(tile.size, SIZE_RANGE, 1.0);
    tile.volume = clamp(tile.volume, (0.0, if tile.boost { MAX_BOOST } else { 1.0 }), DEFAULT_VOLUME);
    tile.channel.login = tile.channel.login.trim().to_ascii_lowercase();
    if tile.channel.name.trim().is_empty() {
        tile.channel.name = tile.channel.login.clone();
    }
    tile.account = tile.account.take().filter(|a| !a.is_empty());
    tile.feed = tile.feed.take().map(|f| clip(f.trim(), MAX_FEED_CHARS)).filter(|f| !f.is_empty());
    // V106-07 A kind without a feed name: a feed tile gets its label back, a channel tile is no feed.
    if tile.feed.is_none() {
        if tile.channel.id.is_empty()
            && let Some(l) = tile.feed_kind.label()
        {
            tile.feed = Some(l.to_owned());
        } else {
            tile.feed_kind = FeedKind::Rules;
        }
    }
    tile.filters.retain(|f| !f.is_empty());
    tile.filters.dedup();
    tile.filters.truncate(MAX_TILE_FILTERS);
}

/// Scales shares so they average 1. The UI uses them as flex-grow, where shares that
/// add up to less than 1 leave part of the space empty.
fn normalize<'a>(sizes: impl Iterator<Item = &'a mut f32>) {
    let mut sizes: Vec<&mut f32> = sizes.collect();
    let sum: f32 = sizes.iter().map(|s| **s).sum();
    if sizes.is_empty() || sum <= 0.0 {
        return;
    }
    let mean = sum / sizes.len() as f32;
    for s in &mut sizes {
        **s = clamp(**s / mean, SIZE_RANGE, 1.0);
    }
}

fn clamp(v: f32, (lo, hi): (f32, f32), fallback: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { fallback }
}

fn clip(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect::<String>().trim_end().to_owned()
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    pub fn tile(id: &str, channel: &str) -> Tile {
        Tile {
            id: id.into(),
            channel: TabChannel {
                id: format!("u{channel}"),
                login: channel.into(),
                name: channel.to_uppercase(),
            },
            ..Tile::default()
        }
    }

    pub fn tab(id: &str, channel: &str) -> Tab {
        Tab {
            id: id.into(),
            columns: vec![Column::of(tile(&format!("{id}-1"), channel), 1.0)],
            ..Tab::default()
        }
    }

    /// Ids "n1", "n2", … for new things.
    pub fn counter() -> impl FnMut() -> String {
        let mut n = 0;
        move || {
            n += 1;
            format!("n{n}")
        }
    }

    pub fn order(tabs: &Tabs) -> Vec<&str> {
        tabs.tabs.iter().map(|t| t.id.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    #[test]
    fn labels_use_the_alias_or_channel_names() {
        let mut t = tab("a", "xqc");
        assert_eq!(t.label(), "XQC");
        t.columns.push(Column::of(tile("x", "lirik"), 1.0));
        assert_eq!(t.label(), "XQC, LIRIK");
        t.alias = Some("🎮 games".into());
        assert_eq!(t.label(), "🎮 games");
    }

    #[test]
    fn sanitize_repairs_bad_values() {
        let mut bad = tab("a", "xqc");
        bad.alias = Some("   ".into());
        bad.group = Some("missing".into());
        let t = &mut bad.columns[0].tiles[0];
        t.show = TileShow {
            player: false,
            chat: false,
        };
        t.ratio = f32::NAN;
        t.size = 500.0;
        t.channel.login = " XQC ".into();
        t.channel.name.clear();
        let mut empty = tab("b", "x");
        empty.columns[0].tiles.clear();
        let mut tabs = Tabs {
            tabs: vec![bad, tab("a", "dupe"), empty],
            groups: vec![TabGroup {
                id: "g".into(),
                name: "unused".into(),
                ..TabGroup::default()
            }],
            active: Some("b".into()),
            ..Tabs::default()
        };
        tabs.sanitize();

        assert_eq!(order(&tabs), ["a"]);
        let t = &tabs.tabs[0];
        assert_eq!((t.alias.as_deref(), t.group.as_deref()), (None, None));
        let tile = &t.columns[0].tiles[0];
        assert!(tile.show.chat);
        // Clamped, then scaled back to a share of 1 as the only tile.
        assert_eq!((tile.ratio, tile.size), (DEFAULT_RATIO, 1.0));
        assert_eq!((tile.channel.login.as_str(), tile.channel.name.as_str()), ("xqc", "xqc"));
        assert!(tabs.groups.is_empty());
        assert_eq!(tabs.active, None);
    }

    #[test]
    fn random_ids_are_short_and_differ() {
        let (a, b) = (random_id(), random_id());
        assert_eq!(a.len(), 10);
        assert_ne!(a, b);
    }

    #[test]
    fn stored_tabs_round_trip() {
        let mut tabs = Tabs {
            tabs: vec![tab("a", "xqc")],
            ..Tabs::default()
        };
        tabs.tabs[0].columns[0].tiles[0].account = Some("123".into());
        let json = serde_json::to_value(&tabs).unwrap();
        assert_eq!(json["tabs"][0]["columns"][0]["tiles"][0]["channel"]["id"], "uxqc");
        assert_eq!(serde_json::from_value::<Tabs>(json).unwrap(), tabs);
    }
}
