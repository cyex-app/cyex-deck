//! Partial/final caption stabilisation (spec 11).
//!
//! A word is committed once it has kept the same position and spelling for
//! `commit_after` partial updates; committed words stay on screen even if a later
//! partial briefly drops them, so the start of a sentence does not flicker. The final
//! replaces everything. Runaway decoder loops (an n-gram repeated 4+ times in a row)
//! are cut back to 3 repeats; real repeats up to 3 are left alone.

/// What to show after an update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Nothing changed on screen.
    Same,
    Partial {
        text: String,
        revision: u32,
    },
    Final {
        text: String,
        revision: u32,
    },
}

#[derive(Debug)]
pub struct Stabiliser {
    pub commit_after: u32,
    /// Chars after which an utterance is forced to a final.
    pub max_chars: usize,
    committed: Vec<String>,
    last_words: Vec<String>,
    /// How many updates each word position has stayed the same.
    age: Vec<u32>,
    shown: String,
    revision: u32,
}

impl Default for Stabiliser {
    fn default() -> Self {
        Self::new(2, 360)
    }
}

/// Cuts any n-gram (n = 1..4) repeated more than 3 times in a row down to 3.
pub fn collapse_loops(words: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    for w in words {
        out.push(w.clone());
        for n in 1..=4 {
            // After pushing, if the tail holds 4 copies of the same n-gram, drop one.
            if out.len() >= 4 * n {
                let l = out.len();
                let g = &out[l - n..];
                let four = (1..4).all(|k| &out[l - n * (k + 1)..l - n * k] == g);
                if four {
                    out.truncate(l - n);
                    break;
                }
            }
        }
    }
    out
}

fn words(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_owned).collect()
}

impl Stabiliser {
    pub fn new(commit_after: u32, max_chars: usize) -> Self {
        Self {
            commit_after,
            max_chars,
            committed: Vec::new(),
            last_words: Vec::new(),
            age: Vec::new(),
            shown: String::new(),
            revision: 0,
        }
    }

    /// Feeds the backend's text for the current utterance.
    pub fn partial(&mut self, raw: &str) -> Shown {
        let w = collapse_loops(&words(raw));
        // Age per position.
        let mut age = Vec::with_capacity(w.len());
        for (i, word) in w.iter().enumerate() {
            let same = self.last_words.get(i) == Some(word);
            age.push(if same {
                self.age.get(i).copied().unwrap_or(0) + 1
            } else {
                0
            });
        }
        // A decoder that really moved on (2+ words past the committed ones, which no
        // longer match) wins: keep only the common prefix committed.
        let agrees = w.len() >= self.committed.len() && w[..self.committed.len()] == self.committed[..];
        if !agrees && w.len() >= self.committed.len() + 2 {
            let common = self.committed.iter().zip(&w).take_while(|(a, b)| a == b).count();
            self.committed.truncate(common);
        }
        // Commit the longest prefix whose words are old enough and still agree. The last
        // word never commits: it may still be growing (sub-word tokens).
        let mut n = 0;
        while n + 1 < w.len() && age[n] >= self.commit_after {
            n += 1;
        }
        if n > self.committed.len() && w[..self.committed.len()] == self.committed[..] {
            self.committed = w[..n].to_vec();
        }
        self.last_words = w.clone();
        self.age = age;
        // Display: committed words, then whatever the decoder has after them.
        let tail: &[String] =
            if w.len() >= self.committed.len() && w[..self.committed.len()] == self.committed[..] {
                &w[self.committed.len()..]
            } else {
                &[]
            };
        let mut all = self.committed.clone();
        all.extend_from_slice(tail);
        let text = all.join(" ");
        if text.len() > self.max_chars {
            return self.finalize(&text);
        }
        if text == self.shown || text.is_empty() {
            return Shown::Same;
        }
        self.shown = text.clone();
        self.revision += 1;
        Shown::Partial {
            text,
            revision: self.revision,
        }
    }

    /// The utterance is over; `raw` is the backend's final text.
    pub fn finalize(&mut self, raw: &str) -> Shown {
        let text = collapse_loops(&words(raw)).join(" ");
        let rev = self.revision + 1;
        self.committed.clear();
        self.last_words.clear();
        self.age.clear();
        self.shown.clear();
        self.revision = 0;
        if text.is_empty() {
            return Shown::Same;
        }
        Shown::Final { text, revision: rev }
    }

    pub fn reset(&mut self) {
        self.committed.clear();
        self.last_words.clear();
        self.age.clear();
        self.shown.clear();
        self.revision = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        words(s)
    }

    fn text(s: Shown) -> String {
        match s {
            Shown::Partial { text, .. } | Shown::Final { text, .. } => text,
            Shown::Same => "<same>".into(),
        }
    }

    #[test]
    fn stable_prefix_never_shrinks_within_an_utterance() {
        let mut s = Stabiliser::new(2, 360);
        s.partial("hello");
        s.partial("hello there");
        s.partial("hello there you"); // "hello" committed (age 2)
        // Decoder briefly drops the first word.
        assert_eq!(text(s.partial("there you")), "hello");
        assert_eq!(text(s.partial("hello there you go")), "hello there you go");
    }

    #[test]
    fn final_replaces_everything() {
        let mut s = Stabiliser::new(2, 360);
        for _ in 0..3 {
            s.partial("hello there");
        }
        assert_eq!(text(s.finalize("hello their")), "hello their");
        assert_eq!(text(s.partial("next")), "next");
    }

    #[test]
    fn no_event_when_display_unchanged() {
        let mut s = Stabiliser::default();
        assert!(matches!(s.partial("a b"), Shown::Partial { .. }));
        assert_eq!(s.partial("a b"), Shown::Same);
    }

    #[test]
    fn empty_partials_emit_nothing() {
        let mut s = Stabiliser::default();
        assert_eq!(s.partial(""), Shown::Same);
        assert_eq!(s.partial("   "), Shown::Same);
        assert_eq!(s.finalize(""), Shown::Same);
    }

    #[test]
    fn collapses_runaway_loops_but_keeps_three_repeats() {
        assert_eq!(collapse_loops(&w("go go go go go go")), w("go go go"));
        assert_eq!(collapse_loops(&w("a b a b a b a b")), w("a b a b a b"));
        assert_eq!(collapse_loops(&w("go go go")), w("go go go"));
        assert_eq!(collapse_loops(&w("x a b a b a b a b y")), w("x a b a b a b y"));
    }

    #[test]
    fn forces_final_when_text_runs_away() {
        let mut s = Stabiliser::new(2, 20);
        assert!(matches!(
            s.partial("one two three four five six"),
            Shown::Final { .. }
        ));
    }

    #[test]
    fn growing_last_word_is_not_committed() {
        let mut s = Stabiliser::new(2, 360);
        for _ in 0..3 {
            s.partial("to final");
        }
        assert_eq!(text(s.partial("to finalize a")), "to finalize a");
    }

    #[test]
    fn decoder_that_moved_on_wins() {
        let mut s = Stabiliser::new(2, 360);
        for _ in 0..3 {
            s.partial("a b c");
        }
        assert_eq!(text(s.partial("a x y z")), "a x y z");
    }

    #[test]
    fn revisions_count_up() {
        let mut s = Stabiliser::default();
        let r = |x: Shown| match x {
            Shown::Partial { revision, .. } | Shown::Final { revision, .. } => revision,
            Shown::Same => 0,
        };
        assert_eq!(r(s.partial("a")), 1);
        assert_eq!(r(s.partial("a b")), 2);
        assert_eq!(r(s.finalize("a b")), 3);
    }
}
