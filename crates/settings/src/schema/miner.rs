use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Schema, TabChannel};

/// 1.31 Also the cap of the starred channels (V114-47) and of per-channel switches (V114-53).
pub const MAX_CHANNELS: usize = 500;
/// V110-U68 Campaign ids kept as picked badges.
pub const MAX_PICKED: usize = 100;
/// V116-06 Skipped follows. Was [`MAX_CHANNELS`]: the 501st skip was cut off without a word, so
/// skipping follows A-Z stopped around M. Above any real follow list; a full list says so.
pub const MAX_SKIP: usize = 5_000;

/// The points miner (08). Channels are kept by user id (1.15).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Miner {
    /// D24 Runs whenever the app runs, unless switched off here. V116-24 A new install starts
    /// off until the user turns Mining on; a stored file without the key is from before and
    /// keeps its old meaning (on).
    #[serde(default = "on")]
    pub enabled: bool,
    /// The account that mines; `None` is the default account.
    pub account: Option<String>,
    /// W3
    pub source: MineSource,
    /// 1.31 Your list, in priority order.
    pub channels: Vec<TabChannel>,
    /// W3 Follows the miner leaves out.
    pub skip: Vec<TabChannel>,
    /// V114-47 Starred channels (1.44 "Mine first", no limit of 2 since); the `starred` rule
    /// in `order` says where they go.
    pub starred: Vec<TabChannel>,
    /// V114-47 The 1.44 pair from before: read once into `starred`, never written back.
    #[serde(rename = "first", skip_serializing)]
    #[ts(skip)]
    pub old_first: Option<Vec<TabChannel>>,
    /// Who gets the watch slots, rule by rule. A badge beats them all.
    pub order: Vec<Rule>,
    /// V114-47 Slots the rules leave free go to the rest in list order; off, they stay empty.
    pub fill_slots: bool,
    /// V114-53 Per-channel switches by channel id: only what differs from the global setting.
    pub overrides: BTreeMap<String, ChannelSwitches>,
    pub claim_moments: bool,
    pub join_raids: bool,
    pub claim_drops: bool,
    /// C22 Bonus chests in open tabs too, with each tab's account.
    pub claim_in_tabs: bool,
    /// W1 Streams playing in the app count as watching, like on twitch.tv.
    pub watching_earns: bool,
    /// W2 Spends points on community goals.
    pub goals: bool,
    /// Join the chats of mined channels, e.g. for bots that reward chatters.
    pub chat: ChatPresence,
    pub bets: Bets,
    /// V110-U68 Badge drops: campaigns that give a chat badge for watching. V116-24 Missing in
    /// a stored file: the defaults from before (helper channels on).
    #[serde(default = "Badges::before_v116_24")]
    pub badges: Badges,
}

/// V116-24 What a stored file without the key means: the default from before the change.
fn on() -> bool {
    true
}

impl Default for Miner {
    fn default() -> Self {
        Self {
            // V116-24 Off until the user turns Mining on.
            enabled: false,
            account: None,
            source: MineSource::List,
            channels: Vec::new(),
            skip: Vec::new(),
            starred: Vec::new(),
            old_first: None,
            order: vec![Rule::Streak, Rule::Starred, Rule::Drops],
            fill_slots: true,
            overrides: BTreeMap::new(),
            claim_moments: true,
            join_raids: true,
            claim_drops: true,
            claim_in_tabs: true,
            watching_earns: true,
            goals: false,
            chat: ChatPresence::Never,
            bets: Bets::default(),
            badges: Badges::default(),
        }
    }
}

