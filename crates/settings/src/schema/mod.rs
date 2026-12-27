//! Typed shape of every partition. Each feature phase adds its fields to its own file.
//! All structs use `#[serde(default)]`, so missing fields fall back to defaults.

mod accounts;
mod appearance;
mod browse;
mod builtin_themes;
mod chat;
mod combos;
mod commands;
mod discord_activity;
mod emotes;
mod general;
// captions-ui
mod captions;
pub use captions::*;
mod highlights;
mod hotkeys;
mod menus;
mod miner;
mod modview;
mod name_clicks;
mod notifications;
mod send_tools;
mod panels;
mod player;
mod plugins;
mod sound;
mod stats;
mod streammanager;
mod tabs;
mod theme_link;
mod uploader;
mod usercard;
mod windows;

pub use accounts::{Account, Accounts, SevenTvConsent, TokenMeta, TokenSource};
pub use appearance::{
    Appearance, Corners, CustomTheme, MAX_THEMES, TabBarSide, TabDensity, TabRows, TabUnread, Wallpaper, WallpaperArea, WallpaperFit,
};
pub use builtin_themes::{builtin_theme, builtin_themes, is_builtin_id, mono_counterpart};
pub use browse::{Browse, HiddenCategory, HomeLayout, LiveSort, OfflineSort};
pub use chat::{
    BadgeToggles, Chat, DeletedStyle, EmojiStyle, EmoteText, GifMode, GiftSubs, LinkThumbs, ModButtons, NameStyle, Overlay, PaintToggles, TabStyle,
    LinkResolver, PauseKey, SevenTvCdn, Timestamps, UnlistedEmotes, UserNote,
};
pub use combos::{
    Combo, ComboDone, ComboError, ComboItem, ComboOp, Combos, MAX_COMBOS, MAX_NAME, NameError, WORDS, clean_name,
};
pub use commands::{Access, Automation, CommandRow, Commands, SavedTimer, TriggerMatch};
pub use discord_activity::{DiscordActivity, DiscordDetail, NeverShare};
pub use emotes::{BadgeSets, EmoteKey, EmoteSource, EmoteUse, Emotes};
pub use general::{ChatPosition, FONTS, General, font_or_default, StreamerMode, StreamerWhen};
pub(crate) use highlights::{MAX_FILTERS, MAX_GLOBAL, MAX_RULES, MAX_WORDS};
pub use highlights::MAX_NEVER;
pub(crate) use commands::{MAX_AUTOMATIONS, MAX_LINES};
pub use highlights::{
    Alert, AppRule, BadgeRule, Blocked, BlockedShow, BuiltIn, FilterDef, HiddenUser, Highlights, IgnoreRule, PhraseRule,
    RegexFlavor, SOUND_TYPES, SentFrom, Similarity, UserRule, is_sound_file,
};
// V110-C59
pub use highlights::{LiveWhen, RoleWhen, When};
pub use hotkeys::Hotkeys;
// V110-U67
pub use menus::{CustomAction, MenuLayout, MenuLayouts, MenuNode};
pub use miner::{Badges, BetFilter, Bets, ChannelSwitches, ChatPresence, DelayMode, FilterBy, FilterCmp, MAX_CHANNELS as MAX_MINER_CHANNELS, MAX_PICKED, MAX_SKIP as MAX_MINER_SKIP, MineSource, Miner, Rule, Strategy, Switches};
pub use modview::Modview;
pub use usercard::UsercardShow;
// V110-M20
pub use name_clicks::{NameClick, NameClicks};
pub use notifications::{DiscordLive, DiscordScope, InAppCards, LiveAlerts, LiveScope, Notifications, valid_webhook};
// V114-39 V114-40
pub use send_tools::{ColorCycle, MAX_CYCLE_COLORS, SHORTEN_DEFAULT, SHORTEN_LENGTHS, ShortenLinks, ShortenService, valid_template};
pub use panels::{PanelNode, SplitDir, sanitize as sanitize_panels};
pub use player::{Corner, OfflineScreens, Player, Quality};
pub use plugins::{PluginEntry, Plugins};
pub use sound::{OutputDevice, Sound};
// V115-ST4
pub use stats::{KeepFor, MAX_EXCLUDED as MAX_STATS_EXCLUDED, MilestoneShow, Stats as StatsSettings};
pub use streammanager::{ActivityFilters, ModActionFilters, Obs, StreamManager};
pub use tabs::{
    Closed, Column, FeedKind, GroupColor, ImportColumn, ImportTab, Resolved, Tab, TabChannel, TabError, TabGroup, TabLook, TabOp, Tabs, Tile, TileShow, Zone,
    random_id,
};
pub use theme_link::{Fetched, ID_LEN as LINK_ID_LEN, KEEP_COPIES, ThemeCopy, ThemeLink, Upstream, date_of, valid_link_id};
pub use uploader::Uploader;
pub use windows::{Geometry, Layout, PanelWindow, Windows};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// V115-L3 `Clone + Send + Sync + 'static` so the store can keep one typed copy per partition.
pub trait Schema: Serialize + DeserializeOwned + Default + Clone + Send + Sync + 'static {
    /// Clamp or repair values serde accepted but the app can't use.
    fn sanitize(&mut self) {}
}
