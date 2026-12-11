//! V114-09 Who is monitored or restricted here (mods only): their live lines carry a flag.

use super::Room;
use crate::model::{ChatMessage, Flag};

/// What a mod sees of a low-trust user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LowTrust {
    Monitored,
    Restricted,
}

impl LowTrust {
    /// Twitch's `low_trust_status`: `active_monitoring`, `restricted`, anything else is none.
    pub fn parse(status: &str) -> Option<Self> {
        match status {
            "active_monitoring" => Some(Self::Monitored),
            "restricted" => Some(Self::Restricted),
            _ => None,
        }
    }

    fn flag(self) -> Flag {
        match self {
            Self::Monitored => Flag::Monitored,
            Self::Restricted => Flag::Restricted,
        }
    }
}

impl Room {
    /// Sets or clears (`None`) one user's status here. Later live lines of theirs are flagged.
    pub fn set_low_trust(&mut self, user_id: &str, status: Option<LowTrust>) {
        match status {
            Some(s) => {
                self.low_trust.insert(user_id.to_owned(), s);
            }
            None => {
                self.low_trust.remove(user_id);
            }
        }
    }

    /// Replaces everything known here (a room opening or coming back from parked).
    pub fn replace_low_trust(&mut self, all: impl IntoIterator<Item = (String, LowTrust)>) {
        self.low_trust = all.into_iter().collect();
    }

    /// The flag for a live line, before rules and filters look at it. Mods only.
    pub(super) fn flag_low_trust(&self, m: &mut ChatMessage) {
        if self.low_trust.is_empty() || m.notice.is_some() || self.state.own.as_ref().and_then(|o| o.role).is_none() {
            return;
        }
        if let Some(s) = m.sender_id().and_then(|id| self.low_trust.get(id)) {
            m.set(s.flag());
        }
    }
}
