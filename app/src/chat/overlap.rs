//! V117-16 (replaces V114-44, which left such a message out of Global mentions) A message that
//! a chat's own highlight and a Global mentions row both match shows in both places: the chat's
//! Mentions or feed, and Global mentions. It pings once. An open chat's line is screened before
//! the global list sees it, so its ping comes first and the global path stays quiet; when the
//! firehose beats the chat, the chat's sound and pop-up are already taken (`mention::notify`).

use std::collections::VecDeque;
use std::time::Instant;

use super::mention::{known, remember};

/// Ids a chat's own highlight pinged, kept as long as the mention sound's dedupe keeps them.
#[derive(Default)]
pub(super) struct Overlap {
    pinged: VecDeque<(String, Instant)>,
}

impl Overlap {
    /// A chat's own highlight pinged `id`.
    pub(super) fn chat_pinged(&mut self, id: &str, now: Instant) {
        remember(&mut self.pinged, id, now);
    }

    /// Whether the global path may ping `id`: not when a chat's own highlight did.
    pub(super) fn may_ping(&mut self, id: &str, now: Instant) -> bool {
        !known(&mut self.pinged, id, now)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    // V117-16 The chat pinged m1: the global copy of m1 stays quiet, other messages don't.
    #[test]
    fn v117_16_a_message_the_chat_pinged_does_not_ping_again() {
        let (mut o, t) = (Overlap::default(), Instant::now());
        assert!(o.may_ping("m1", t), "nothing pinged yet");
        o.chat_pinged("m1", t);
        assert!(!o.may_ping("m1", t + Duration::from_millis(5)));
        assert!(!o.may_ping("m1", t + Duration::from_secs(2)), "asking twice doesn't forget it");
        assert!(o.may_ping("m2", t));
        assert!(o.may_ping("", t), "no id: never taken");
    }
}
