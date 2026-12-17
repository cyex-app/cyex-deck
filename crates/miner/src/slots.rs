//! Which live channels get the watch slots (1.30, 1.33, 1.44). Twitch credits watch time
//! for two channels at once; like the reference script, the slots go by the rules in order
//! (V114-47: starred channels are one of them), then, with `fill`, by the list.

use cyex_settings::schema::Rule;

/// Twitch credits watch time for this many channels at once.
pub const SLOTS: usize = 2;
/// A stream counts once it's been up this long (V110-U68: the reference waits 10 s).
pub const SETTLE_MS: i64 = 10_000;
/// A break shorter than this keeps the old stream's watch streak.
const STREAK_BREAK_MS: i64 = 30 * 60_000;
/// Twitch grants the streak within the first few minutes of watching.
const STREAK_WATCH_SECS: u64 = 7 * 60;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Candidate {
    pub id: String,
    /// Live, and up for at least `SETTLE_MS`.
    pub ready: bool,
    /// V114-47
    pub starred: bool,
    pub streak_due: bool,
    /// V114-47 Watched a bit this stream already: its streak is closer.
    pub partly_watched: bool,
    /// V114-47 Twitch's watch streak count, when known.
    pub streak_count: Option<u32>,
    pub drops: bool,
    /// Sum of active point multipliers.
    pub multiplier: f64,
    pub balance: u64,
    /// V114-49 Kept only for a badge: never picked for a slot on its own.
    pub helper: bool,
}

/// Up to `slots` channel ids, from `list` in list order: by the rules in `order`, then the
/// rest in list order when `fill` is on (V114-47; off, free slots stay empty).
pub fn pick(list: &[Candidate], order: &[Rule], fill: bool, slots: usize) -> Vec<String> {
    pick_why(list, order, fill, slots).into_iter().map(|p| p.0).collect()
}

/// V116-08 [`pick`] with the rule that took each slot; `None` is Fill empty slots.
pub fn pick_why(list: &[Candidate], order: &[Rule], fill: bool, slots: usize) -> Vec<(String, Option<Rule>)> {
    let ready: Vec<&Candidate> = list.iter().filter(|c| c.ready && !c.helper).collect();
    let mut out = Vec::new();
    for rule in order {
        for c in rank(&ready, *rule) {
            take(&mut out, c, Some(*rule), slots);
        }
    }
    if fill {
        for c in ready {
            take(&mut out, c, None, slots);
        }
    }
    out
}

/// The channels a rule picks, best first; ties keep the list order (stable sorts).
pub fn rank<'a>(ready: &[&'a Candidate], rule: Rule) -> Vec<&'a Candidate> {
    let applies = |c: &&&Candidate| match rule {
        Rule::Starred => c.starred,
        Rule::Streak => c.streak_due,
        Rule::LongestStreak => c.streak_count.is_some_and(|n| n > 0),
        Rule::Drops => c.drops,
        Rule::Multiplier => c.multiplier > 0.0,
        Rule::FewestPoints | Rule::MostPoints | Rule::ListOrder => true,
    };
    let mut out: Vec<&Candidate> = ready.iter().filter(applies).copied().collect();
    match rule {
        // V114-47 Finishing a streak beats starting another.
        Rule::Streak => out.sort_by_key(|c| !c.partly_watched),
        Rule::LongestStreak => out.sort_by_key(|c| std::cmp::Reverse(c.streak_count)),
        Rule::Multiplier => out.sort_by(|a, b| b.multiplier.total_cmp(&a.multiplier)),
        Rule::FewestPoints => out.sort_by_key(|c| c.balance),
        Rule::MostPoints => out.sort_by_key(|c| std::cmp::Reverse(c.balance)),
        Rule::Starred | Rule::Drops | Rule::ListOrder => {}
    }
    out
}

fn take(out: &mut Vec<(String, Option<Rule>)>, c: &Candidate, why: Option<Rule>, slots: usize) {
    if out.len() < slots && !out.iter().any(|o| o.0 == c.id) {
        out.push((c.id.clone(), why));
    }
}

/// Watch streak bookkeeping for one channel, the way the reference script guesses it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Streak {
    /// Not earned this stream yet.
    pub missing: bool,
    /// When the channel last went offline (ms); 0 if not seen.
    pub offline_at: i64,
    /// Watched this stream, in seconds.
    pub watched_secs: u64,
}

impl Default for Streak {
    fn default() -> Self {
        Self {
            missing: true,
            offline_at: 0,
            watched_secs: 0,
        }
    }
}

impl Streak {
    pub fn went_live(&mut self) {
        self.missing = true;
        self.watched_secs = 0;
    }

    pub fn went_offline(&mut self, now_ms: i64) {
        self.offline_at = now_ms;
    }

    pub fn earned(&mut self) {
        self.missing = false;
    }

