//! V114-13 Warnings in chat, for the channel's mods: the line of a warning keeps the warned
//! user's id, so it can say "accepted" once they acknowledge it
//! (`channel.warning.acknowledge`). Viewers' rooms get neither.

use std::sync::Arc;

use super::Room;
use crate::build;
use crate::model::{NoticeKind, NoticeUser, RoomEvent};

/// What an acknowledged warning's line gets at its end.
pub const ACCEPTED: &str = " · Acknowledged";

/// The id every warning line of `user_id` starts with. It keeps the `local-` start of the
/// deck's own lines, so nothing treats it as a Twitch message id (logs links, jump checks).
fn prefix(user_id: &str) -> String {
    format!("local-warn-{user_id}-")
}

impl Room {
    /// A mod warned `user_id`: a moderation line whose names open their usercards.
    pub fn warn_line(&mut self, user_id: &str, text: &str, mut links: Vec<NoticeUser>, now_ms: i64) -> Option<RoomEvent> {
        if !self.privileged() {
            return None;
        }
        self.colour(&mut links);
        let mut m = build::system(NoticeKind::Moderation, text, now_ms);
        m.id = format!("{}{}", prefix(user_id), m.id.trim_start_matches("local-"));
        if let Some(n) = m.notice.as_mut() {
            n.links = links;
        }
        let m = Arc::new(m);
        self.push(m.clone());
        Some(RoomEvent::Message { message: m })
    }

    /// `user_id` accepted their warning: the newest warning line about them says so, once.
    pub fn warn_read(&mut self, user_id: &str) -> Option<RoomEvent> {
        let p = prefix(user_id);
        let slot = self.buffer.iter_mut().rev().find(|b| b.id.starts_with(&p))?;
        let mut u = (**slot).clone();
        let n = u.notice.as_mut()?;
        if n.text.ends_with(ACCEPTED) {
            return None;
        }
        n.text.push_str(ACCEPTED);
        *slot = Arc::new(u);
        Some(RoomEvent::Update { message: slot.clone() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::Me;
    use crate::irc::Line;
    use crate::tokenize::NoEmotes;

    fn room(modded: bool) -> Room {
        let mut r = Room::new("chan", Some(Me::new("1", "me", "Me")));
        let badges = if modded { "moderator/1" } else { "" };
        let raw = format!("@badges={badges};mod={} :tmi.twitch.tv USERSTATE #chan", u8::from(modded));
        r.handle_line(&Line::parse(&raw).unwrap(), 1, &NoEmotes);
        r
    }

    fn text(r: &Room) -> Vec<String> {
        r.snapshot().messages.iter().filter_map(|m| m.notice.as_ref().map(|n| n.text.clone())).collect()
    }

    #[test]
    fn v114_13_an_accepted_warning_says_so_once() {
        let mut r = room(true);
        let who = vec![NoticeUser::new("Bob", "bob")];
        assert!(r.warn_line("7", "Kuni warned Bob: caps", who.clone(), 5).is_some());
        assert!(r.warn_line("7", "Kuni warned Bob: spam", who.clone(), 6).is_some());
        assert!(r.warn_read("8").is_none(), "someone else's warning");
        assert!(r.snapshot().messages.iter().all(|m| m.id.starts_with("local-warn-7-")), "still the deck's own id");
        assert!(r.warn_line("71", "x", Vec::new(), 7).is_some());
        assert!(r.warn_read("8").is_none());
        assert!(matches!(r.warn_read("7"), Some(RoomEvent::Update { .. })));
        assert!(r.warn_read("7").is_none(), "a second feed adds nothing");
        let t = text(&r);
        assert!(t.contains(&"Kuni warned Bob: caps".to_owned()), "only the newest one");
        assert!(t.contains(&"Kuni warned Bob: spam · Acknowledged".to_owned()), "{t:?}");
    }

    #[test]
    fn v114_13_viewers_get_no_warn_lines() {
        let mut r = room(false);
        assert!(r.warn_line("7", "Kuni warned Bob: caps", Vec::new(), 5).is_none());
        assert!(r.warn_read("7").is_none());
    }
}
