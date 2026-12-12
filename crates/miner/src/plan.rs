//! V110-U68 Who gets the watch slots now. A live channel that can earn a badge beats
//! "Mine first" and the rules: while one is up, only that channel is watched (the badge is
//! worth it, and every minute it gets counts). Otherwise the usual picks (`slots::pick`).
//! V114-48 A streak break: with `streak` in the order and the badge channel's own streak
//! not pending, channels with a streak to lose (Twitch's count above 0) and a pending streak
//! take the slots until Twitch confirms them; then the badge channel alone again.

use cyex_settings::schema::Rule;

use crate::slots::{self, Candidate};

/// What to watch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Channel ids to send minutes for.
    pub slots: Vec<String>,
    /// The badge channel, when a badge is being earned (also through a streak break).
    pub focus: Option<String>,
    /// V114-48 `slots` are a break for pending watch streaks; the badge waits.
    pub streak_break: bool,
}

/// `targets` are the channels that can earn a badge, best first; `free` is how many
/// slots the miner may use (the player's own streams take the rest, W1). With no free
/// slot nothing is watched and nothing is focused: the badge waits.
pub fn plan(cands: &[Candidate], targets: &[String], rules: &[Rule], fill: bool, free: usize) -> Plan {
    if free == 0 {
        return Plan::default();
    }
    let focus = targets
        .iter()
        .find_map(|t| cands.iter().find(|c| c.ready && &c.id == t));
    let Some(badge) = focus else {
        return Plan {
            slots: slots::pick(cands, rules, fill, free),
            focus: None,
            streak_break: false,
        };
    };
    let streaks = streak_break(cands, badge, rules, free);
    Plan {
        streak_break: !streaks.is_empty(),
        slots: if streaks.is_empty() { vec![badge.id.clone()] } else { streaks },
        focus: Some(badge.id.clone()),
    }
}

/// V114-48 The channels a streak break watches, none when there is no break.
fn streak_break(cands: &[Candidate], badge: &Candidate, rules: &[Rule], free: usize) -> Vec<String> {
    if !rules.contains(&Rule::Streak) || badge.streak_due {
        return Vec::new();
    }
    let at_stake: Vec<&Candidate> = cands
        .iter()
        .filter(|c| c.ready && !c.helper && c.id != badge.id && c.streak_count.is_some_and(|n| n > 0))
        .collect();
    slots::rank(&at_stake, Rule::Streak)
        .into_iter()
        .take(free.min(slots::SLOTS))
        .map(|c| c.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(id: &str, ready: bool) -> Candidate {
        Candidate {
            id: id.into(),
            ready,
            ..Candidate::default()
        }
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_badge_channel_beats_first_and_rules() {
        let list = [c("a", true), c("b", true), c("badge", true)];
        let p = plan(&list, &ids(&["badge"]), &[Rule::Starred, Rule::Streak], true, 2);
        assert_eq!(p.slots, ["badge"]);
        assert_eq!(p.focus.as_deref(), Some("badge"));
        // One slot free: still the badge.
        assert_eq!(plan(&list, &ids(&["badge"]), &[], true, 1).slots, ["badge"]);
    }

    #[test]
    fn the_first_ready_target_in_target_order_wins() {
        let list = [c("a", true), c("b", false), c("c", true)];
        let p = plan(&list, &ids(&["b", "c", "a"]), &[], true, 2);
        assert_eq!(p.focus.as_deref(), Some("c"));
    }

    #[test]
    fn no_free_slot_means_no_focus_and_nothing_watched() {
        let list = [c("a", true), c("badge", true)];
        assert_eq!(
            plan(&list, &ids(&["badge"]), &[], true, 0),
            Plan::default()
        );
    }

    #[test]
    fn without_a_live_target_the_usual_picks_run() {
        let list = [c("a", true), c("b", true), c("badge", false)];
        let p = plan(&list, &ids(&["badge", "not-listed"]), &[Rule::ListOrder], false, 2);
        assert_eq!(p.slots, slots::pick(&list, &[Rule::ListOrder], false, 2));
        assert_eq!(
            (p.slots.as_slice(), p.focus),
            (["a".to_owned(), "b".to_owned()].as_slice(), None)
        );
        let p = plan(&list, &[], &[], true, 1);
        assert_eq!(p.slots, ["a"]);
    }

    fn streaky(id: &str, count: u32, due: bool) -> Candidate {
        Candidate {
            streak_count: Some(count),
            streak_due: due,
            ..c(id, true)
        }
    }

    #[test]
    fn v114_48_pending_streaks_get_a_break_from_the_badge() {
        let list = [
            c("badge", true),
            streaky("a", 4, true),
            streaky("new", 0, true),
            streaky("done", 7, false),
            Candidate {
                partly_watched: true,
                ..streaky("b", 2, true)
            },
            streaky("c", 5, true),
        ];
        let order = [Rule::Streak, Rule::Drops];
        let p = plan(&list, &ids(&["badge"]), &order, true, 2);
        // Partly watched first, then list order; no count, or earned: no break.
        assert_eq!(p.slots, ["b", "a"]);
        assert_eq!((p.focus.as_deref(), p.streak_break), (Some("badge"), true));
        // One free slot: one streak at a time.
        assert_eq!(plan(&list, &ids(&["badge"]), &order, true, 1).slots, ["b"]);
    }

    #[test]
    fn v114_48_no_break_without_the_rule_or_with_the_badge_streak_pending() {
        let list = [c("badge", true), streaky("a", 4, true)];
        let p = plan(&list, &ids(&["badge"]), &[Rule::Drops], true, 2);
        assert_eq!((p.slots.as_slice(), p.streak_break), (["badge".to_owned()].as_slice(), false));
        // The badge channel earns its own streak while it earns the badge.
        let own = [streaky("badge", 3, true), streaky("a", 4, true)];
        let p = plan(&own, &ids(&["badge"]), &[Rule::Streak], true, 2);
        assert_eq!((p.slots.as_slice(), p.streak_break), (["badge".to_owned()].as_slice(), false));
    }

    #[test]
    fn v114_49_helpers_never_take_a_slot_of_their_own() {
        let helper = Candidate {
            helper: true,
            ..streaky("h", 5, true)
        };
        let list = [helper.clone(), c("a", true)];
        // No live target: the usual picks skip it, even filling.
        assert_eq!(plan(&list, &[], &[Rule::Streak], true, 2).slots, ["a"]);
        assert_eq!(plan(&list, &ids(&["nobody"]), &[], true, 2).slots, ["a"]);
        // As the badge target it is still watched, and no break goes to a helper.
        let list = [c("badge", true), helper];
        let p = plan(&list, &ids(&["badge"]), &[Rule::Streak], true, 2);
        assert_eq!((p.slots.as_slice(), p.streak_break), (["badge".to_owned()].as_slice(), false));
        let p = plan(&[c("a", true), Candidate { helper: true, ..c("h", true) }], &ids(&["h"]), &[], true, 2);
        assert_eq!(p.slots, ["h"]);
    }

    #[test]
    fn v114_48_confirmed_streaks_end_the_break() {
        let mut list = vec![c("badge", true), streaky("a", 4, true)];
        assert!(plan(&list, &ids(&["badge"]), &[Rule::Streak], true, 2).streak_break);
        // Twitch confirmed it: no longer due.
        list[1].streak_due = false;
        let p = plan(&list, &ids(&["badge"]), &[Rule::Streak], true, 2);
        assert_eq!((p.slots.as_slice(), p.streak_break), (["badge".to_owned()].as_slice(), false));
    }
}
