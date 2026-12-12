//! V113-32 The chat lines for live cyex.tv changes, in cyex.tv's own words (7TV and BTTV keep
//! `live::lines_for`): "kuni added Hello to the channel set." Without a name the brand opens the
//! line: "Added Hello to the cyexTV channel set." The emote's picture follows its name (the notice
//! line cuts the text there). `kind` is the set's kind from [`kind`].

use std::sync::Arc;

use cyex_chat::model::NoticeEmote;
use cyex_emotes::seventv::events::SetChange;
use cyex_emotes::{Emote, Scope};

use super::live::ChangeLine;

/// "channel", "personal", "global" or "event": which set a change is for.
pub(super) fn kind(scope: Scope) -> &'static str {
    match scope {
        Scope::Channel => "channel",
        Scope::Personal => "personal",
        Scope::Global => "global",
        Scope::Special => "event",
    }
}

/// V113-36 A removed emote's picture, from the emote as the set held it (id, animated, size);
/// none when the set never held it, so the line shows no picture rather than a broken one.
fn removed_notice(before: &[Arc<Emote>], id: &str, name: &str) -> Option<NoticeEmote> {
    let held = before.iter().find(|e| &*e.id == id && &*e.name == name).or_else(|| before.iter().find(|e| &*e.id == id))?;
    let mut n = held.notice();
    n.name = name.to_owned();
    Some(n)
}

/// One line per change. An added emote names who added it when the set read says so; removals
/// and renames never carry a name. `before`: the set's emotes before the change.
pub(super) fn lines(kind: &str, c: &SetChange, before: &[Arc<Emote>]) -> Vec<ChangeLine> {
    let mut out: Vec<ChangeLine> = Vec::new();
    for e in &c.added {
        let who = e.adder_name(&[]).or_else(|| c.actor.clone());
        let text = match who {
            Some(a) => format!("{a} added {} to the {kind} set", e.name),
            None => format!("Added {} to the cyexTV {kind} set", e.name),
        };
        out.push((text, Some(e.notice())));
    }
    for (id, name) in &c.removed {
        let text = match &c.actor {
            Some(a) => format!("{a} removed {name} from the {kind} set"),
            None => format!("Removed {name} from the cyexTV {kind} set"),
        };
        out.push((text, removed_notice(before, id, name)));
    }
    for (_, old, new) in &c.renamed {
        if **old != *new.name {
            let text = match &c.actor {
                Some(a) => format!("{a} renamed {old} to {} in the {kind} set", new.name),
                None => format!("Renamed {old} to {} in the cyexTV {kind} set", new.name),
            };
            out.push((text, Some(new.notice())));
        }
    }
    if let Some((old, new)) = &c.set_renamed {
        let text = match (&c.actor, old.is_empty()) {
            (Some(a), false) => format!("{a} renamed the cyexTV {kind} set from {old} to {new}"),
            (Some(a), true) => format!("{a} named the cyexTV {kind} set {new}"),
            (None, false) => format!("cyexTV {kind} set renamed from {old} to {new}"),
            (None, true) => format!("cyexTV {kind} set named {new}"),
        };
        out.push((text, None));
    }
    if let Some((_, size)) = c.capacity {
        let text = match &c.actor {
            Some(a) => format!("{a} set the cyexTV {kind} set size to {size}"),
            None => format!("cyexTV {kind} set size is now {size}"),
        };
        out.push((text, None));
    }
    out
}

/// The line for a channel's active set switching to another (or none).
pub(super) fn switch_line(actor: Option<&str>, name: Option<&str>, off: bool) -> String {
    match (actor, name, off) {
        (Some(a), _, true) => format!("{a} turned off the cyexTV emote set"),
        (None, _, true) => "cyexTV emote set turned off".to_owned(),
        (Some(a), Some(n), _) => format!("{a} updated the cyexTV emote set: {n}"),
        (None, Some(n), _) => format!("Updated cyexTV emote set: {n}"),
        (Some(a), None, _) => format!("{a} updated the cyexTV emote set"),
        (None, None, _) => "Updated cyexTV emote set".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyex_chat::model::Provider;

    fn emote(id: &str, name: &str) -> Emote {
        Emote::new(Provider::Cyextv, id, name)
    }

    fn texts(kind: &str, c: &SetChange) -> Vec<String> {
        lines(kind, c, &[]).into_iter().map(|(t, _)| t).collect()
    }

    #[test]
    fn v113_32_added_names_the_editor_when_known() {
        let mut named = emote("1.k", "Hello");
        named.added_by_name = Some("kuni".into());
        let c = SetChange {
            added: vec![named, emote("2.k", "Bye")],
            ..SetChange::default()
        };
        assert_eq!(
            texts("channel", &c),
            ["kuni added Hello to the channel set", "Added Bye to the cyexTV channel set"]
        );
        assert_eq!(texts("personal", &c)[1], "Added Bye to the cyexTV personal set");
        // The picture is the emote itself.
        assert_eq!(lines("channel", &c, &[])[0].1.as_ref().map(|e| e.name.as_str()), Some("Hello"));
    }

    #[test]
    fn v113_32_removed_and_renamed() {
        let c = SetChange {
            removed: vec![("1.k".into(), "a".into())],
            renamed: vec![("2.k".into(), "b".into(), emote("2.k", "bee"))],
            ..SetChange::default()
        };
        assert_eq!(
            texts("global", &c),
            ["Removed a from the cyexTV global set", "Renamed b to bee in the cyexTV global set"]
        );
        // Never held: no picture rather than a broken one.
        assert!(lines("global", &c, &[])[0].1.is_none());
        let mut held = emote("1.k", "a");
        held.animated = true;
        held.size = Some((64, 32));
        let before = [Arc::new(held.clone())];
        let removed = lines("global", &c, &before)[0].1.clone().unwrap();
        assert_eq!(removed.provider, Provider::Cyextv);
        assert_eq!(removed, held.notice());
        let with = SetChange {
            actor: Some("kuni".into()),
            ..c
        };
        assert_eq!(
            texts("channel", &with),
            ["kuni removed a from the channel set", "kuni renamed b to bee in the channel set"]
        );
    }

    #[test]
    fn v113_32_set_level_lines() {
        let c = SetChange {
            set_renamed: Some(("Old".into(), "New".into())),
            capacity: Some((Some(500), 600)),
            ..SetChange::default()
        };
        assert_eq!(
            texts("channel", &c),
            ["cyexTV channel set renamed from Old to New", "cyexTV channel set size is now 600"]
        );
    }

    #[test]
    fn v113_32_switch_lines() {
        assert_eq!(switch_line(None, Some("Hype"), false), "Updated cyexTV emote set: Hype");
        assert_eq!(switch_line(Some("kuni"), Some("Hype"), false), "kuni updated the cyexTV emote set: Hype");
        assert_eq!(switch_line(None, None, true), "cyexTV emote set turned off");
        assert_eq!(switch_line(Some("kuni"), None, true), "kuni turned off the cyexTV emote set");
        assert_eq!(switch_line(None, None, false), "Updated cyexTV emote set");
    }
}
