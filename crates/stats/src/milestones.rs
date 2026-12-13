//! V115-ST12 Milestones: thresholds, crossings, the next ones up and their texts. Each fires
//! once (`milestones.json`); the first check of a run (or after turning on, or after a
//! delete) marks passed ones without a card.

use std::collections::BTreeMap;

use cyex_core::number::grouped;
use time::Date;

use crate::clock::{self, Offset};
use crate::model::{WatchAbout, WatchMilestone, WatchNext};
use crate::side::Names;
use crate::totals::Totals;

const ALL_H: [u64; 9] = [10, 50, 100, 250, 500, 1_000, 2_500, 5_000, 10_000];
const CHANNEL_H: [u64; 8] = [10, 25, 50, 100, 250, 500, 1_000, 2_500];
const CATEGORY_H: [u64; 6] = [10, 50, 100, 250, 500, 1_000];
const STREAK_D: [u64; 4] = [7, 30, 100, 365];
const CHAT_CHANNEL: [u64; 3] = [100, 1_000, 10_000];
const CHAT_ALL: [u64; 3] = [1_000, 10_000, 100_000];
const HOUR_S: u64 = 3_600;

/// One series' state: how far, and its thresholds in the same unit.
struct Series<'a> {
    /// Id up to the threshold.
    base: String,
    /// Id after the threshold (`h`, `d` or nothing).
    unit: &'a str,
    have: u64,
    /// Thresholds in the series' own words (hours, days, messages).
    steps: &'a [u64],
    /// Hours are compared in seconds.
    scale: u64,
}

fn series<'a>(t: &'a Totals, today: Date) -> Vec<Series<'a>> {
    let secs = |ms: i64| u64::try_from(ms / 1000).unwrap_or(0);
    let mut out = vec![
        Series { base: "all:".into(), unit: "h", have: secs(t.all_ms), steps: &ALL_H, scale: HOUR_S },
        Series { base: "streak:".into(), unit: "d", have: u64::from(t.streak(today).0), steps: &STREAK_D, scale: 1 },
    ];
    for (c, ct) in &t.channels {
        out.push(Series { base: format!("channel:{c}:"), unit: "h", have: secs(ct.ms), steps: &CHANNEL_H, scale: HOUR_S });
    }
    for (g, ms) in &t.categories {
        out.push(Series { base: format!("category:{g}:"), unit: "h", have: secs(*ms), steps: &CATEGORY_H, scale: HOUR_S });
    }
    for (a, ct) in &t.chat {
        out.push(Series { base: format!("chat:{a}:all:"), unit: "", have: ct.all, steps: &CHAT_ALL, scale: 1 });
        for (c, n) in &ct.channels {
            out.push(Series { base: format!("chat:{a}:channel:{c}:"), unit: "", have: *n, steps: &CHAT_CHANNEL, scale: 1 });
        }
    }
    out
}

/// Marks what the totals have passed. Returns the ids new now, oldest threshold first.
pub fn check(t: &Totals, reached: &mut BTreeMap<String, i64>, now_ms: i64, today: Date) -> Vec<String> {
    let mut fresh = Vec::new();
    for s in series(t, today) {
        for step in s.steps.iter().filter(|n| s.have >= *n * s.scale) {
            let id = format!("{}{step}{}", s.base, s.unit);
            if !reached.contains_key(&id) {
                reached.insert(id.clone(), now_ms);
                fresh.push(id);
            }
        }
    }
    fresh
}

/// The next one of every series, most done first (V115-ST22: the page groups them and shows
/// the nearest few of each group).
pub fn next(t: &Totals, reached: &BTreeMap<String, i64>, today: Date, names: &Names) -> Vec<WatchNext> {
    let mut out: Vec<(f64, WatchNext)> = series(t, today)
        .into_iter()
        .filter(|s| s.have > 0)
        .filter_map(|s| {
            let step = *s.steps.iter().find(|n| !reached.contains_key(&format!("{}{n}{}", s.base, s.unit)) && s.have < **n * s.scale)?;
            let id = format!("{}{step}{}", s.base, s.unit);
            let need = step * s.scale;
            let unit = match s.unit {
                "h" => "secs",
                "d" => "days",
                _ => "messages",
            };
            let title = title(&id, names)?;
            let about = about(&id, names)?;
            Some((s.have as f64 / need as f64, WatchNext { id, title, have: s.have, need, unit: unit.into(), about }))
        })
        .collect();
    out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    out.into_iter().map(|(_, n)| n).collect()
}

