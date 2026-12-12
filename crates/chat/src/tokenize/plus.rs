//! V114-43 cyex.tv emote modifiers: an emote name, then one to three codes each after a `+`
//! (`KEKW+w`, `catJAM+f+rb`). Contract: cyex.tv ADR 0068 and its `crates/shared/src/modifiers.rs`.
//! The table comes from cyex.tv's `emoteModifiers` once a session ([`set_table`]); the built-in
//! copy stands in until then and when it fails. Only codes the deck can draw count.

use std::sync::{Arc, RwLock};

/// Codes one emote takes at most; more and the word stays plain text.
pub const MAX_CODES: usize = 3;
/// Modified emotes one message shows at most; past that they show as their plain emote.
pub const MAX_PER_MESSAGE: usize = 8;

/// One modifier the deck draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Code {
    /// Lowercase, case-sensitive: `w`, `fv`, `rb`.
    pub code: &'static str,
    /// It animates: left off under `Still` (and by the UI under reduced motion).
    pub moving: bool,
}

const fn c(code: &'static str, moving: bool) -> Code {
    Code { code, moving }
}

/// cyex.tv's table as of 2026/12/11, in its order. The UI draws exactly these (emotes.css `tvm-*`).
pub const BUILT_IN: [Code; 10] = [
    c("w", false),
    c("t", false),
    c("f", false),
    c("fv", false),
    c("sm", false),
    c("g", false),
    c("o", false),
    c("s", true),
    c("sh", true),
    c("rb", true),
];

/// `o`: drawn on the emote before it.
pub const OVER: &str = "o";

/// A channel's choice (cyex.tv's `modifiers`): every code, only the still ones, or none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    All,
    Still,
    Off,
}

impl Mode {
    /// REST's `all`/`still`/`off` or GraphQL's `ALL`/`STILL`/`OFF`; anything else is `All`, the
    /// default.
    pub fn parse(s: &str) -> Self {
        if s.eq_ignore_ascii_case("still") {
            Self::Still
        } else if s.eq_ignore_ascii_case("off") {
            Self::Off
        } else {
            Self::All
        }
    }

    fn allows(self, code: &Code) -> bool {
        match self {
            Self::All => true,
            Self::Still => !code.moving,
            Self::Off => false,
        }
    }
}

static TABLE: RwLock<Option<Arc<[Code]>>> = RwLock::new(None);

/// The table in use: cyex.tv's when it answered, else the built-in one.
pub fn table() -> Arc<[Code]> {
    TABLE
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .unwrap_or_else(|| Arc::from(&BUILT_IN[..]))
}

/// Takes cyex.tv's `emoteModifiers` (code, moving) for the rest of the session.
pub fn set_table(rows: &[(String, bool)]) {
    let known = known(rows);
    *TABLE.write().unwrap_or_else(|p| p.into_inner()) = Some(known.into());
}

/// cyex.tv's rows the deck can draw, with cyex.tv's `moving`. A code the deck doesn't know is
/// left out, so a word with it stays plain text; an empty answer keeps the built-in table.
pub fn known(rows: &[(String, bool)]) -> Vec<Code> {
    let out: Vec<Code> = rows
        .iter()
        .filter_map(|(code, moving)| {
            BUILT_IN
                .iter()
                .find(|b| b.code == code)
                .map(|b| c(b.code, *moving))
        })
        .fold(Vec::new(), |mut v, code| {
            if !v.iter().any(|x: &Code| x.code == code.code) {
                v.push(code);
            }
            v
        });
    if out.is_empty() { BUILT_IN.to_vec() } else { out }
}

/// A word as its base name, its distinct codes in typed order, and what followed the base
/// (`+w+w`, kept for copying). `None` (plain text) without a `+`, with an empty base or code, an
/// unknown or wrong-case code, or more than [`MAX_CODES`] distinct codes. Whether the base is
/// an emote is the caller's check.
pub fn parse<'w>(word: &'w str, table: &[Code]) -> Option<(&'w str, &'w str, Vec<Code>)> {
    let at = word.find('+')?;
    let (base, tail) = word.split_at(at);
    if base.is_empty() || word.contains(char::is_whitespace) {
        return None;
    }
    let mut codes: Vec<Code> = Vec::with_capacity(MAX_CODES);
    for part in tail[1..].split('+') {
        let code = table.iter().find(|c| c.code == part)?;
        if !codes.iter().any(|c| c.code == code.code) {
            codes.push(*code);
        }
    }
    (codes.len() <= MAX_CODES).then_some((base, tail, codes))
}

