//! V115-ST4 Watch stats (15). Everything it counts stays on this PC; this file holds only the
//! switches, never the data (that lives in `<config>\stats\`).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Schema, TabChannel};

/// "Channels not counted" cap.
pub const MAX_EXCLUDED: usize = 500;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, rename = "StatsSettings")]
pub struct Stats {
    /// Off until the user turns it on: nothing is counted, written or kept in memory.
    pub enabled: bool,
    pub watch_time: bool,
    /// Media from/to of each piece, for the parts bar and Continue in VOD.
    pub stream_parts: bool,
    /// Messages sent and emote uses, per account. Never the text.
    pub chat: bool,
    pub milestones: MilestoneShow,
    /// A stream that isn't visible counts while it can be heard.
    pub count_heard: bool,
    pub count_vods: bool,
    pub count_clips: bool,
    pub keep: KeepFor,
    /// Nothing is counted for these, chat included. Matched by id, else by login.
    pub excluded: Vec<TabChannel>,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            enabled: false,
            watch_time: true,
            stream_parts: true,
            chat: true,
            milestones: MilestoneShow::Card,
            count_heard: true,
            count_vods: true,
            count_clips: true,
            keep: KeepFor::Forever,
            excluded: Vec::new(),
        }
    }
}

impl Stats {
    /// V115-ST2 By id when both sides have one, else by login.
    pub fn excludes(&self, id: Option<&str>, login: &str) -> bool {
        let id = id.filter(|i| !i.is_empty());
        self.excluded.iter().any(|c| match id {
            Some(id) if !c.id.is_empty() => c.id == id,
            _ => !login.is_empty() && c.login.eq_ignore_ascii_case(login),
        })
    }
}

impl Schema for Stats {
    fn sanitize(&mut self) {
        let mut seen = HashSet::new();
        self.excluded.retain(|c| {
            let key = if c.id.is_empty() { format!("@{}", c.login.to_ascii_lowercase()) } else { c.id.clone() };
            !c.login.is_empty() && seen.insert(key)
        });
        self.excluded.truncate(MAX_EXCLUDED);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "StatsMilestones")]
pub enum MilestoneShow {
    /// A corner card, and the page.
    #[default]
    Card,
    Page,
    /// Also hides the page.
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "StatsKeep")]
pub enum KeepFor {
    #[default]
    Forever,
    Years5,
    Years2,
    Year1,
}

impl KeepFor {
    /// Whole years kept before the current one's months; `None` keeps everything.
    pub fn years(self) -> Option<i32> {
        match self {
            KeepFor::Forever => None,
            KeepFor::Years5 => Some(5),
            KeepFor::Years2 => Some(2),
            KeepFor::Year1 => Some(1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(id: &str, login: &str) -> TabChannel {
        TabChannel { id: id.into(), login: login.into(), name: login.into() }
    }

    #[test]
    fn off_by_default_and_everything_else_on() {
        let s = Stats::default();
        assert!(!s.enabled);
        assert!(s.watch_time && s.stream_parts && s.chat && s.count_heard && s.count_vods && s.count_clips);
        assert_eq!(s.keep, KeepFor::Forever);
        assert_eq!(s.milestones, MilestoneShow::Card);
    }

    #[test]
    fn excluded_dedupes_and_caps() {
        let mut s = Stats {
            excluded: vec![ch("1", "a"), ch("1", "a2"), ch("", "b"), ch("", "B"), ch("2", "")],
            ..Stats::default()
        };
        s.sanitize();
        assert_eq!(s.excluded, vec![ch("1", "a"), ch("", "b")]);
        s.excluded = (0..MAX_EXCLUDED + 5).map(|i| ch(&i.to_string(), "x")).collect();
        s.sanitize();
        assert_eq!(s.excluded.len(), MAX_EXCLUDED);
    }

    #[test]
    fn excludes_by_id_else_login() {
        let s = Stats { excluded: vec![ch("1", "a"), ch("", "b")], ..Stats::default() };
        assert!(s.excludes(Some("1"), "renamed"));
        assert!(!s.excludes(Some("9"), "a"));
        assert!(s.excludes(None, "A"));
        assert!(s.excludes(Some("7"), "b"));
        assert!(!s.excludes(None, "c"));
    }
}
