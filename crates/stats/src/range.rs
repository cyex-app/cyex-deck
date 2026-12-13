//! V115-ST2 Interval maths: union, subtract, length. Wall time in ms (`i64`) and media
//! seconds (`f64`) use the same code.

use std::ops::{Add, Sub};

pub trait Point: Copy + PartialOrd + Add<Output = Self> + Sub<Output = Self> + Default {}
impl Point for i64 {}
impl Point for f64 {}

/// Sorted, merged; intervals closer than `tol` become one. Empty ones go.
pub fn union<T: Point>(mut v: Vec<(T, T)>, tol: T) -> Vec<(T, T)> {
    v.retain(|(a, b)| b > a);
    v.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<(T, T)> = Vec::with_capacity(v.len());
    for (a, b) in v {
        match out.last_mut() {
            Some(last) if a <= last.1 + tol => {
                if b > last.1 {
                    last.1 = b;
                }
            }
            _ => out.push((a, b)),
        }
    }
    out
}

/// What of `(a, b)` isn't covered by `taken` (sorted and merged, as `union` returns).
pub fn subtract<T: Point>(a: T, b: T, taken: &[(T, T)]) -> Vec<(T, T)> {
    let mut out = Vec::new();
    let mut from = a;
    for &(s, e) in taken {
        if e <= from {
            continue;
        }
        if s >= b {
            break;
        }
        if s > from {
            out.push((from, s));
        }
        if e > from {
            from = e;
        }
        if from >= b {
            return out;
        }
    }
    if from < b {
        out.push((from, b));
    }
    out
}

pub fn length<T: Point>(v: &[(T, T)]) -> T {
    v.iter().fold(T::default(), |acc, &(a, b)| acc + (b - a))
}

/// Adds `(a, b)` to a merged list, keeping it merged.
pub fn insert<T: Point>(v: &mut Vec<(T, T)>, a: T, b: T, tol: T) {
    let mut all = std::mem::take(v);
    all.push((a, b));
    *v = union(all, tol);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn union_merges_with_tolerance() {
        assert_eq!(union(vec![(5, 9), (0, 3), (3, 4), (20, 30)], 0), vec![(0, 4), (5, 9), (20, 30)]);
        assert_eq!(union(vec![(0, 3), (4, 6)], 1), vec![(0, 6)]);
        assert_eq!(union(vec![(0.0, 10.0), (10.9, 20.0)], 1.0), vec![(0.0, 20.0)]);
        assert_eq!(union(vec![(0.0, 10.0), (11.5, 20.0)], 1.0).len(), 2);
        assert!(union::<i64>(vec![(3, 3), (5, 4)], 0).is_empty());
    }

    #[test]
    fn subtract_leaves_the_gaps() {
        let taken = vec![(10, 20), (30, 40)];
        assert_eq!(subtract(0, 50, &taken), vec![(0, 10), (20, 30), (40, 50)]);
        assert_eq!(subtract(12, 18, &taken), Vec::<(i64, i64)>::new());
        assert_eq!(subtract(15, 35, &taken), vec![(20, 30)]);
        assert_eq!(subtract(41, 45, &taken), vec![(41, 45)]);
    }

    #[test]
    fn same_stream_from_two_windows_counts_once() {
        // Window A 0..60 s, window B 30..90 s of the same stream.
        let a = (0i64, 60_000);
        let b = (30_000i64, 90_000);
        assert_eq!(length(&union(vec![a, b], 0)), 90_000);
        let mut taken = vec![a];
        let fresh = subtract(b.0, b.1, &taken);
        assert_eq!(fresh, vec![(60_000, 90_000)]);
        insert(&mut taken, b.0, b.1, 0);
        assert_eq!(taken, vec![(0, 90_000)]);
    }

    #[test]
    fn two_streams_at_once_count_per_channel_and_once_in_total() {
        let x = vec![(0i64, 3_600_000)];
        let y = vec![(1_800_000i64, 5_400_000)];
        assert_eq!(length(&x), 3_600_000);
        assert_eq!(length(&y), 3_600_000);
        let total = union([x, y].concat(), 0);
        assert_eq!(length(&total), 5_400_000);
    }
}
