//! Quality metrics (benchmark-v1.md 4.2). Tokens are already normalised.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Ok,
    Sub,
    Del,
    Ins,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub n: usize,
    pub sub: usize,
    pub del: usize,
    pub ins: usize,
}

impl Counts {
    pub fn errors(&self) -> usize {
        self.sub + self.del + self.ins
    }

    /// Error rate; with an empty reference every insertion counts as 1.
    pub fn rate(&self) -> f64 {
        if self.n == 0 {
            self.ins as f64
        } else {
            self.errors() as f64 / self.n as f64
        }
    }

    pub fn add(&mut self, o: Counts) {
        self.n += o.n;
        self.sub += o.sub;
        self.del += o.del;
        self.ins += o.ins;
    }
}

/// Levenshtein alignment with unit costs. Backtrace prefers match/sub, then deletion,
/// then insertion.
pub fn align(r: &[String], h: &[String]) -> (Counts, Vec<Op>) {
    let (n, m) = (r.len(), h.len());
    let w = m + 1;
    let mut d = vec![0u32; (n + 1) * w];
    for i in 0..=n {
        d[i * w] = i as u32;
    }
    for (j, v) in d.iter_mut().enumerate().take(m + 1) {
        *v = j as u32;
    }
    for i in 1..=n {
        for j in 1..=m {
            let c = u32::from(r[i - 1] != h[j - 1]);
            d[i * w + j] = (d[(i - 1) * w + j - 1] + c)
                .min(d[(i - 1) * w + j] + 1)
                .min(d[i * w + j - 1] + 1);
        }
    }
    let mut ops = Vec::with_capacity(n.max(m));
    let (mut i, mut j) = (n, m);
    let mut c = Counts {
        n,
        ..Default::default()
    };
    while i > 0 || j > 0 {
        let cur = d[i * w + j];
        if i > 0 && j > 0 {
            let same = r[i - 1] == h[j - 1];
            if cur == d[(i - 1) * w + j - 1] + u32::from(!same) {
                if same {
                    ops.push(Op::Ok);
                } else {
                    ops.push(Op::Sub);
                    c.sub += 1;
                }
                i -= 1;
                j -= 1;
                continue;
            }
        }
        if i > 0 && cur == d[(i - 1) * w + j] + 1 {
            ops.push(Op::Del);
            c.del += 1;
            i -= 1;
        } else {
            ops.push(Op::Ins);
            c.ins += 1;
            j -= 1;
        }
    }
    ops.reverse();
    (c, ops)
}

/// Reference first token missing from the first 3 hypothesis tokens.
pub fn missing_beginning(r: &[String], h: &[String]) -> bool {
    match r.first() {
        None => false,
        Some(first) => !h.iter().take(3).any(|x| x == first),
    }
}

pub fn missing_ending(r: &[String], h: &[String]) -> bool {
    match r.last() {
        None => false,
        Some(last) => !h.iter().rev().take(3).any(|x| x == last),
    }
}

/// Counts n-grams (n = 1..4) repeated `times`+ in a row, scanning left to right.
fn repeats(t: &[String], times: usize) -> Vec<Vec<String>> {
    let mut found = Vec::new();
    for n in 1..=4 {
        let mut i = 0;
        while i + n * times <= t.len() {
            let g = &t[i..i + n];
            let mut k = 1;
            while i + n * (k + 1) <= t.len() && &t[i + n * k..i + n * (k + 1)] == g {
                k += 1;
            }
            if k >= times {
                found.push(g.to_vec());
                i += n * k;
            } else {
                i += 1;
            }
        }
    }
    found
}

fn contains_run(t: &[String], g: &[String], times: usize) -> bool {
    let n = g.len();
    let need = n * times;
    (0..=t.len().saturating_sub(need))
        .any(|i| t.len() >= need && (0..times).all(|k| t[i + n * k..i + n * (k + 1)] == *g))
}

/// n-grams repeated 4+ times in a row in the hypothesis and not in the reference.
pub fn repeat_loops(r: &[String], h: &[String]) -> usize {
    repeats(h, 4).iter().filter(|g| !contains_run(r, g, 4)).count()
}

/// n-grams immediately repeated in the hypothesis where the reference has no such repeat.
pub fn duplicates(r: &[String], h: &[String]) -> usize {
    repeats(h, 2).iter().filter(|g| !contains_run(r, g, 2)).count()
}

