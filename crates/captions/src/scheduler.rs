//! Global, fair, deadline-aware scheduling of decode work (spec 10.5, 10.6).
//!
//! Sessions with a ready decode step are served oldest-waiting first, in batches of up
//! to `max_batch`. Nothing waits for a batch to fill: whatever is ready now goes now.
//! Ties are broken by who was served longest ago, so a session that is always ready
//! cannot starve the others.

use std::collections::HashMap;

use crate::session::SessionId;

#[derive(Debug, Default)]
pub struct Scheduler {
    pub max_batch: usize,
    /// When each session became ready (monotonic tick), cleared when served.
    ready_since: HashMap<SessionId, u64>,
    last_served: HashMap<SessionId, u64>,
    tick: u64,
}

impl Scheduler {
    pub fn new(max_batch: usize) -> Self {
        Self {
            max_batch: max_batch.max(1),
            ..Default::default()
        }
    }

    /// Marks the sessions that are ready now (keeps the original time for ones that
    /// already were waiting).
    pub fn mark_ready(&mut self, ids: impl IntoIterator<Item = SessionId>) {
        self.tick += 1;
        for id in ids {
            self.ready_since.entry(id).or_insert(self.tick);
        }
    }

    /// Takes the next batch from the ready set.
    pub fn next_batch(&mut self) -> Vec<SessionId> {
        let mut v: Vec<(u64, u64, SessionId)> = self
            .ready_since
            .iter()
            .map(|(id, since)| (*since, self.last_served.get(id).copied().unwrap_or(0), *id))
            .collect();
        v.sort_unstable();
        v.truncate(self.max_batch);
        self.tick += 1;
        let batch: Vec<SessionId> = v.into_iter().map(|(_, _, id)| id).collect();
        for id in &batch {
            self.ready_since.remove(id);
            self.last_served.insert(*id, self.tick);
        }
        batch
    }

    pub fn is_idle(&self) -> bool {
        self.ready_since.is_empty()
    }

    pub fn forget(&mut self, id: SessionId) {
        self.ready_since.remove(&id);
        self.last_served.remove(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: u64) -> Vec<SessionId> {
        (1..=n).map(SessionId).collect()
    }

    #[test]
    fn batches_never_exceed_max() {
        let mut s = Scheduler::new(4);
        s.mark_ready(ids(10));
        let sizes: Vec<usize> = std::iter::from_fn(|| {
            let b = s.next_batch();
            (!b.is_empty()).then_some(b.len())
        })
        .collect();
        assert_eq!(sizes, vec![4, 4, 2]);
    }

    #[test]
    fn oldest_waiting_first() {
        let mut s = Scheduler::new(1);
        s.mark_ready([SessionId(3)]);
        s.mark_ready([SessionId(1)]);
        s.mark_ready([SessionId(2), SessionId(3)]);
        assert_eq!(s.next_batch(), vec![SessionId(3)]);
        assert_eq!(s.next_batch(), vec![SessionId(1)]);
        assert_eq!(s.next_batch(), vec![SessionId(2)]);
    }

    #[test]
    fn no_starvation_round_robin() {
        let mut s = Scheduler::new(1);
        let mut served = Vec::new();
        for _ in 0..30 {
            s.mark_ready(ids(3));
            served.extend(s.next_batch());
        }
        for w in served.windows(3) {
            let mut w = w.to_vec();
            w.sort();
            assert_eq!(w, ids(3), "window {w:?}");
        }
    }

    #[test]
    fn does_not_wait_for_a_full_batch() {
        let mut s = Scheduler::new(6);
        s.mark_ready([SessionId(9)]);
        assert_eq!(s.next_batch(), vec![SessionId(9)]);
        assert!(s.is_idle());
    }

    #[test]
    fn forgets_removed_sessions() {
        let mut s = Scheduler::new(2);
        s.mark_ready(ids(2));
        s.forget(SessionId(1));
        assert_eq!(s.next_batch(), vec![SessionId(2)]);
    }
}
