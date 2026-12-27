//! V119-20 Words of streams that the translation models take for something else: "un directo" (a
//! live stream) became "a direct". Each is swapped for a word with the same meaning that they know,
//! and only right after the words that make the meaning clear. Chosen and checked with sentences:
//! `.claude/runs/2026-12-27-night/words`. Not the French "chat": the owner prefers the cat.

use std::borrow::Cow;

struct Swap {
    word: &'static str,
    /// One of these stands right before it.
    after: &'static [&'static str],
    to: &'static str,
}

const SPANISH: Swap = Swap {
    word: "directo",
    after: &["el", "del", "al", "este", "un", "próximo", "último", "buen", "gran", "hay"],
    to: "stream",
};

/// `text` in words the model of `lang` knows.
pub fn known<'a>(lang: &str, text: &'a str) -> Cow<'a, str> {
    let swap = match lang {
        "es" => &SPANISH,
        _ => return Cow::Borrowed(text),
    };
    let mut out = String::new();
    let (mut copied, mut last) = (0, "");
    for (at, word) in words(text) {
        // Only a space between the two: "el, directo" is something else.
        let beside = text[..at].strip_suffix(' ').is_some_and(|before| before.ends_with(last));
        if beside && is(word, swap.word) && swap.after.iter().any(|a| is(last, a)) {
            out.push_str(&text[copied..at]);
            out.push_str(swap.to);
            copied = at + word.len();
        }
        last = word;
    }
    if copied == 0 {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[copied..]);
    Cow::Owned(out)
}

fn is(word: &str, known: &str) -> bool {
    word.chars().flat_map(char::to_lowercase).eq(known.chars())
}

/// Every word and where it starts. A name or a link (`@chat`, `a.chat`) isn't one.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '@' | '#' | '/' | '!');
    let mut at = 0;
    std::iter::from_fn(move || {
        at += text[at..].find(part)?;
        let start = at;
        at += text[at..].find(|c| !part(c)).unwrap_or(text.len() - at);
        Some((start, &text[start..at]))
    })
}

#[cfg(test)]
mod tests {
    use super::known;

    #[test]
    fn stream_words_are_swapped_where_their_meaning_is_clear() {
        for (lang, from, to) in [
            ("es", "Gracias por ver el directo de hoy.", "Gracias por ver el stream de hoy."),
            ("es", "Este directo termina ya.", "Este stream termina ya."),
            ("es", "El último directo, el directo", "El último stream, el stream"),
            ("es", "EL DIRECTO", "EL stream"),
        ] {
            assert_eq!(known(lang, from), to);
        }
    }

    #[test]
    fn everything_else_stays() {
        for (lang, text) in [
            ("fr", "Bonsoir le chat, el directo"),
            ("es", "el directorio, el @directo, el directo-bot, el, directo"),
            ("es", "Es un camino directo a la ciudad."),
            ("es", "Estamos en directo desde Madrid."),
            ("es", "directo"),
            ("en", "le chat, el directo"),
            ("fr", ""),
            ("es", "é el  directo ñ"),
            ("es", "é directo, ñdirecto, 日directo 日 directo"),
        ] {
            assert_eq!(known(lang, text), text);
        }
    }
}
