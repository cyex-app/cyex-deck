//! DCT-IV of length M through one complex FFT of length M/2. With the folding
//! in `filterbank` this is the IMDCT of the standard.
//!
//! y[n] = scale * sum over k of x[k] * cos(pi / M * (n + 1/2) * (k + 1/2))
use crate::simd::*;
use std::f64::consts::PI;

pub struct Dct4 {
    /// exp(-i*pi/M*(n + 1/8)), once with the output scale and once without.
    pre: Vec<C>,
    post: Vec<C>,
    fft: Fft,
}

/// Stockham radix-4 FFT with one radix-2 pass at the end when needed.
struct Fft {
    first: Vec<[C; 3]>,
    /// Per pass: vectors per butterfly leg, then the twiddles.
    middle: Vec<(usize, Vec<[C; 3]>)>,
    halve: bool,
}

fn lanes(f: impl Fn(usize) -> (f64, f64)) -> C {
    let v: [(f64, f64); 4] = std::array::from_fn(f);
    C {
        r: v.map(|(r, _)| r as f32),
        i: v.map(|(_, i)| i as f32),
    }
}

/// `x` as four equal parts.
fn quarters<T>(x: &[T]) -> Option<[&[T]; 4]> {
    let (a, b) = x.split_at_checked(x.len() / 2)?;
    let (a0, a1) = a.split_at_checked(a.len() / 2)?;
    let (b0, b1) = b.split_at_checked(b.len() / 2)?;
    Some([a0, a1, b0, b1])
}

#[inline(always)]
fn butterfly(a: C, b: C, c: C, d: C, [w1, w2, w3]: &[C; 3]) -> [C; 4] {
    let (p, m) = (a.add(c), a.sub(c));
    let (q, n) = (b.add(d), b.sub(d));
    // i * (b - d)
    let n = C {
        r: neg(n.i),
        i: n.r,
    };
    [
        p.add(q),
        m.sub(n).mul(*w1),
        p.sub(q).mul(*w2),
        m.add(n).mul(*w3),
    ]
}

impl Fft {
    /// `n` is 4^k or 2 * 4^k, at least 16.
    fn new(n: usize) -> Self {
        let turn = |p: usize, n: usize, k: usize| {
            let a = -2.0 * PI * (p * k) as f64 / n as f64;
            (a.cos(), a.sin())
        };
        let first = (0..n / 16)
            .map(|g| [1, 2, 3].map(|k| lanes(|j| turn(4 * g + j, n, k))))
            .collect();
        let mut middle = Vec::new();
        let (mut left, mut stride) = (n / 4, 4);
        while left >= 4 {
            let twiddles = (0..left / 4)
                .map(|p| [1, 2, 3].map(|k| lanes(|_| turn(p, left, k))))
                .collect();
            middle.push((stride / 4, twiddles));
            left /= 4;
            stride *= 4;
        }
        Self {
            first,
            middle,
            halve: left == 2,
        }
    }

    /// Transforms `x`. The result is in the returned one of the two buffers.
    fn run<'a>(&self, mut x: &'a mut [C], mut y: &'a mut [C]) -> &'a mut [C] {
        self.first(x, y);
        std::mem::swap(&mut x, &mut y);
        for (width, twiddles) in &self.middle {
            Self::middle(x, y, *width, twiddles);
            std::mem::swap(&mut x, &mut y);
        }
        if self.halve {
            let half = x.len() / 2;
            if let (Some((a, b)), Some((p, q))) =
                (x.split_at_checked(half), y.split_at_mut_checked(half))
            {
                for ((a, b), (p, q)) in a.iter().zip(b).zip(p.iter_mut().zip(q)) {
                    *p = a.add(*b);
                    *q = a.sub(*b);
                }
            }
            std::mem::swap(&mut x, &mut y);
        }
        x
    }

