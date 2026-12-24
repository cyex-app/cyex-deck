//! V114-37 Activity feed: subs, resubs, gift waves, Bits, raids, redemptions, watch streaks and
//! announcements from every chat that is open, in one list. The lines are the notices the chats
//! already show (USERNOTICE), so nothing is asked of Twitch for it. Kept in memory for the
//! session, newest 400; while no tab shows it each one is a small string pushed into a ring.

use cyex_chat::model::{ChatMessage, Flag, Fragment, NoticeKind};
use cyex_chat::rules::Rules;
use cyex_settings::schema::FeedKind;
use serde::Serialize;
use tauri::AppHandle;
use ts_rs::TS;

use super::{FeedEntry, push, push_unique};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ActivityKind {
    Sub,
    Resub,
    Gift,
    Bits,
    Raid,
    Redemption,
    Streak,
    Announcement,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ActivityEntry {
    /// `channel/message id`.
    pub key: String,
    #[ts(type = "number")]
    pub ts: i64,
    /// The chat it happened in.
    pub channel: String,
    pub kind: ActivityKind,
    /// The line as chat shows it, e.g. "Foo subscribed at Tier 1."
    pub text: String,
    /// What the person wrote with it, when they did.
    pub message: String,
}

/// A live chat line: it goes in the feed when it is one of the kinds above.
pub fn seen(app: &AppHandle, channel: &str, m: &ChatMessage, rules: &Rules) {
    if let Some(entry) = entry(channel, m, rules) {
        push_unique(app, FeedKind::Activity, FeedEntry::Activity(entry), |_| false);
    }
}

/// A reward redeemed without a message, as the points events say it ("Name redeemed Hydrate").
pub fn redeemed(app: &AppHandle, channel: &str, text: &str) {
    let ts = crate::chat::now_ms();
    let entry = ActivityEntry {
        key: format!("{channel}/redeem-{ts}-{}", text.len()),
        ts,
        channel: channel.to_owned(),
        kind: ActivityKind::Redemption,
        text: text.to_owned(),
        message: String::new(),
    };
    push(app, FeedKind::Activity, FeedEntry::Activity(entry), |_| false);
}

fn entry(channel: &str, m: &ChatMessage, rules: &Rules) -> Option<ActivityEntry> {
    if m.has(Flag::History) || m.id.starts_with("local-") {
        return None;
    }
    let (kind, text) = classify(m)?;
    // V118-53 What someone with ignored highlights typed stays out; that they subscribed still lists.
    let typed = m.notice.is_some() && !m.sender.as_ref().is_some_and(|s| rules.never(s));
    let message = if typed { cyex_chat::model::plain(&m.body) } else { String::new() };
    Some(ActivityEntry {
        key: format!("{channel}/{}", m.id),
        ts: m.ts,
        channel: channel.to_owned(),
        kind,
        text,
        message,
    })
}

/// What a line is, for the feed, and its text. `None`: not an activity.
fn classify(m: &ChatMessage) -> Option<(ActivityKind, String)> {
    let name = || m.sender.as_ref().map(|s| s.display.clone()).unwrap_or_default();
    if let Some(n) = &m.notice {
        let lower = n.text.to_lowercase();
        let kind = match n.kind {
            // A new sub says so once; a resub adds how long they have been subscribed.
            NoticeKind::Sub if lower.contains("subscribed for") || lower.contains("month") => ActivityKind::Resub,
            NoticeKind::Sub => ActivityKind::Sub,
            NoticeKind::Gift => ActivityKind::Gift,
            NoticeKind::Raid => ActivityKind::Raid,
            NoticeKind::Bits => ActivityKind::Bits,
            NoticeKind::Announcement => ActivityKind::Announcement,
            NoticeKind::Redemption => ActivityKind::Redemption,
            // Other milestones (a first chat, a mod's anniversary) aren't in the list.
            NoticeKind::Milestone if lower.contains("watch streak") || lower.contains("consecutive") => ActivityKind::Streak,
            _ => return None,
        };
        // An announcement has no system text of its own: the sender and what they said.
        let text = if kind == ActivityKind::Announcement { format!("{} announced", name()) } else { n.text.clone() };
        return Some((kind, text));
    }
    if let Some(reward) = &m.reward {
        let title = reward.title.clone().unwrap_or_else(|| reward.id.clone());
        return Some((ActivityKind::Redemption, format!("{} redeemed {title}", name())));
    }
    let bits: u32 = m
        .body
        .iter()
        .map(|f| match f {
            Fragment::Cheer { amount, .. } => *amount,
            _ => 0,
        })
        .sum();
    (bits > 0).then(|| (ActivityKind::Bits, format!("{} cheered {} bits", name(), cyex_core::number::grouped(u64::from(bits)))))
}

#[cfg(test)]
mod tests {
    use cyex_chat::model::{Meta, NameColor, Notice, RewardRef, Sender};
    use cyex_settings::schema::Highlights;

    use super::*;

    fn line(id: &str, notice: Option<Notice>) -> ChatMessage {
        ChatMessage { id: id.into(), ts: 5, sender: None, body: Vec::new(), notice: notice.map(Box::new), reply: None, reward: None, source: None, flags: Vec::new(), meta: Meta::default() }
    }

    fn notice(kind: NoticeKind, text: &str) -> ChatMessage {
        line("a", Some(Notice::new(kind, text)))
    }

    #[test]
    fn sorts_notices_into_the_listed_kinds() {
        use ActivityKind::*;
        for (kind, text, want) in [
            (NoticeKind::Sub, "Foo subscribed at Tier 1.", Some(Sub)),
            (NoticeKind::Sub, "Foo subscribed at Tier 1. They’ve subscribed for 5 months!", Some(Resub)),
            (NoticeKind::Gift, "Foo gifted 5 Tier 1 subs", Some(Gift)),
            (NoticeKind::Raid, "12 raiders from Bar have joined!", Some(Raid)),
            (NoticeKind::Bits, "Foo just earned a new Bits badge", Some(Bits)),
            (NoticeKind::Milestone, "Foo watched 5 consecutive streams this month and sparked a watch streak!", Some(Streak)),
            (NoticeKind::Milestone, "Foo is new here", None),
            (NoticeKind::Redemption, "Foo redeemed Hydrate · 500", Some(Redemption)),
            (NoticeKind::Info, "This room is now in slow mode.", None),
            (NoticeKind::Moderation, "Foo was timed out.", None),
        ] {
            let got = classify(&notice(kind, text)).map(|(k, _)| k);
            assert_eq!(got, want, "{text}");
        }
        assert_eq!(classify(&notice(NoticeKind::Raid, "12 raiders")).unwrap().1, "12 raiders");
    }

    #[test]
    fn reward_lines_and_cheers_count_and_history_does_not() {
        let mut m = line("b", None);
        m.reward = Some(Box::new(RewardRef { id: "r".into(), title: Some("Louder".into()), cost: Some(5) }));
        assert_eq!(classify(&m).map(|(k, _)| k), Some(ActivityKind::Redemption));
        let mut m = line("c", None);
        m.body = vec![Fragment::Cheer { prefix: "Cheer".into(), amount: 100 }, Fragment::Cheer { prefix: "Cheer".into(), amount: 50 }];
        assert_eq!(classify(&m).unwrap().1, " cheered 150 bits");
        assert!(classify(&line("d", None)).is_none());
        let mut old = notice(NoticeKind::Sub, "Foo subscribed.");
        old.flags.push(Flag::History);
        let rules = Rules::default();
        assert!(entry("chan", &old, &rules).is_none());
        assert!(entry("chan", &line("local-1", Some(Notice::new(NoticeKind::Sub, "x"))), &rules).is_none());
        let e = entry("chan", &notice(NoticeKind::Raid, "3 raiders"), &rules).unwrap();
        assert_eq!((e.key.as_str(), e.channel.as_str()), ("chan/a", "chan"));
    }

    // V118-53 Someone with ignored highlights: their sub still lists, what they typed with it doesn't.
    #[test]
    fn v118_53_an_ignored_persons_sub_message_stays_out() {
        let rules = Rules::new(&Highlights { never: vec!["bob".into()], ..Highlights::default() });
        let from = |login: &str| {
            let mut m = notice(NoticeKind::Sub, "They subscribed for 5 months");
            m.sender = Some(std::sync::Arc::new(Sender { id: "7".into(), login: login.into(), display: login.into(), color: NameColor { dark: "".into(), light: "".into() }, badges: Vec::new() }));
            m.body = vec![Fragment::Text { text: "hello me".into() }];
            entry("chan", &m, &rules).unwrap()
        };
        let ignored = from("bob");
        assert_eq!((ignored.text.as_str(), ignored.message.as_str()), ("They subscribed for 5 months", ""));
        assert_eq!(from("amy").message, "hello me");
    }
}
