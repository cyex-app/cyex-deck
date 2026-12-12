//! V114-M22 Shared copies of values that repeat across chat lines and channels: one `Arc` per
//! distinct value (a chatter's name and badges, an emote id), handed out to every user.
//!
//! The pool holds one strong reference per value. Each time it has grown to twice the size it
//! had after the last sweep, it drops the values nobody else holds any more, so it never
//! outgrows what is in use by much; past `cap` live values it stops adding and hands out
//! unshared copies instead. V114-M30 The sweep point never passes `cap`: a full pool sweeps
//! again after `cap / 8` unshared copies, so dead values make room for new ones.

use std::borrow::Borrow;
use std::collections::HashSet;
use std::hash::Hash;
use std::sync::{Arc, Mutex};

pub struct Pool<T: ?Sized> {
    inner: Mutex<Inner<T>>,
    cap: usize,
}

struct Inner<T: ?Sized> {
    set: HashSet<Arc<T>>,
    sweep_at: usize,
    /// V114-M30 Unshared copies handed out since the last sweep (the pool was full).
    unshared: usize,
}

/// The first sweep happens at this many values.
const FIRST_SWEEP: usize = 1024;

impl<T: ?Sized + Eq + Hash> Pool<T> {
    pub fn new(cap: usize) -> Self {
        Self {
            inner: Mutex::new(Inner {
                set: HashSet::new(),
                sweep_at: FIRST_SWEEP.min(cap),
                unshared: 0,
            }),
            cap,
        }
    }

    /// The shared copy of `v`; `make` builds a new one when there is none.
    pub fn share<Q>(&self, v: &Q, make: impl FnOnce(&Q) -> Arc<T>) -> Arc<T>
    where
        Q: ?Sized,
        Arc<T>: Borrow<Q>,
        Q: Eq + Hash,
    {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(found) = inner.set.get(v) {
            return found.clone();
        }
        let made = make(v);
        self.add(&mut inner, &made);
        made
    }

    fn add(&self, inner: &mut Inner<T>, made: &Arc<T>) {
        let full = inner.set.len() >= self.cap;
        // V114-M30 A full pool that just swept and found everything live waits for an eighth of a
        // cap of misses before scanning again, so a full pool costs no scan per value.
        if inner.set.len() >= inner.sweep_at && (!full || inner.unshared >= self.cap / 8) {
            self.sweep_locked(inner);
        }
        if inner.set.len() < self.cap {
            inner.set.insert(made.clone());
        } else {
            inner.unshared += 1;
        }
    }

    fn sweep_locked(&self, inner: &mut Inner<T>) {
        inner.set.retain(|a| Arc::strong_count(a) > 1);
        // V114-M30 Past cap / 2 live values, twice the size would never be reached.
        inner.sweep_at = (inner.set.len() * 2).max(FIRST_SWEEP).min(self.cap);
        inner.unshared = 0;
    }

    /// Drops the values only the pool still holds.
    pub fn sweep(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        self.sweep_locked(&mut inner);
    }

    pub fn len(&self) -> usize {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).set.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<T: Eq + Hash> Pool<T> {
    /// The shared copy of an owned value.
    pub fn value(&self, v: T) -> Arc<T> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(found) = inner.set.get(&v) {
            return found.clone();
        }
        let made = Arc::new(v);
        self.add(&mut inner, &made);
        made
    }
}

impl Pool<str> {
    /// The shared copy of a string.
    pub fn str(&self, s: &str) -> Arc<str> {
        self.share(s, |s: &str| Arc::from(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v114_m22_equal_strings_share_one_copy() {
        let pool = Pool::<str>::new(100);
        let a = pool.str("subscriber");
        let b = pool.str(&String::from("subscriber"));
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(pool.len(), 1);
    }

    #[test]
    fn v114_m22_dropped_values_go_at_the_next_sweep() {
        let pool = Pool::<str>::new(100_000);
        let kept: Vec<_> = (0..10).map(|i| pool.str(&format!("k{i}"))).collect();
        for i in 0..5_000 {
            drop(pool.str(&format!("gone{i}")));
        }
        // Sweeps on the way kept it from holding everything it ever saw.
        assert!(pool.len() < 2 * FIRST_SWEEP + 10, "{}", pool.len());
        pool.sweep();
        assert_eq!(pool.len(), kept.len());
        drop(kept);
        pool.sweep();
        assert!(pool.is_empty());
    }

    #[test]
    fn v114_m22_past_the_cap_copies_are_unshared_but_equal() {
        let pool = Pool::<str>::new(3);
        let held: Vec<_> = (0..3).map(|i| pool.str(&i.to_string())).collect();
        let a = pool.str("x");
        let b = pool.str("x");
        assert_eq!(a, b);
        assert!(!Arc::ptr_eq(&a, &b));
        assert_eq!(pool.len(), 3);
        drop(held);
    }

    #[test]
    fn v114_m30_a_pool_over_half_its_cap_still_sweeps() {
        // 3.000 live values in a pool capped at 4.000: twice that is past the cap.
        let pool = Pool::<str>::new(4_000);
        let live: Vec<_> = (0..3_000).map(|i| pool.str(&format!("live{i}"))).collect();
        pool.sweep();
        for i in 0..10_000 {
            drop(pool.str(&format!("gone{i}")));
        }
        // At most an eighth of a cap of misses later, dead values made room.
        let asks: Vec<_> = (0..=501).map(|_| pool.str("new")).collect();
        assert!(Arc::ptr_eq(&asks[500], &asks[501]), "new values are shared again");
        assert!(Arc::ptr_eq(&live[0], &pool.str("live0")), "live ones stay shared");
        assert!(pool.len() <= 4_000);
    }
}
