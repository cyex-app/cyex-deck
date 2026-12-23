//! The small steps between the dense layers. Rows are `D` wide.

use crate::pack::{D, POSITIONS};

/// Columns per attention head.
const HEAD: usize = 32;
const LANES: usize = 8;

fn total(lanes: [f32; LANES]) -> f32 {
    let s = |k: usize| lanes[k] + lanes[k + 4];
    (s(0) + s(1)) + (s(2) + s(3))
}

fn dot(a: &[f32; HEAD], b: &[f32; HEAD]) -> f32 {
    let mut sums = [0f32; LANES];
    for (a, b) in a.as_chunks::<LANES>().0.iter().zip(b.as_chunks::<LANES>().0) {
        for i in 0..LANES {
            sums[i] += a[i] * b[i];
        }
    }
    total(sums)
}

pub fn add(to: &mut [f32], x: &[f32]) {
    for (to, x) in to.iter_mut().zip(x) {
        *to += x;
    }
}

pub fn relu(x: &mut [f32]) {
    for x in x {
        *x = x.max(0.0);
    }
}

/// Mean zero and variance one for each row.
pub fn normalize(x: &mut [f32]) {
    for row in x.as_chunks_mut::<D>().0 {
        let (mut sums, mut squares) = ([0f32; LANES], [0f32; LANES]);
        for c in row.as_chunks::<LANES>().0 {
            for i in 0..LANES {
                sums[i] += c[i];
            }
        }
        let mean = total(sums) / D as f32;
        for c in row.as_chunks::<LANES>().0 {
            for i in 0..LANES {
                squares[i] += (c[i] - mean) * (c[i] - mean);
            }
        }
        let by = 1.0 / (total(squares) / D as f32 + 1e-5).sqrt();
        for x in row {
            *x = (*x - mean) * by;
        }
    }
}

pub fn affine(x: &mut [f32], (gain, offset): (&[f32], &[f32])) {
    for row in x.as_chunks_mut::<D>().0 {
        for ((x, gain), offset) in row.iter_mut().zip(gain).zip(offset) {
            *x = *x * gain + offset;
        }
    }
}

/// Each row of `q` looks at all rows of `k` and mixes the rows of `v`, per head.
pub fn attend(q: &[f32], k: &[f32], v: &[f32], scale: f32, out: &mut Vec<f32>) {
    out.clear();
    out.resize(q.len(), 0.0);
    // Each head is one chunk, so row `i`, head `h` is chunk `i * HEADS + h`.
    const HEADS: usize = D / HEAD;
    let (k, v) = (k.as_chunks::<HEAD>().0, v.as_chunks::<HEAD>().0);
    let mut weights = [0f32; POSITIONS];
    let weights = &mut weights[..k.len() / HEADS];
    for (i, (q, out)) in q
        .as_chunks::<HEAD>()
        .0
        .iter()
        .zip(out.as_chunks_mut::<HEAD>().0)
        .enumerate()
    {
        let head = i % HEADS;
        let mut most = f32::NEG_INFINITY;
        for (w, k) in weights.iter_mut().zip(k[head..].iter().step_by(HEADS)) {
            *w = dot(q, k) * scale;
            most = most.max(*w);
        }
        let mut sum = 0.0;
        for w in weights.iter_mut() {
            *w = (*w - most).exp();
            sum += *w;
        }
        for (w, v) in weights.iter().zip(v[head..].iter().step_by(HEADS)) {
            let w = w / sum;
            for (o, v) in out.iter_mut().zip(v) {
                *o += w * v;
            }
        }
    }
}

/// The first of the largest.
pub fn largest(x: &[f32]) -> usize {
    let mut best = 0;
    for (i, value) in x.iter().enumerate() {
        if *value > x[best] {
            best = i;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn largest_takes_the_first() {
        assert_eq!(largest(&[1.0, 3.0, 3.0, 2.0]), 1);
        assert_eq!(largest(&[f32::NAN, 1.0]), 0);
        assert_eq!(largest(&[]), 0);
    }

    #[test]
    fn normalized_rows() {
        let mut x: Vec<f32> = (0..2 * D).map(|i| (i * i % 101) as f32).collect();
        normalize(&mut x);
        for row in x.chunks(D) {
            let mean = row.iter().sum::<f32>() / D as f32;
            let variance = row.iter().map(|x| x * x).sum::<f32>() / D as f32;
            assert!(mean.abs() < 1e-4 && (variance - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn attention_picks_the_matching_row() {
        let q = [1.0; D];
        let mut k = vec![-1.0; 2 * D];
        k[D..].fill(1.0);
        let mut v = vec![5.0; 2 * D];
        v[D..].fill(7.0);
        let mut out = vec![];
        attend(&q, &k, &v, 1.0, &mut out);
        assert!(out.len() == D && out.iter().all(|o| (o - 7.0).abs() < 1e-5));
    }
}