impl Schema for Miner {
    fn sanitize(&mut self) {
        self.migrate_first();
        let valid = |c: &TabChannel| !c.id.is_empty() && !c.login.is_empty();
        let mut seen = HashSet::new();
        self.channels.retain(|c| valid(c) && seen.insert(c.id.clone()));
        self.channels.truncate(MAX_CHANNELS);
        let mut seen = HashSet::new();
        self.skip.retain(|c| valid(c) && seen.insert(c.id.clone()));
        self.skip.truncate(MAX_SKIP);
        let mut seen = HashSet::new();
        self.starred.retain(|c| valid(c) && seen.insert(c.id.clone()));
        self.starred.truncate(MAX_CHANNELS);
        let mut seen = HashSet::new();
        self.order.retain(|r| seen.insert(*r));
        self.account = self.account.take().filter(|a| !a.is_empty());
        self.bets.sanitize();
        self.badges.sanitize();
        self.overrides.retain(|id, o| !id.is_empty() && !o.is_empty());
        while self.overrides.len() > MAX_CHANNELS {
            self.overrides.pop_last();
        }
    }
}

/// V110-U68 Badge drops. A running badge campaign beats "Mine first" for the watch slots:
/// while a channel that can earn it is live, only that channel is watched.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, rename = "MinerBadges")]
pub struct Badges {
    /// Earn every badge that can be earned by watching; `picked` is then ignored.
    pub auto: bool,
    /// Campaign ids to earn when `auto` is off.
    pub picked: Vec<String>,
    /// Look for live channels that can earn a badge when none in the list can. They are
    /// shown while they are watched and never saved to the list. V116-24 Off for a new
    /// install; a stored file without the key keeps the old meaning (on).
    #[serde(default = "on")]
    pub find_channels: bool,
}

impl Default for Badges {
    fn default() -> Self {
        Self {
            auto: true,
            picked: Vec::new(),
            // V116-24 Only the user's own list unless they turn this on.
            find_channels: false,
        }
    }
}

impl Badges {
    /// V116-24 A stored miner file from before badges: the defaults of that time.
    fn before_v116_24() -> Self {
        Self {
            find_channels: true,
            ..Self::default()
        }
    }

    fn sanitize(&mut self) {
        let mut seen = HashSet::new();
        self.picked.retain(|id| !id.is_empty() && seen.insert(id.clone()));
        self.picked.truncate(MAX_PICKED);
    }

    /// Whether a campaign's badge is wanted.
    pub fn wants(&self, campaign_id: &str) -> bool {
        self.auto || self.picked.iter().any(|p| p == campaign_id)
    }

    /// Forgets picks of campaigns that no longer run. True when any went.
    pub fn retain_running(&mut self, running: &HashSet<String>) -> bool {
        let before = self.picked.len();
        self.picked.retain(|id| running.contains(id));
        self.picked.len() != before
    }

    /// Picks or unpicks one campaign. Returns false when the list is full.
    pub fn pick(&mut self, campaign_id: &str, on: bool) -> bool {
        self.picked.retain(|p| p != campaign_id);
        if !on {
            return true;
        }
        if campaign_id.is_empty() || self.picked.len() >= MAX_PICKED {
            return false;
        }
        self.picked.push(campaign_id.to_owned());
        true
    }
}

impl Miner {
    /// V114-47 A file from before stars: its "Mine first" pair becomes starred, and the
    /// `starred` rule goes to the front of the order, so nothing changes until the user moves it.
    fn migrate_first(&mut self) {
        let Some(old) = self.old_first.take() else {
            return;
        };
        for c in old {
            if !self.starred.iter().any(|s| s.id == c.id) {
                self.starred.push(c);
            }
        }
        if !self.order.contains(&Rule::Starred) {
            self.order.insert(0, Rule::Starred);
        }
    }

    /// V114-47 Stars or unstars a channel. False when the stars are full.
    pub fn star(&mut self, c: TabChannel, on: bool) -> bool {
        let had = self.starred.iter().any(|s| s.id == c.id);
        if !on {
            self.starred.retain(|s| s.id != c.id);
            return true;
        }
        if had {
            return true;
        }
        if self.starred.len() >= MAX_CHANNELS {
            return false;
        }
        self.starred.push(c);
        true
    }

    pub fn is_starred(&self, id: &str) -> bool {
        self.starred.iter().any(|s| s.id == id)
    }