    /// Stride 1: the vectors run over the butterflies, so the output is transposed.
    fn first(&self, x: &[C], y: &mut [C]) {
        let Some([a, b, c, d]) = quarters(x) else {
            return;
        };
        let inputs = a.iter().zip(b).zip(c.iter().zip(d));
        for ((((a, b), (c, d)), w), out) in inputs.zip(&self.first).zip(y.as_chunks_mut::<4>().0) {
            let [p, q, s, t] = butterfly(*a, *b, *c, *d, w);
            let r = transpose(p.r, q.r, s.r, t.r);
            let i = transpose(p.i, q.i, s.i, t.i);
            for (o, (r, i)) in out.iter_mut().zip(r.into_iter().zip(i)) {
                *o = C { r, i };
            }
        }
    }

    fn middle(x: &[C], y: &mut [C], width: usize, twiddles: &[[C; 3]]) {
        let Some([a, b, c, d]) = quarters(x) else {
            return;
        };
        let width = width.max(1);
        let inputs = a
            .chunks_exact(width)
            .zip(b.chunks_exact(width))
            .zip(c.chunks_exact(width).zip(d.chunks_exact(width)));
        for ((((a, b), (c, d)), w), out) in inputs.zip(twiddles).zip(y.chunks_exact_mut(4 * width))
        {
            let Some((lo, hi)) = out.split_at_mut_checked(2 * width) else {
                return;
            };
            let (Some((p, q)), Some((s, t))) = (
                lo.split_at_mut_checked(width),
                hi.split_at_mut_checked(width),
            ) else {
                return;
            };
            let outputs = p.iter_mut().zip(q).zip(s.iter_mut().zip(t));
            for (((a, b), (c, d)), ((p, q), (s, t))) in
                a.iter().zip(b).zip(c.iter().zip(d)).zip(outputs)
            {
                [*p, *q, *s, *t] = butterfly(*a, *b, *c, *d, w);
            }
        }
    }
}

#[inline(always)]
fn transpose(
    [a0, a1, a2, a3]: V,
    [b0, b1, b2, b3]: V,
    [c0, c1, c2, c3]: V,
    [d0, d1, d2, d3]: V,
) -> [V; 4] {
    [
        [a0, b0, c0, d0],
        [a1, b1, c1, d1],
        [a2, b2, c2, d2],
        [a3, b3, c3, d3],
    ]
}

impl Dct4 {
    /// `m` is 128 or 1024.
    pub fn new(m: usize, scale: f64) -> Self {
        let twiddle = |scale: f64| {
            (0..m / 8)
                .map(|g| {
                    lanes(|j| {
                        let a = -PI / m as f64 * ((4 * g + j) as f64 + 0.125);
                        (scale * a.cos(), scale * a.sin())
                    })
                })
                .collect()
        };
        Self {
            pre: twiddle(scale),
            post: twiddle(1.0),
            fft: Fft::new(m / 2),
        }
    }

    /// `x` and `y` hold M values, the two work buffers at least M/8 vectors.
    pub fn run(&self, x: &[f32], y: &mut [f32], a: &mut [C], b: &mut [C]) {
        let n = self.pre.len();
        let (Some(a), Some(b)) = (a.get_mut(..n), b.get_mut(..n)) else {
            return;
        };
        let x = x.as_chunks::<8>().0;
        for (((front, back), w), t) in x.iter().zip(x.iter().rev()).zip(&self.pre).zip(&mut *a) {
            let [r0, _, r1, _, r2, _, r3, _] = *front;
            let [_, i3, _, i2, _, i1, _, i0] = *back;
            let c = C {
                r: [r0, r1, r2, r3],
                i: [i0, i1, i2, i3],
            };
            *t = c.mul(*w);
        }
        let z = self.fft.run(a, b);
        for (z, w) in z.iter_mut().zip(&self.post) {
            *z = z.mul(*w);
        }
        for ((front, back), out) in z.iter().zip(z.iter().rev()).zip(y.as_chunks_mut::<8>().0) {
            let [r0, r1, r2, r3] = front.r;
            let [i0, i1, i2, i3] = neg(back.i);
            *out = [r0, i3, r1, i2, r2, i1, r3, i0];
        }
    }
}
