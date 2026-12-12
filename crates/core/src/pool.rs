//! V114-M22 Shared copies of values that repeat across chat lines and channels: one `Arc` per
//! distinct value (a chatter's name and badges, an emote id), handed out to every user.
//!
//! The pool holds one strong reference per value. Each time it has grown to twice the size it
//! had after the last sweep, it drops the values nobody else holds any more, so it never
//! outgrows what is in use by much; past `cap` live values it stops adding and hands out
//! unshared copies instead.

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
}

/// The first sweep happens at this many values.
const FIRST_SWEEP: usize = 1024;

impl<T: ?Sized + Eq + Hash> Pool<T> {
    pub fn new(cap: usize) -> Self {
        Self {
            inner: Mutex::new(Inner {
                set: HashSet::new(),
                sweep_at: FIRST_SWEEP,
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
        if inner.set.len() >= inner.sweep_at {
            inner.set.retain(|a| Arc::strong_count(a) > 1);
            inner.sweep_at = (inner.set.len() * 2).max(FIRST_SWEEP);
        }
        if inner.set.len() < self.cap {
            inner.set.insert(made.clone());
        }
    }

    /// Drops the values only the pool still holds.
    pub fn sweep(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.set.retain(|a| Arc::strong_count(a) > 1);
        inner.sweep_at = (inner.set.len() * 2).max(FIRST_SWEEP);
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
}