    /// V114-53 A channel's switches: its overrides over the global settings.
    pub fn switches(&self, id: &str) -> Switches {
        let o = self.overrides.get(id);
        let pick = |v: Option<bool>, global: bool| v.unwrap_or(global);
        Switches {
            raids: pick(o.and_then(|o| o.raids), self.join_raids),
            drops: pick(o.and_then(|o| o.drops), self.claim_drops),
            moments: pick(o.and_then(|o| o.moments), self.claim_moments),
            streak: pick(o.and_then(|o| o.streak), true),
            chat: o.and_then(|o| o.chat).unwrap_or(self.chat),
        }
    }

    /// V114-53 Drops are on for some channel: the global switch, or an override that turns
    /// them on for one. Drop status is read and claimed on that.
    pub fn any_drops(&self) -> bool {
        self.claim_drops || self.overrides.values().any(|o| o.drops == Some(true))
    }

    /// V114-53 Sets a channel's overrides exactly as sent: `Some` stays (even when it equals
    /// the global value, so the choice doesn't follow the global later), `None` inherits. An
    /// entry with nothing set is removed. False when the overrides are full.
    pub fn set_switches(&mut self, id: &str, o: ChannelSwitches) -> bool {
        let keep = o;
        if id.is_empty() {
            return false;
        }
        if keep.is_empty() {
            self.overrides.remove(id);
            return true;
        }
        if !self.overrides.contains_key(id) && self.overrides.len() >= MAX_CHANNELS {
            return false;
        }
        self.overrides.insert(id.to_owned(), keep);
        true
    }

    /// V116-06 Skips a follow (W3) or takes it back. False when the skip list is full: nothing
    /// is cut off, the caller says so.
    pub fn skip_follow(&mut self, c: TabChannel, on: bool) -> bool {
        if !on {
            self.skip.retain(|x| x.id != c.id);
            return true;
        }
        if self.skip.iter().any(|x| x.id == c.id) {
            return true;
        }
        if c.id.is_empty() || c.login.is_empty() || self.skip.len() >= MAX_SKIP {
            return false;
        }
        self.skip.push(c);
        true
    }

    /// V116-07 Your follows take part ("Use my follows"): [`MineSource::Follows`] or
    /// [`MineSource::ListAndFollows`].
    pub fn uses_follows(&self) -> bool {
        self.source != MineSource::List
    }

    /// 1.34 Adds a channel at the bottom of the list.
    pub fn add(&mut self, c: TabChannel) -> bool {
        if self.channels.iter().any(|x| x.id == c.id) {
            return false;
        }
        self.skip.retain(|x| x.id != c.id);
        self.channels.push(c);
        true
    }

    pub fn remove(&mut self, id: &str) {
        self.channels.retain(|c| c.id != id);
        self.starred.retain(|c| c.id != id);
        // V114-53 Its switches go with it.
        self.overrides.remove(id);
    }
}

/// V114-53 One channel's switches; `None` follows the global setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, rename = "MinerChannelSwitches")]
pub struct ChannelSwitches {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub raids: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub drops: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub moments: Option<bool>,
    /// Off: never picked for a watch streak (rules `streak`, `longestStreak`, streak breaks).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub streak: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub chat: Option<ChatPresence>,
}

impl ChannelSwitches {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// V114-53 A channel's switches with the global settings filled in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switches {
    pub raids: bool,
    pub drops: bool,
    pub moments: bool,
    pub streak: bool,
    pub chat: ChatPresence,
}

/// W3
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MineSource {
    /// 1.31 Only your list: no follow is ever mined.
    #[default]
    List,
    /// Every channel the account follows, A-Z, minus `skip`; your list isn't used. The choice
    /// from before V116-07, kept as it was for the files that have it.
    Follows,
    /// V116-07 Your list in its order, then your follows A-Z minus `skip` ("Use my follows").
    ListAndFollows,
}

