//! V115-ST2 What the pages send and what the queries return (the IPC contract of the build
//! plan). Seconds are whole `u64` unless said, times UTC ms, days `yyyy-mm-dd` local, months
//! `yyyy-mm` local. Every name is `Watch*`: `Stats`, `StatsChannel` and `Kind` are the miner's.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WatchKind {
    Live,
    Vod,
    Clip,
}

impl WatchKind {
    /// The one letter in the watch files.
    pub fn letter(self) -> &'static str {
        match self {
            WatchKind::Live => "l",
            WatchKind::Vod => "v",
            WatchKind::Clip => "c",
        }
    }

    pub fn from_letter(s: &str) -> Option<Self> {
        match s {
            "l" => Some(WatchKind::Live),
            "v" => Some(WatchKind::Vod),
            "c" => Some(WatchKind::Clip),
            _ => None,
        }
    }
}

// ---- Reports (page -> Rust) ----

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct WatchChannel {
    /// Missing for clips of a channel the app has no id for.
    pub id: Option<String>,
    pub login: String,
    pub name: String,
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct WatchVod {
    /// `archive`, `highlight` or `upload`.
    pub kind: String,
    pub published_at: String,
    pub length_s: u32,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct WatchClip {
    pub slug: String,
    pub title: String,
    pub length_s: f64,
    /// This piece starts a counted play (3 s into an opening).
    pub play: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchReport {
    pub kind: WatchKind,
    pub channel: WatchChannel,
    #[serde(default)]
    pub category: Option<String>,
    #[ts(type = "number")]
    pub start_ms: i64,
    #[ts(type = "number")]
    pub end_ms: i64,
    /// Media seconds: into the broadcast (live), the VOD, or the clip. Null when the page
    /// can't tell (a live stream without its start): then the piece has no parts (V115-ST10).
    #[serde(default)]
    pub from_s: Option<f64>,
    #[serde(default)]
    pub to_s: Option<f64>,
    /// Live: `StreamInfo.startedAt`.
    #[serde(default)]
    pub started_at: Option<String>,
    /// Live: the stream title.
    #[serde(default)]
    pub title: Option<String>,
    /// Live: the broadcast's VOD (`rewind.vodId`); VOD: its own id.
    #[serde(default)]
    pub vod_id: Option<String>,
    #[serde(default)]
    pub vod: Option<WatchVod>,
    #[serde(default)]
    pub clip: Option<WatchClip>,
    /// Live: seconds since `startedAt` at `end_ms`.
    #[serde(default)]
    pub uptime_s: Option<f64>,
}

// ---- Queries ----

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum WatchRange {
    Today,
    Days7,
    Days30,
    Year,
    All,
    /// Local days, both included.
    Days { from: String, to: String },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchStatus {
    pub on: bool,
    /// First day kept (`yyyy-mm-dd`).
    pub since: Option<String>,
    /// Size of the stats folder.
    #[ts(type = "number")]
    pub bytes: u64,
    pub has_data: bool,
    /// Lines skipped because they didn't parse (this run).
    pub unreadable: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchTotals {
    #[ts(type = "number")]
    pub today: u64,
    #[ts(type = "number")]
    pub days7: u64,
    #[ts(type = "number")]
    pub days30: u64,
    #[ts(type = "number")]
    pub year: u64,
    #[ts(type = "number")]
    pub all: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchChannelRow {
    /// The channel id, or `@login` while no id is known.
    pub key: String,
    pub login: String,
    pub name: String,
    pub avatar: Option<String>,
    #[ts(type = "number")]
    pub secs: u64,
    pub days: u32,
    #[ts(type = "number")]
    pub last_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchCategoryRow {
    /// `None` = "No category".
    pub name: Option<String>,
    #[ts(type = "number")]
    pub secs: u64,
    pub channels: u32,
    #[ts(type = "number")]
    pub last_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchChip {
    pub key: String,
    /// Empty when unknown (never the id).
    pub login: String,
    pub name: String,
    pub avatar: Option<String>,
    #[ts(type = "number")]
    pub secs: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchDayRow {
    pub day: String,
    #[ts(type = "number")]
    pub secs: u64,
    /// Top 4.
    pub channels: Vec<WatchChip>,
    /// Channels past the 4 shown.
    pub more: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchOverview {
    pub totals: WatchTotals,
    #[ts(type = "number")]
    pub range_secs: u64,
    /// 168 values, Monday 00:00 first, local hours.
    #[ts(type = "Array<number>")]
    pub heat: Vec<u64>,
    /// Top 10.
    pub channels: Vec<WatchChannelRow>,
    /// Top 10.
    pub categories: Vec<WatchCategoryRow>,
    /// The last 7 days with watching.
    pub days: Vec<WatchDayRow>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchPiece {
    #[ts(type = "number")]
    pub start_ms: i64,
    #[ts(type = "number")]
    pub end_ms: i64,
    pub kind: WatchKind,
    /// Channel key.
    pub channel: String,
    pub login: String,
    pub name: String,
    pub category: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchGroup {
    pub channel: String,
    pub login: String,
    pub name: String,
    pub avatar: Option<String>,
    pub category: Option<String>,
    #[ts(type = "number")]
    pub secs: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchDay {
    pub day: String,
    #[ts(type = "number")]
    pub secs: u64,
    /// Cut to the day, oldest first.
    pub pieces: Vec<WatchPiece>,
    /// Merged per channel and category, most first.
    pub groups: Vec<WatchGroup>,
    /// Sent that day, every account.
    pub messages: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchMonthBar {
    pub month: String,
    #[ts(type = "number")]
    pub secs: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchStretch {
    #[ts(type = "number")]
    pub secs: u64,
    pub day: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchPart {
    pub from_s: f64,
    pub to_s: f64,
    pub kind: WatchKind,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchResume {
    pub vod_id: Option<String>,
    pub at_s: f64,
    /// Within 30 s of the known end: "Watched to the end".
    pub at_end: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchStreamRow {
    pub key: String,
    pub channel: WatchChannelRow,
    #[ts(type = "number")]
    pub started_ms: i64,
    pub title: Option<String>,
    pub category: Option<String>,
    #[ts(type = "number")]
    pub secs: u64,
    /// The known end: the longest of uptime seen, VOD length and the furthest watched second.
    pub length_s: f64,
    pub parts: Vec<WatchPart>,
    pub resume: Option<WatchResume>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchStreamList {
    pub rows: Vec<WatchStreamRow>,
    pub total: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WatchStreamSort {
    #[default]
    Newest,
    MostWatched,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchAccountCount {
    pub account: String,
    pub login: String,
    pub messages: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchChannelPage {
    pub row: WatchChannelRow,
    #[ts(type = "number")]
    pub all_secs: u64,
    #[ts(type = "number")]
    pub range_secs: u64,
    #[ts(type = "number")]
    pub live_secs: u64,
    #[ts(type = "number")]
    pub vod_secs: u64,
    #[ts(type = "number")]
    pub clip_secs: u64,
    pub days: u32,
    pub longest: Option<WatchStretch>,
    pub first_day: Option<String>,
    /// The last 12 months, oldest first.
    pub months: Vec<WatchMonthBar>,
    #[ts(type = "Array<number>")]
    pub heat: Vec<u64>,
    pub categories: Vec<WatchCategoryRow>,
    /// The latest 20.
    pub streams: Vec<WatchStreamRow>,
    pub chat: Vec<WatchAccountCount>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchCategoryPage {
    pub row: WatchCategoryRow,
    #[ts(type = "number")]
    pub all_secs: u64,
    pub months: Vec<WatchMonthBar>,
    #[ts(type = "Array<number>")]
    pub heat: Vec<u64>,
    pub channels: Vec<WatchChannelRow>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchClipRow {
    pub slug: String,
    pub title: String,
    pub channel_login: String,
    pub channel_name: String,
    pub category: Option<String>,
    pub length_s: f64,
    pub plays: u32,
    #[ts(type = "number")]
    pub secs: u64,
    #[ts(type = "number")]
    pub last_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchDayCount {
    pub day: String,
    pub messages: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchChatChannel {
    pub key: String,
    /// Empty when unknown (never the id).
    pub login: String,
    pub name: String,
    pub avatar: Option<String>,
    pub messages: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchEmote {
    /// `twitch`, `seventv`, `bttv`, `ffz` or `cyextv`.
    pub provider: String,
    pub id: String,
    pub name: String,
    pub uses: u32,
    /// V115-ST24 Whether chat draws it moving: from the month files, else the emote data the
    /// app has loaded; `None` when neither knows (shown still). Twitch: `None`, its file picks.
    pub animated: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchAccountRef {
    pub id: String,
    pub login: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchChat {
    /// Accounts with data.
    pub accounts: Vec<WatchAccountRef>,
    /// The account shown.
    pub account: Option<String>,
    pub messages: u32,
    pub channels: Vec<WatchChatChannel>,
    /// Oldest first.
    pub days: Vec<WatchDayCount>,
    pub busiest: Option<WatchDayCount>,
    /// Top 50.
    pub emotes: Vec<WatchEmote>,
    /// V115-ST25 Messages per weekday and local hour in the range: 168, Monday 00:00 first.
    pub heat: Vec<u32>,
    /// V115-ST25 Messages in the range counted before hours were kept (not in `heat`).
    pub unplaced: u32,
    /// V115-ST25 The first day in the range with hours (`yyyy-mm-dd`).
    pub hours_from: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchMilestone {
    pub id: String,
    pub title: String,
    pub text: String,
    #[ts(type = "number")]
    pub at_ms: i64,
    pub image: Option<String>,
    /// V115-ST22 What it is about, for grouping on the page.
    pub about: WatchAbout,
}

/// V115-ST22 What a milestone is about: its kind (`all`, `streak`, `chatAll`, `channel`,
/// `chatChannel`, `category`), threshold in its own unit, and the channel or category.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchAbout {
    pub kind: String,
    #[ts(type = "number")]
    pub step: u64,
    pub channel: Option<WatchChannelRow>,
    pub category: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchNext {
    pub id: String,
    pub title: String,
    #[ts(type = "number")]
    pub have: u64,
    #[ts(type = "number")]
    pub need: u64,
    /// `secs`, `days` or `messages`.
    pub unit: String,
    pub about: WatchAbout,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchMilestones {
    /// Newest first.
    pub reached: Vec<WatchMilestone>,
    /// The next one of every series, most done first (the page shows the nearest few).
    pub next: Vec<WatchNext>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum WatchDelete {
    All,
    /// Everything from this UTC ms on.
    Since {
        #[ts(type = "number")]
        ms: i64,
    },
    Channel {
        key: String,
    },
}
