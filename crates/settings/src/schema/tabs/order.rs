//! Tab order rules (U5): a group's tabs sit together, and closing the shown tab shows
//! the one next to it.

use std::collections::{HashMap, HashSet};

use super::Tab;

/// Moves each group's tabs next to its first tab, keeping their order.
pub(super) fn group_together(tabs: &mut Vec<Tab>) {
    enum Slot {
        Tab(Tab),
        Group(String),
    }
    let mut slots = Vec::with_capacity(tabs.len());
    let mut groups: HashMap<String, Vec<Tab>> = HashMap::new();
    for tab in tabs.drain(..) {
        match tab.group.clone() {
            None => slots.push(Slot::Tab(tab)),
            Some(g) => {
                if !groups.contains_key(&g) {
                    slots.push(Slot::Group(g.clone()));
                }
                groups.entry(g).or_default().push(tab);
            }
        }
    }
    for slot in slots {
        match slot {
            Slot::Tab(tab) => tabs.push(tab),
            Slot::Group(g) => tabs.extend(groups.remove(&g).unwrap_or_default()),
        }
    }
}

/// V114-31 Pinned tabs go to the front of their group; pinned tabs outside any group go to the
/// front of the bar. Everything else keeps its order (pin order among the pinned).
pub(super) fn pins_first(tabs: &mut Vec<Tab>) {
    let (loose, rest): (Vec<Tab>, Vec<Tab>) = std::mem::take(tabs).into_iter().partition(|t| t.pinned && t.group.is_none());
    tabs.extend(loose);
    let mut run: Vec<Tab> = Vec::new();
    for tab in rest {
        if run.first().is_some_and(|f| f.group != tab.group) {
            flush(&mut run, tabs);
        }
        run.push(tab);
    }
    flush(&mut run, tabs);
}

/// One run of tabs of the same group (or none): its pinned ones first, stably.
fn flush(run: &mut Vec<Tab>, out: &mut Vec<Tab>) {
    if run.first().is_some_and(|t| t.group.is_some()) {
        run.sort_by_key(|t| !t.pinned);
    }
    out.append(run);
}

/// V115-P1 `want` without the ids not in `now` (closed tabs stay closed) or listed twice, then
/// the ids of `now` it doesn't list, in their order (tabs opened since go behind).
pub(super) fn restore(want: &[String], now: &[String]) -> Vec<String> {
    let here: HashSet<&str> = now.iter().map(String::as_str).collect();
    let mut seen = HashSet::new();
    let mut out: Vec<String> = want
        .iter()
        .filter(|id| here.contains(id.as_str()) && seen.insert(id.as_str()))
        .cloned()
        .collect();
    out.extend(now.iter().filter(|id| !seen.contains(id.as_str())).cloned());
    out
}

/// The tab to show once `closing` are gone and `active` was one of them: the next one
/// to the right, else to the left.
pub(super) fn neighbor(tabs: &[Tab], active: &str, closing: &dyn Fn(&str) -> bool) -> Option<String> {
    let at = tabs.iter().position(|t| t.id == active)?;
    let keep = |t: &&Tab| !closing(&t.id);
    tabs[at..]
        .iter()
        .find(keep)
        .or_else(|| tabs[..at].iter().rev().find(keep))
        .map(|t| t.id.clone())
}

#[cfg(test)]
mod tests {
    use super::super::testing::tab;
    use super::*;

    fn grouped(id: &str, group: Option<&str>) -> Tab {
        Tab {
            group: group.map(Into::into),
            ..tab(id, id)
        }
    }

    fn ids(tabs: &[Tab]) -> Vec<&str> {
        tabs.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn groups_gather_at_their_first_tab() {
        let mut tabs = vec![
            grouped("a", None),
            grouped("b", Some("g")),
            grouped("c", None),
            grouped("d", Some("h")),
            grouped("e", Some("g")),
        ];
        group_together(&mut tabs);
        assert_eq!(ids(&tabs), ["a", "b", "e", "c", "d"]);
    }

    fn pinned(id: &str, group: Option<&str>) -> Tab {
        Tab {
            pinned: true,
            ..grouped(id, group)
        }
    }

    #[test]
    fn pinned_tabs_lead_the_bar_and_their_group() {
        let mut tabs = vec![
            grouped("a", None),
            pinned("b", None),
            grouped("c", Some("g")),
            pinned("d", Some("g")),
            pinned("e", None),
            grouped("f", Some("g")),
        ];
        pins_first(&mut tabs);
        assert_eq!(ids(&tabs), ["b", "e", "a", "d", "c", "f"]);
    }

    #[test]
    fn closing_shows_the_next_tab() {
        let tabs = vec![tab("a", "a"), tab("b", "b"), tab("c", "c")];
        assert_eq!(neighbor(&tabs, "b", &|id| id == "b").as_deref(), Some("c"));
        assert_eq!(neighbor(&tabs, "c", &|id| id == "c").as_deref(), Some("b"));
        assert_eq!(neighbor(&tabs, "b", &|id| id != "a").as_deref(), Some("a"));
        assert_eq!(neighbor(&tabs, "a", &|_| true), None);
    }
}