/// What takes a watch slot before the rest (the reference script's priorities).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "MinerRule")]
pub enum Rule {
    /// V114-47 Starred channels, in list order.
    Starred,
    /// A watch streak not earned yet this stream; streams partly watched first.
    Streak,
    /// V114-47 Channels with a watch streak (Twitch's count above 0), longest first.
    LongestStreak,
    /// The channel has drops running.
    Drops,
    /// More points per minute, e.g. as a sub.
    Multiplier,
    /// Fewest points first.
    FewestPoints,
    /// Most points first.
    MostPoints,
    /// V114-47 The list order.
    ListOrder,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ChatPresence {
    #[default]
    Never,
    /// While the channel is live.
    Live,
    Always,
}

/// Betting on predictions with points. Off by default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Bets {
    pub enabled: bool,
    pub strategy: Strategy,
    /// `Strategy::Outcome`: which outcome, from 1.
    pub outcome: u8,
    /// Share of the balance to bet, in percent.
    pub percent: u8,
    /// `Strategy::Smart`: below this gap between the two sides' voters (percent), bet on
    /// the underdog; above it, with the most voters.
    pub gap: u8,
    #[ts(type = "number")]
    pub max_points: u64,
    /// No bets while the balance is at or under this.
    #[ts(type = "number")]
    pub keep: u64,
    /// Never bet more than the biggest bet on that side (minus a few points).
    pub stealth: bool,
    pub delay_mode: DelayMode,
    /// Seconds, or percent of the window for `DelayMode::Percent`.
    pub delay: u32,
    pub filter: BetFilter,
}

impl Default for Bets {
    fn default() -> Self {
        Self {
            enabled: false,
            strategy: Strategy::Smart,
            outcome: 1,
            percent: 5,
            gap: 20,
            max_points: 50_000,
            keep: 0,
            stealth: false,
            delay_mode: DelayMode::BeforeEnd,
            delay: 6,
            filter: BetFilter::default(),
        }
    }
}