/// Runs of 4+ consecutive insertions in the alignment.
pub fn hallucinated_runs(ops: &[Op]) -> usize {
    let mut runs = 0;
    let mut cur = 0;
    for op in ops.iter().chain(std::iter::once(&Op::Ok)) {
        if *op == Op::Ins {
            cur += 1;
        } else {
            if cur >= 4 {
                runs += 1;
            }
            cur = 0;
        }
    }
    runs
}

fn ngrams(t: &[String], n: usize) -> Vec<&[String]> {
    if t.len() < n {
        Vec::new()
    } else {
        t.windows(n).collect()
    }
}

/// Hypothesis 4-grams found in another stream's reference but not in the own one.
pub fn contamination(own: &[String], others: &[&[String]], h: &[String]) -> usize {
    let own4 = ngrams(own, 4);
    ngrams(h, 4)
        .into_iter()
        .filter(|g| !own4.contains(g))
        .filter(|g| others.iter().any(|o| ngrams(o, 4).contains(g)))
        .count()
}

/// Linear-interpolated percentile (`p` in 0..=100). Empty -> NaN.
pub fn percentile(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let idx = p / 100.0 * (s.len() - 1) as f64;
    let lo = idx.floor() as usize;
    let hi = idx.ceil() as usize;
    s[lo] + (s[hi] - s[lo]) * (idx - lo as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{chars, normalize, words};

    fn w(s: &str) -> Vec<String> {
        words(s)
    }

    #[test]
    fn wer_identical_is_zero() {
        let (c, _) = align(&w("a b c"), &w("a b c"));
        assert_eq!(c.errors(), 0);
        assert_eq!(c.rate(), 0.0);
    }

    #[test]
    fn wer_hand_case() {
        let (c, _) = align(&w("the cat sat on the mat"), &w("the cat sit on mat"));
        assert_eq!((c.sub, c.del, c.ins, c.n), (1, 1, 0, 6));
        assert!((c.rate() - 2.0 / 6.0).abs() < 1e-12);
    }

    #[test]
    fn wer_insertions() {
        let (c, _) = align(&w("a b"), &w("a x b y"));
        assert_eq!((c.sub, c.del, c.ins), (0, 0, 2));
        assert_eq!(c.rate(), 1.0);
    }

    #[test]
    fn wer_empty_ref() {
        let (c, _) = align(&w(""), &w("a"));
        assert_eq!(c.errors(), 1);
        assert_eq!(c.rate(), 1.0);
    }

    #[test]
    fn cer_hand_case() {
        let (c, _) = align(&chars(&normalize("abcd")), &chars(&normalize("abd")));
        assert_eq!(c.rate(), 0.25);
        let (k, _) = align(
            &chars(&normalize("안녕 하세요")),
            &chars(&normalize("안녕하세오")),
        );
        assert_eq!((k.n, k.errors()), (5, 1));
    }

    #[test]
    fn missing_beginning_cases() {
        assert!(missing_beginning(&w("hello there"), &w("there you")));
        assert!(!missing_beginning(&w("hello there"), &w("uh hello there")));
    }

    #[test]
    fn missing_ending_cases() {
        assert!(missing_ending(&w("see you later"), &w("see you")));
        assert!(!missing_ending(&w("see you later"), &w("see you later on")));
    }

    #[test]
    fn repeat_loop_cases() {
        assert_eq!(repeat_loops(&w("go"), &w("go go go go")), 1);
        assert_eq!(repeat_loops(&w("go"), &w("go go go")), 0);
        assert_eq!(repeat_loops(&w("go go go go"), &w("go go go go")), 0);
    }

    #[test]
    fn duplicate_cases() {
        assert_eq!(duplicates(&w("the cat"), &w("the the cat")), 1);
        assert_eq!(duplicates(&w("the the cat"), &w("the the cat")), 0);
    }

    #[test]
    fn hallucinated_run_cases() {
        let (_, ops) = align(&w("a b"), &w("a w x y z b"));
        assert_eq!(hallucinated_runs(&ops), 1);
        let (_, ops) = align(&w("a b"), &w("a w x y b"));
        assert_eq!(hallucinated_runs(&ops), 0);
    }

    #[test]
    fn contamination_case() {
        let own = w("one two three four five");
        let other = w("red green blue black white");
        let h = w("one two green blue black white");
        assert_eq!(contamination(&own, &[&other], &h), 1);
    }

    #[test]
    fn percentiles() {
        let v: Vec<f64> = (1..=10).map(f64::from).collect();
        assert!((percentile(&v, 50.0) - 5.5).abs() < 1e-12);
        assert!((percentile(&v, 95.0) - 9.55).abs() < 1e-12);
    }
}