    /// Worth a slot now: not earned yet, a real new stream (the break before it was long
    /// enough), and not watched long enough for Twitch to have granted it.
    pub fn due(&self, now_ms: i64) -> bool {
        self.missing
            && (self.offline_at == 0 || now_ms - self.offline_at > STREAK_BREAK_MS)
            && self.watched_secs < STREAK_WATCH_SECS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(id: &str) -> Candidate {
        Candidate {
            id: id.into(),
            ready: true,
            ..Candidate::default()
        }
    }

    #[test]
    fn list_order_fills_the_slots() {
        let list = [
            c("a"),
            Candidate {
                ready: false,
                ..c("b")
            },
            c("c"),
            c("d"),
        ];
        assert_eq!(pick(&list, &[], true, SLOTS), ["a", "c"]);
        assert!(pick(&list, &[], true, 0).is_empty());
    }

    #[test]
    fn v116_08_each_slot_says_which_rule_took_it() {
        let list = [c("a"), Candidate { starred: true, ..c("b") }, c("d")];
        let why = pick_why(&list, &[Rule::Streak, Rule::Starred], true, SLOTS);
        assert_eq!(why, [("b".to_owned(), Some(Rule::Starred)), ("a".to_owned(), None)]);
        let ids: Vec<String> = why.into_iter().map(|w| w.0).collect();
        assert_eq!(ids, pick(&list, &[Rule::Streak, Rule::Starred], true, SLOTS));
    }

    #[test]
    fn v114_47_starred_is_a_rule_then_the_rest_fills() {
        let list = [
            c("a"),
            Candidate {
                drops: true,
                ..c("b")
            },
            Candidate {
                streak_due: true,
                ..c("c")
            },
            Candidate {
                starred: true,
                ..c("d")
            },
        ];
        let order = [Rule::Streak, Rule::Drops];
        assert_eq!(pick(&list, &order, true, 2), ["c", "b"]);
        assert_eq!(pick(&list, &[Rule::Starred, Rule::Streak], true, 2), ["d", "c"]);
        assert_eq!(pick(&list, &[Rule::Streak, Rule::Starred], true, 2), ["c", "d"]);
        // An offline starred channel holds no slot; the list fills the rest.
        let off = [Candidate { ready: false, ..list[3].clone() }, c("e")];
        assert_eq!(pick(&off, &[Rule::Starred], true, 2), ["e"]);
        assert_eq!(pick(&list, &order, true, 3), ["c", "b", "a"]);
    }

    #[test]
    fn v114_47_fill_off_leaves_free_slots_empty() {
        let list = [
            c("a"),
            Candidate {
                streak_due: true,
                ..c("b")
            },
        ];
        assert_eq!(pick(&list, &[Rule::Streak], false, 2), ["b"]);
        assert!(pick(&list, &[], false, 2).is_empty());
        // `listOrder` as a rule fills where it stands.
        assert_eq!(pick(&list, &[Rule::ListOrder], false, 2), ["a", "b"]);
    }

    #[test]
    fn v114_47_streak_ranks_partly_watched_first_and_longest_streak_by_count() {
        let list = [
            Candidate {
                streak_due: true,
                streak_count: Some(3),
                ..c("a")
            },
            Candidate {
                streak_due: true,
                partly_watched: true,
                streak_count: Some(0),
                ..c("b")
            },
            Candidate {
                streak_count: Some(9),
                ..c("c")
            },
            c("d"),
        ];
        assert_eq!(pick(&list, &[Rule::Streak], false, 2), ["b", "a"]);
        assert_eq!(pick(&list, &[Rule::LongestStreak], false, 3), ["c", "a"]);
    }

    #[test]
    fn points_and_multipliers_sort() {
        let list = [
            Candidate {
                balance: 50,
                ..c("a")
            },
            Candidate {
                balance: 10,
                multiplier: 0.2,
                ..c("b")
            },
            Candidate {
                balance: 90,
                multiplier: 1.0,
                ..c("c")
            },
        ];
        assert_eq!(pick(&list, &[Rule::FewestPoints], true, 2), ["b", "a"]);
        assert_eq!(pick(&list, &[Rule::MostPoints], true, 2), ["c", "a"]);
        assert_eq!(pick(&list, &[Rule::Multiplier], true, 3), ["c", "b", "a"]);
    }

    #[test]
    fn streaks() {
        let mut s = Streak::default();
        assert!(s.due(1_000_000));
        s.watched_secs = 7 * 60;
        assert!(!s.due(1_000_000));
        s.went_offline(1_000_000);
        s.went_live();
        // Back after 10 minutes: same stream as far as streaks go.
        assert!(!s.due(1_000_000 + 10 * 60_000));
        assert!(s.due(1_000_000 + 31 * 60_000));
        s.earned();
        assert!(!s.due(1_000_000 + 31 * 60_000));
    }
}