impl Bets {
    fn sanitize(&mut self) {
        self.outcome = self.outcome.clamp(1, 10);
        self.percent = self.percent.clamp(1, 100);
        self.gap = self.gap.min(100);
        self.max_points = self.max_points.max(10);
        self.delay = match self.delay_mode {
            DelayMode::Percent => self.delay.min(100),
            _ => self.delay.min(1800),
        };
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Strategy {
    /// Most voters, unless the two sides are close: then the underdog.
    #[default]
    Smart,
    MostVoted,
    /// The side with the best payout.
    HighOdds,
    /// The side with the most points on it.
    MostPoints,
    /// The side the biggest single bet is on.
    SmartMoney,
    /// Always the same outcome.
    Outcome,
    /// V114-52 The side with the fewest points, of those with voters.
    Underdog,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DelayMode {
    /// `delay` seconds after the prediction opens.
    AfterStart,
    /// `delay` seconds before it closes.
    #[default]
    BeforeEnd,
    /// At `delay` percent of the window.
    Percent,
}

/// Bet only when this holds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct BetFilter {
    pub by: FilterBy,
    pub cmp: FilterCmp,
    pub value: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FilterBy {
    #[default]
    None,
    /// Voters on both sides.
    TotalUsers,
    /// Points on both sides.
    TotalPoints,
    /// Voters on the chosen side.
    ChosenUsers,
    /// Points on the chosen side.
    ChosenPoints,
    /// The chosen side's payout, e.g. 2.5.
    Odds,
    /// Biggest single bet on the chosen side.
    TopPoints,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FilterCmp {
    #[default]
    Above,
    AtLeast,
    Below,
    AtMost,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(id: &str) -> TabChannel {
        TabChannel {
            id: id.into(),
            login: format!("c{id}"),
            name: format!("C{id}"),
        }
    }

    #[test]
    fn v114_47_stars_have_no_limit_of_two() {
        let mut m = Miner::default();
        for i in 0..5 {
            assert!(m.star(ch(&i.to_string()), true));
        }
        assert!(m.star(ch("1"), true));
        assert_eq!(m.starred.len(), 5);
        assert!(m.is_starred("4"));
        assert!(m.star(ch("4"), false) && !m.is_starred("4"));
        m.starred = (0..MAX_CHANNELS).map(|i| ch(&format!("{i}0"))).collect();
        assert!(!m.star(ch("new"), true));
    }

    #[test]
    fn v114_47_old_first_becomes_starred_at_the_front_of_the_order() {
        let old = r#"{"first":[{"id":"1","login":"c1","name":"C1"}],"order":["streak","drops"],
            "channels":[{"id":"1","login":"c1","name":"C1"},{"id":"2","login":"c2","name":"C2"}]}"#;
        let mut m: Miner = serde_json::from_str(old).unwrap();
        m.sanitize();
        assert_eq!(m.starred, [ch("1")]);
        assert_eq!(m.order, [Rule::Starred, Rule::Streak, Rule::Drops]);
        // Written back without `first`; read again, nothing moves.
        let json = serde_json::to_value(&m).unwrap();
        assert!(json.get("first").is_none() && json.get("starred").is_some());
        let mut again: Miner = serde_json::from_value(json).unwrap();
        again.sanitize();
        assert_eq!(again, m);
        // The user took the rule out later: it stays out.
        let mut moved = m.clone();
        moved.order = vec![Rule::Streak];
        let mut back: Miner = serde_json::from_value(serde_json::to_value(&moved).unwrap()).unwrap();
        back.sanitize();
        assert_eq!(back.order, [Rule::Streak]);
        // An empty pair still gets the rule in front.
        let mut empty: Miner = serde_json::from_str(r#"{"first":[],"order":["drops"]}"#).unwrap();
        empty.sanitize();
        assert_eq!(empty.order, [Rule::Starred, Rule::Drops]);
        assert!(empty.starred.is_empty());
    }

    #[test]
    fn v114_47_new_installs_get_streak_starred_drops_and_fill() {
        let m = Miner::default();
        assert_eq!(m.order, [Rule::Streak, Rule::Starred, Rule::Drops]);
        assert!(m.fill_slots);
        let mut f: Miner = serde_json::from_str("{}").unwrap();
        f.sanitize();
        assert_eq!(f.order, [Rule::Streak, Rule::Starred, Rule::Drops]);
    }

    #[test]
    fn v114_53_switches_inherit_override_and_drop_what_matches() {
        let mut m = Miner::default();
        let s = m.switches("1");
        assert_eq!(
            (s.raids, s.drops, s.moments, s.streak, s.chat),
            (true, true, true, true, ChatPresence::Never)
        );
        let want = ChannelSwitches {
            raids: Some(false),
            drops: Some(true),
            streak: Some(false),
            chat: Some(ChatPresence::Live),
            ..ChannelSwitches::default()
        };
        assert!(m.set_switches("1", want));
        // `drops: true` is the global value already: kept as set.
        assert_eq!(m.overrides["1"].drops, Some(true));
        let s = m.switches("1");
        assert_eq!(
            (s.raids, s.drops, s.streak, s.chat),
            (false, true, false, ChatPresence::Live)
        );
        // The global setting moves; the override still wins, the inherited one follows.
        m.claim_drops = false;
        m.join_raids = false;
        assert_eq!((m.switches("1").drops, m.switches("1").raids), (true, false));
        assert!(m.set_switches("1", ChannelSwitches::default()));
        assert!(m.overrides.is_empty());
        // Removed with the channel.
        m.set_switches("2", want);
        m.channels.push(ch("2"));
        m.remove("2");
        assert!(m.overrides.is_empty());
        assert!(!m.set_switches("", want));
    }

    #[test]
    fn v114_53_drops_on_for_one_channel_counts_with_the_global_setting_off() {
        let mut m = Miner::default();
        assert!(m.any_drops());
        m.claim_drops = false;
        assert!(!m.any_drops());
        let off = ChannelSwitches {
            drops: Some(false),
            ..ChannelSwitches::default()
        };
        m.set_switches("1", off);
        assert!(!m.any_drops());
        m.set_switches("2", ChannelSwitches { drops: Some(true), ..ChannelSwitches::default() });
        assert!(m.any_drops() && m.switches("2").drops && !m.switches("1").drops);
    }

    #[test]
    fn v114_53_explicit_values_equal_to_the_global_one_are_kept() {
        let mut m = Miner::default();
        let same = ChannelSwitches {
            raids: Some(m.join_raids),
            streak: Some(true),
            ..ChannelSwitches::default()
        };
        assert!(m.set_switches("1", same));
        assert_eq!(m.overrides["1"], same);
        // It stays when the global setting moves: the choice doesn't snap back to Default.
        m.join_raids = !m.join_raids;
        assert_eq!(m.switches("1").raids, !m.join_raids);
    }

    #[test]
    fn v114_53_switches_are_capped_and_empty_ones_dropped() {
        let mut m = Miner::default();
        let off = ChannelSwitches {
            moments: Some(false),
            ..ChannelSwitches::default()
        };
        for i in 0..MAX_CHANNELS {
            assert!(m.set_switches(&i.to_string(), off));
        }
        assert!(!m.set_switches("one more", off));
        assert!(m.set_switches("3", off));
        m.overrides.insert("x".into(), ChannelSwitches::default());
        m.overrides.insert("y".into(), off);
        m.sanitize();
        assert_eq!(m.overrides.len(), MAX_CHANNELS);
        assert!(!m.overrides.contains_key("x"));
        // Only what's set is written.
        let json = serde_json::to_string(&off).unwrap();
        assert_eq!(json, r#"{"moments":false}"#);
    }

    #[test]
    fn sanitize_dedupes_and_clamps() {
        let mut m = Miner {
            channels: vec![ch("1"), ch("1"), TabChannel::default(), ch("2")],
            starred: vec![ch("1"), ch("1"), ch("3")],
            order: vec![Rule::Streak, Rule::Streak, Rule::Drops],
            account: Some(String::new()),
            ..Miner::default()
        };
        m.bets.percent = 0;
        m.bets.delay_mode = DelayMode::Percent;
        m.bets.delay = 400;
        m.sanitize();
        assert_eq!(m.channels.len(), 2);
        assert_eq!(m.starred.len(), 2);
        assert_eq!(m.order, [Rule::Streak, Rule::Drops]);
        assert_eq!((m.account, m.bets.percent, m.bets.delay), (None, 1, 100));
    }

    /// V116-06 1.100 follows, 600 skipped from A on: every skip is kept (it stopped at 500,
    /// around M), through a save and a read; a full list refuses and keeps what it has.
    #[test]
    fn v116_06_hundreds_of_skips_are_all_kept() {
        let mut m = Miner {
            source: MineSource::Follows,
            ..Miner::default()
        };
        let follows: Vec<TabChannel> = (0..1_100).map(|i| ch(&format!("{i:04}"))).collect();
        for f in &follows[..600] {
            assert!(m.skip_follow(f.clone(), true));
        }
        let json = serde_json::to_value(&m).unwrap();
        let mut back: Miner = serde_json::from_value(json).unwrap();
        back.sanitize();
        assert_eq!(back.skip.len(), 600);
        assert_eq!(back.skip[599], follows[599]);
        // Twice is once; taking one back works anywhere in the list.
        assert!(back.skip_follow(follows[10].clone(), true));
        assert_eq!(back.skip.len(), 600);
        assert!(back.skip_follow(follows[10].clone(), false));
        assert_eq!(back.skip.len(), 599);
        // Full: refused, not cut off.
        back.skip = (0..MAX_SKIP).map(|i| ch(&format!("s{i}"))).collect();
        assert!(!back.skip_follow(ch("one more"), true));
        assert_eq!(back.skip.len(), MAX_SKIP);
        back.skip.push(ch("over"));
        back.sanitize();
        assert_eq!(back.skip.len(), MAX_SKIP);
    }

    #[test]
    fn v116_07_follows_take_part_unless_the_list_is_the_source() {
        let mut m = Miner::default();
        assert!(!m.uses_follows());
        m.source = MineSource::Follows;
        assert!(m.uses_follows());
        m.source = MineSource::ListAndFollows;
        assert!(m.uses_follows());
        let f: Miner = serde_json::from_str(r#"{"source":"listAndFollows"}"#).unwrap();
        assert_eq!(f.source, MineSource::ListAndFollows);
        let old: Miner = serde_json::from_str(r#"{"source":"follows"}"#).unwrap();
        assert_eq!(old.source, MineSource::Follows);
    }

    #[test]
    fn adding_takes_it_off_the_skip_list() {
        let mut m = Miner {
            skip: vec![ch("1")],
            ..Miner::default()
        };
        assert!(m.add(ch("1")));
        assert!(!m.add(ch("1")));
        assert!(m.skip.is_empty());
        m.star(ch("1"), true);
        m.remove("1");
        assert!(m.channels.is_empty() && m.starred.is_empty());
    }

    #[test]
    fn badges_default_to_auto_and_sanitize() {
        let m = Miner::default();
        // V116-24 Helper channels off for a new install.
        assert!(m.badges.auto && !m.badges.find_channels && m.badges.picked.is_empty());
        let mut b = Badges {
            picked: vec!["a".into(), "".into(), "a".into(), "b".into()],
            ..Badges::default()
        };
        b.sanitize();
        assert_eq!(b.picked, ["a", "b"]);
        b.picked = (0..150).map(|i| i.to_string()).collect();
        b.sanitize();
        assert_eq!(b.picked.len(), MAX_PICKED);
    }

    #[test]
    fn badges_pick_and_want() {
        let mut b = Badges {
            auto: false,
            ..Badges::default()
        };
        assert!(!b.wants("x"));
        assert!(b.pick("x", true) && b.pick("x", true));
        assert_eq!(b.picked, ["x"]);
        assert!(b.wants("x") && !b.wants("y"));
        assert!(b.pick("x", false) && b.picked.is_empty());
        assert!(!b.pick("", true));
        for i in 0..MAX_PICKED {
            assert!(b.pick(&i.to_string(), true));
        }
        assert!(!b.pick("one more", true));
        b.auto = true;
        assert!(b.wants("anything"));
        let running: HashSet<String> = ["3".to_owned()].into();
        assert!(b.retain_running(&running));
        assert_eq!(b.picked, ["3"]);
        assert!(!b.retain_running(&running));
    }

    #[test]
    fn old_files_get_defaults() {
        let m: Miner = serde_json::from_str("{}").unwrap();
        assert!(m.enabled && m.watching_earns && !m.bets.enabled && !m.goals);
        assert_eq!(m.order, [Rule::Streak, Rule::Starred, Rule::Drops]);
        // Files from before badges have none of it: the defaults of that time.
        assert_eq!(m.badges, Badges::before_v116_24());
        assert!(m.badges.find_channels);
        let m: Miner = serde_json::from_str(r#"{"badges":{"picked":["a"]}}"#).unwrap();
        assert!(m.badges.auto && m.badges.picked == ["a"] && m.badges.find_channels);
    }

    /// V116-24 A new install starts with Mining and helper channels off; stored values stay.
    #[test]
    fn v116_24_new_installs_start_off_and_stored_files_keep_their_values() {
        let m = Miner::default();
        assert!(!m.enabled && !m.badges.find_channels);
        // Round trip of the new defaults keeps them off (what a new install writes).
        let back: Miner = serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
        assert!(!back.enabled && !back.badges.find_channels);
        for (json, enabled, find) in [
            (r#"{"enabled":true,"badges":{"findChannels":true}}"#, true, true),
            (r#"{"enabled":false,"badges":{"findChannels":false}}"#, false, false),
            (r#"{"enabled":false}"#, false, true),
            (r#"{"badges":{"auto":false}}"#, true, true),
            (r#"{"badges":{"findChannels":false}}"#, true, false),
        ] {
            let m: Miner = serde_json::from_str(json).unwrap();
            assert_eq!((m.enabled, m.badges.find_channels), (enabled, find), "{json}");
        }
    }
}