/// The codes `mode` shows.
pub fn allowed(codes: Vec<Code>, mode: Mode) -> Vec<Code> {
    codes.into_iter().filter(|c| mode.allows(c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(word: &str) -> Option<(&str, Vec<&'static str>)> {
        parse(word, &BUILT_IN).map(|(base, _, c)| (base, c.iter().map(|c| c.code).collect()))
    }

    #[test]
    fn parses_known_codes_in_order() {
        assert_eq!(codes("KEKW+w"), Some(("KEKW", vec!["w"])));
        assert_eq!(codes("KEKW+f+rb"), Some(("KEKW", vec!["f", "rb"])));
        assert_eq!(codes("catJAM+f+rb+sm"), Some(("catJAM", vec!["f", "rb", "sm"])));
        assert_eq!(parse("KEKW+w+w", &BUILT_IN).unwrap().1, "+w+w", "the tail as typed");
    }

    #[test]
    fn plain_words_unknown_and_wrong_case_codes_stay_text() {
        for word in ["KEKW", "", "+", "KEKW+zz", "KEKW+x", "KEKW+w+zz", "KEKW+W", "KEKW+Rb"] {
            assert_eq!(codes(word), None, "{word}");
        }
    }

    #[test]
    fn more_than_three_distinct_codes_stay_text() {
        assert_eq!(codes("KEKW+w+f+s+t"), None);
        assert_eq!(codes("KEKW+w+f+g+s"), None);
        assert_eq!(codes("KEKW+w+f+g"), Some(("KEKW", vec!["w", "f", "g"])));
    }

    #[test]
    fn repeats_count_once() {
        assert_eq!(codes("KEKW+w+w"), Some(("KEKW", vec!["w"])));
        assert_eq!(codes("KEKW+w+f+w+f+g"), Some(("KEKW", vec!["w", "f", "g"])));
        assert_eq!(codes("KEKW+w+f+g+w+s"), None);
    }

    #[test]
    fn empty_parts_stay_text() {
        for word in ["KEKW+", "+w", "a++w", "a+w+", "KEKW +w"] {
            assert_eq!(codes(word), None, "{word}");
        }
    }

    #[test]
    fn modes_drop_what_they_must() {
        let (_, _, c) = parse("KEKW+w+s", &BUILT_IN).unwrap();
        assert_eq!(allowed(c.clone(), Mode::All).len(), 2);
        assert_eq!(allowed(c.clone(), Mode::Still), [BUILT_IN[0]]);
        assert!(allowed(c, Mode::Off).is_empty());
        assert_eq!(Mode::parse("STILL"), Mode::Still);
        assert_eq!(Mode::parse("off"), Mode::Off);
        assert_eq!(Mode::parse("ALL"), Mode::All);
        assert_eq!(Mode::parse("new"), Mode::All, "unknown means the default");
    }

    #[test]
    fn the_served_table_keeps_only_what_the_deck_draws() {
        let rows = |v: &[(&str, bool)]| v.iter().map(|(c, m)| ((*c).to_owned(), *m)).collect::<Vec<_>>();
        let t = known(&rows(&[("w", false), ("zz", false), ("rb", false), ("w", true)]));
        assert_eq!(t, [c("w", false), c("rb", false)], "cyex.tv's moving flag, new codes out");
        // A code the deck draws but cyex.tv no longer lists is unknown now.
        assert_eq!(parse("KEKW+f", &t), None);
        assert_eq!(known(&[]), BUILT_IN.to_vec(), "an empty answer keeps the built-in table");
        assert_eq!(known(&rows(&[("zz", true)])), BUILT_IN.to_vec());
    }
}
