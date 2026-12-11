//! C37, V102-18 Joins and leaves as chat lines, batched: everyone who joined within 10 s
//! of the first goes on one "joined: a, b, c" line, leaves on one "parted: …" line, each
//! updated in place wherever it is in the chat. V111-07 Every name is kept (no cut at 10); the
//! UI folds a long list to 5 when "Minimize join/part messages" is on.
//! V108-C03 The names also go out on their own (`Notice::presence`), so each opens its usercard.

use std::collections::HashSet;
use std::sync::Arc;

use super::Room;
use crate::build;
use crate::model::{Notice, NoticeKind, Presence, RoomEvent};

/// How long a line keeps taking names, from its first.
const WINDOW_MS: i64 = 10_000;

/// V111-07 A line takes this many names; the next one starts another. A burst of joins would
/// otherwise rewrite (and resend) an ever longer line for every name.
const MAX_NAMES: usize = 50;

/// A joins or leaves line still taking names.
pub(super) struct Open {
    id: String,
    since_ms: i64,
    /// In order of arrival; all of them are written (V111-07).
    names: Vec<String>,
    seen: HashSet<String>,
}

/// The two lines being filled: joins and leaves.
#[derive(Default)]
pub(super) struct Batches {
    joined: Option<Open>,
    parted: Option<Open>,
}

/// "joined: ana, bob", "parted: ana, bob, cy".
fn text(joined: bool, names: &[String]) -> String {
    format!("{}: {}", if joined { "joined" } else { "parted" }, names.join(", "))
}

/// V108-C03 The names as the line shows them.
fn names(joined: bool, names: &[String]) -> Presence {
    Presence { joined, names: names.to_vec() }
}

fn fill(notice: &mut Notice, joined: bool, list: &[String]) {
    notice.text = text(joined, list);
    notice.presence = Some(names(joined, list));
}

impl Room {
    pub(super) fn presence(&mut self, login: String, joined: bool, now_ms: i64) -> Option<RoomEvent> {
        if joined && self.rules.plain_names {
            self.roster.add(&login);
        }
        let slot = if joined { &mut self.presence.joined } else { &mut self.presence.parted };
        if let Some(open) = slot.as_mut().filter(|o| now_ms - o.since_ms < WINDOW_MS && o.names.len() < MAX_NAMES)
            && let Some(line) = self.buffer.iter_mut().rev().find(|m| m.id == open.id)
        {
            if !open.seen.insert(login.clone()) {
                return None;
            }
            open.names.push(login);
            let mut m = (**line).clone();
            fill(m.notice.as_mut()?, joined, &open.names);
            let m = Arc::new(m);
            *line = m.clone();
            return Some(RoomEvent::Update { message: m });
        }
        let first = std::slice::from_ref(&login);
        let mut m = build::system(NoticeKind::Info, String::new(), now_ms);
        if let Some(n) = m.notice.as_mut() {
            fill(n, joined, first);
        }
        let m = Arc::new(m);
        *slot = Some(Open {
            id: m.id.clone(),
            since_ms: now_ms,
            names: vec![login.clone()],
            seen: HashSet::from([login]),
        });
        self.push(m.clone());
        Some(RoomEvent::Message { message: m })
    }
}

#[cfg(test)]
mod tests {
    use crate::build::Me;
    use crate::irc::Line;
    use crate::model::RoomEvent;
    use crate::room::Room;
    use crate::tokenize::NoEmotes;

    fn feed(r: &mut Room, raw: &str, now: i64) -> Vec<RoomEvent> {
        r.handle_line(&Line::parse(raw).unwrap(), now, &NoEmotes)
    }

    fn join(r: &mut Room, who: &str, now: i64) -> Vec<RoomEvent> {
        feed(r, &format!(":{who}!{who}@{who}.tmi.twitch.tv JOIN #chan"), now)
    }

    fn part(r: &mut Room, who: &str, now: i64) -> Vec<RoomEvent> {
        feed(r, &format!(":{who}!{who}@{who}.tmi.twitch.tv PART #chan"), now)
    }