/// What an id is.
#[derive(Debug, PartialEq, Eq)]
pub enum Kind<'a> {
    All(u64),
    Channel(&'a str, u64),
    Category(&'a str, u64),
    Streak(u64),
    ChatChannel(&'a str, &'a str, u64),
    ChatAll(&'a str, u64),
}

pub fn parse(id: &str) -> Option<Kind<'_>> {
    let hours = |s: &str| s.strip_suffix('h')?.parse().ok();
    if let Some(rest) = id.strip_prefix("all:") {
        return Some(Kind::All(hours(rest)?));
    }
    if let Some(rest) = id.strip_prefix("streak:") {
        return Some(Kind::Streak(rest.strip_suffix('d')?.parse().ok()?));
    }
    if let Some(rest) = id.strip_prefix("channel:") {
        let (c, n) = rest.rsplit_once(':')?;
        return Some(Kind::Channel(c, hours(n)?));
    }
    if let Some(rest) = id.strip_prefix("category:") {
        let (g, n) = rest.rsplit_once(':')?;
        return Some(Kind::Category(g, hours(n)?));
    }
    let rest = id.strip_prefix("chat:")?;
    let (account, rest) = rest.split_once(':')?;
    if let Some(n) = rest.strip_prefix("all:") {
        return Some(Kind::ChatAll(account, n.parse().ok()?));
    }
    let (c, n) = rest.strip_prefix("channel:")?.rsplit_once(':')?;
    Some(Kind::ChatChannel(account, c, n.parse().ok()?))
}

/// The channel a milestone is about.
pub fn channel_of(id: &str) -> Option<&str> {
    match parse(id)? {
        Kind::Channel(c, _) | Kind::ChatChannel(_, c, _) => Some(c),
        _ => None,
    }
}

/// V115-ST21 A channel as titles show it; never its id.
fn shown(names: &Names, c: &str) -> String {
    names.shown(c).unwrap_or_else(|| "a channel".into())
}

pub fn title(id: &str, names: &Names) -> Option<String> {
    Some(match parse(id)? {
        Kind::All(n) => format!("{} hours watched", grouped(n)),
        Kind::Channel(c, n) => format!("{} hours with {}", grouped(n), shown(names, c)),
        Kind::Category(g, n) => format!("{} hours of {g}", grouped(n)),
        Kind::Streak(n) => format!("{} days in a row", grouped(n)),
        Kind::ChatChannel(_, c, n) => format!("{} messages in {}'s chat", grouped(n), shown(names, c)),
        Kind::ChatAll(_, n) => format!("{} messages sent", grouped(n)),
    })
}

/// V115-ST22 Kind, threshold and channel or category, for the page's groups.
pub fn about(id: &str, names: &Names) -> Option<WatchAbout> {
    let channel = |c: &str| Some(crate::query::channel_ref(c, names));
    Some(match parse(id)? {
        Kind::All(n) => WatchAbout { kind: "all".into(), step: n, ..WatchAbout::default() },
        Kind::Streak(n) => WatchAbout { kind: "streak".into(), step: n, ..WatchAbout::default() },
        Kind::ChatAll(_, n) => WatchAbout { kind: "chatAll".into(), step: n, ..WatchAbout::default() },
        Kind::Channel(c, n) => WatchAbout { kind: "channel".into(), step: n, channel: channel(c), category: None },
        Kind::ChatChannel(_, c, n) => WatchAbout { kind: "chatChannel".into(), step: n, channel: channel(c), category: None },
        Kind::Category(g, n) => WatchAbout { kind: "category".into(), step: n, channel: None, category: Some(g.to_owned()) },
    })
}

/// The card and page row: title, the date line and the channel's picture.
pub fn describe(id: &str, at_ms: i64, names: &Names, since: Option<Date>, t: &Totals, off: &Offset) -> Option<WatchMilestone> {
    let kind = parse(id)?;
    let channel_first = |c: &str| t.channels.get(c).map(|ct| clock::local_day(ct.first, off));
    let text = match kind {
        Kind::Streak(n) => {
            let from = clock::local_day(at_ms, off).checked_sub(time::Duration::days(i64::try_from(n).ok()? - 1))?;
            format!("Watched every day since {}", clock::ui_day(from))
        }
        Kind::Channel(c, _) | Kind::ChatChannel(_, c, _) => {
            channel_first(c).or(since).map(|d| format!("Since {}", clock::ui_day(d))).unwrap_or_default()
        }
        _ => since.map(|d| format!("Since {}", clock::ui_day(d))).unwrap_or_default(),
    };
    let image = channel_of(id).and_then(|c| names.channels.get(c)).and_then(|n| n.avatar.clone());
    Some(WatchMilestone { id: id.to_owned(), title: title(id, names)?, text, at_ms, image, about: about(id, names)? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::parse_day;
    use crate::side::Name;
    use crate::totals::{ChannelTotal, ChatTotal};

    fn names() -> Names {
        let mut n = Names::default();
        n.channels.insert("1".into(), Name { login: "xqc".into(), name: "xQc".into(), avatar: Some("https://a/x.png".into()), seen: 0 });
        n
    }

    fn totals(hours: i64) -> Totals {
        let mut t = Totals { all_ms: hours * 3_600_000, ..Totals::default() };
        t.channels.insert("1".into(), ChannelTotal { ms: hours * 3_600_000, first: 0, last: 0 });
        t.categories.insert("Just Chatting".into(), hours * 3_600_000);
        t
    }

    #[test]
    fn crossing_fires_once() {
        let today = parse_day("2026-12-13").unwrap();
        let mut reached = BTreeMap::new();
        assert!(check(&totals(9), &mut reached, 1, today).is_empty());
        let fresh = check(&totals(10), &mut reached, 2, today);
        assert_eq!(fresh, vec!["all:10h", "channel:1:10h", "category:Just Chatting:10h"]);
        assert!(check(&totals(11), &mut reached, 3, today).is_empty());
        assert_eq!(reached["all:10h"], 2);
    }

    #[test]
    fn texts() {
        let n = names();
        assert_eq!(title("all:1000h", &n).unwrap(), "1.000 hours watched");
        assert_eq!(title("channel:1:100h", &n).unwrap(), "100 hours with xQc");
        assert_eq!(title("category:Just Chatting:50h", &n).unwrap(), "50 hours of Just Chatting");
        assert_eq!(title("streak:7d", &n).unwrap(), "7 days in a row");
        assert_eq!(title("chat:55:channel:1:1000", &n).unwrap(), "1.000 messages in xQc's chat");
        assert_eq!(title("chat:55:all:10000", &n).unwrap(), "10.000 messages sent");
        // V115-ST21 Never the id; the login with a different display name in brackets.
        assert_eq!(title("chat:55:channel:999:100", &n).unwrap(), "100 messages in a channel's chat");
        let mut renamed = names();
        renamed.learn("1", "xiaoyou", "小有");
        assert_eq!(title("channel:1:10h", &renamed).unwrap(), "10 hours with xiaoyou (小有)");
        let a = about("category:Just Chatting:50h", &n).unwrap();
        assert_eq!((a.kind.as_str(), a.step, a.category.as_deref()), ("category", 50, Some("Just Chatting")));
        let utc = |_| 0;
        let at = 1_797_148_800_000; // 2026-12-13
        let since = parse_day("2026-12-01");
        let m = describe("streak:7d", at, &n, since, &Totals::default(), &utc).unwrap();
        assert_eq!(m.text, "Watched every day since 2026/12/07");
        let m = describe("all:10h", at, &n, since, &Totals::default(), &utc).unwrap();
        assert_eq!((m.text.as_str(), m.image), ("Since 2026/12/01", None));
        let m = describe("channel:1:10h", at, &n, since, &totals(10), &utc).unwrap();
        assert_eq!((m.text.as_str(), m.image.as_deref()), ("Since 1970/01/01", Some("https://a/x.png")));
    }

    #[test]
    fn next_up_nearest_first() {
        let today = parse_day("2026-12-13").unwrap();
        let mut t = totals(9);
        t.chat.insert("55".into(), ChatTotal { all: 10, channels: [("1".to_owned(), 99)].into_iter().collect() });
        let next = next(&t, &BTreeMap::new(), today, &names());
        assert_eq!(next[0].id, "chat:55:channel:1:100");
        assert_eq!((next[0].have, next[0].need, next[0].unit.as_str()), (99, 100, "messages"));
        assert_eq!(next[1].need, 36_000);
        assert_eq!(next[0].about.kind, "chatChannel");
        assert_eq!(next[0].about.channel.as_ref().map(|c| c.name.as_str()), Some("xQc"));
        // One per series: all, streak (none yet), channel, category, chat all, chat channel.
        assert_eq!(next.len(), 5);
    }

    #[test]
    fn ids_parse() {
        assert_eq!(parse("category:A:B:50h"), Some(Kind::Category("A:B", 50)));
        assert_eq!(parse("chat:5:channel:@x:100"), Some(Kind::ChatChannel("5", "@x", 100)));
        assert_eq!(channel_of("channel:1:10h"), Some("1"));
        assert_eq!(parse("nope"), None);
    }
}