    fn text(e: &RoomEvent) -> String {
        match e {
            RoomEvent::Message { message } | RoomEvent::Update { message } => {
                message.notice.as_ref().unwrap().text.clone()
            }
            other => panic!("{other:?}"),
        }
    }

    fn room() -> Room {
        Room::new("chan", Some(Me::new("1", "me", "Me")))
    }

    #[test]
    fn joins_and_parts_batch_within_ten_seconds() {
        let mut r = room();
        let first = join(&mut r, "ana", 0);
        assert!(matches!(first[0], RoomEvent::Message { .. }));
        assert_eq!(text(&first[0]), "joined: ana");
        let second = join(&mut r, "bob", 1000);
        assert!(matches!(second[0], RoomEvent::Update { .. }));
        assert_eq!(text(&second[0]), "joined: ana, bob");
        // Parts get their own line, and joins keep filling theirs alongside it.
        assert_eq!(text(&part(&mut r, "cy", 2000)[0]), "parted: cy");
        assert_eq!(text(&part(&mut r, "dan", 3000)[0]), "parted: cy, dan");
        assert_eq!(text(&join(&mut r, "eve", 4000)[0]), "joined: ana, bob, eve");
        // The same name again changes nothing.
        assert!(join(&mut r, "bob", 5000).is_empty());
        // 10 s after the first name, a new line starts.
        let late = join(&mut r, "fay", 10_000);
        assert!(matches!(late[0], RoomEvent::Message { .. }));
        assert_eq!(text(&late[0]), "joined: fay");
    }

    /// V111-07 A long list is not cut: every name is on the line.
    #[test]
    fn long_lists_show_every_name() {
        let mut r = room();
        let mut last = Vec::new();
        for i in 0..14 {
            last = join(&mut r, &format!("user{i}"), i);
        }
        let all: Vec<String> = (0..14).map(|i| format!("user{i}")).collect();
        assert_eq!(text(&last[0]), format!("joined: {}", all.join(", ")));
    }

    /// V111-07 A join burst starts a new line past 50 names, and every name is on some line.
    #[test]
    fn a_burst_starts_a_new_line_past_fifty_names() {
        let mut r = room();
        let events: Vec<RoomEvent> = (0..120).flat_map(|i| join(&mut r, &format!("u{i}"), i)).collect();
        let lines: Vec<&RoomEvent> = events.iter().filter(|e| matches!(e, RoomEvent::Message { .. })).collect();
        assert_eq!(lines.len(), 3);
        let last = events.last().unwrap();
        assert_eq!(text(last).matches(", ").count() + 1, 20);
        assert_eq!(text(&events[49]).matches(", ").count() + 1, 50);
        assert_eq!(text(&events[50]), "joined: u50");
    }

    #[test]
    fn v108_03_names_go_out_on_their_own() {
        let presence = |e: &RoomEvent| match e {
            RoomEvent::Message { message } | RoomEvent::Update { message } => {
                message.notice.as_ref().unwrap().presence.clone().unwrap()
            }
            other => panic!("{other:?}"),
        };
        let mut r = room();
        let p = presence(&part(&mut r, "ana", 0)[0]);
        assert!(!p.joined);
        assert_eq!(p.names, vec!["ana".to_owned()]);
        let mut last = Vec::new();
        for i in 0..12 {
            last = join(&mut r, &format!("user{i}"), i);
        }
        let p = presence(&last[0]);
        assert!(p.joined);
        assert_eq!((p.names.len(), p.names[11].as_str()), (12, "user11"));
    }

    #[test]
    fn lines_update_even_after_chat_moved_on() {
        let mut r = room();
        join(&mut r, "ana", 0);
        feed(&mut r, "@id=x;user-id=5;tmi-sent-ts=1 :zed!zed@zed.tmi.twitch.tv PRIVMSG #chan :hi", 500);
        let ev = join(&mut r, "bob", 1000);
        assert!(matches!(ev[0], RoomEvent::Update { .. }));
        assert_eq!(text(&ev[0]), "joined: ana, bob");
    }

    #[test]
    fn our_own_and_anonymous_joins_are_not_lines() {
        let mut r = room();
        assert!(join(&mut r, "me", 0).is_empty());
        assert!(part(&mut r, "justinfan123", 0).is_empty());
    }
}
