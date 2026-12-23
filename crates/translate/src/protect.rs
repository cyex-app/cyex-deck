//! The rules around a line. Mentions, commands, channels, links and emotes stay as they are and
//! only the text between them is translated. Whenever something looks lost, the source stays.

use crate::MAX_TEXT_BYTES;

/// More emotes than this in one line, or a longer name, and the line isn't touched.
pub const MAX_EMOTES: usize = 64;
pub const MAX_EMOTE_BYTES: usize = 128;
/// A longer translation is taken for a runaway.
pub const MAX_OUTPUT_BYTES: usize = 8192;
/// Fewer words outside the protected spans aren't worth it.
const MIN_WORDS: usize = 3;

/// What to show for a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown<E> {
    New(String),
    /// Keep the source, and why.
    Source(Kept<E>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept<E> {
    /// Under three words to translate.
    Short,
    /// Too long, more than one line, or a bad emote list.
    Invalid,
    /// The words between two spans came back without a word.
    EmptyPart,
    /// The numbers changed.
    Numbers,
    /// A span is gone, or a new one appeared.
    Spans,
    /// The translation is far too long.
    Runaway,
    Engine(E),
}

/// Translates a line part by part with `engine`. `emotes` are the names in this line; one is
/// protected wherever its text appears, also inside a word.
pub fn translate<S: AsRef<str>, E>(
    text: &str,
    emotes: &[S],
    mut engine: impl FnMut(&str) -> Result<String, E>,
) -> Shown<E> {
    let bad_emote = |e: &S| !(1..=MAX_EMOTE_BYTES).contains(&e.as_ref().len());
    if text.len() > MAX_TEXT_BYTES
        || text.contains(['\0', '\r', '\n'])
        || emotes.len() > MAX_EMOTES
        || emotes.iter().any(bad_emote)
    {
        return Shown::Source(Kept::Invalid);
    }
    let parts = split(text, emotes);
    if parts.iter().step_by(2).map(|p| words(p)).sum::<usize>() < MIN_WORDS {
        return Shown::Source(Kept::Short);
    }
    let mut out = String::with_capacity(text.len() + 16);
    for (i, part) in parts.iter().enumerate() {
        let inner = part.trim_matches(is_space);
        if i % 2 == 1 || words(inner) == 0 {
            out.push_str(part);
            continue;
        }
        let new = match engine(inner) {
            Ok(s) => s,
            Err(e) => return Shown::Source(Kept::Engine(e)),
        };
        if words(&new) == 0 {
            return Shown::Source(Kept::EmptyPart);
        }
        let before = part.len() - part.trim_start_matches(is_space).len();
        out.push_str(&part[..before]);
        out.push_str(&new);
        out.push_str(&part[before + inner.len()..]);
        if out.len() > MAX_OUTPUT_BYTES {
            return Shown::Source(Kept::Runaway);
        }
    }
    if !numbers(text).eq(numbers(&out)) {
        return Shown::Source(Kept::Numbers);
    }
    let after = split(&out, emotes);
    if !parts
        .iter()
        .skip(1)
        .step_by(2)
        .eq(after.iter().skip(1).step_by(2))
    {
        return Shown::Source(Kept::Spans);
    }
    Shown::New(out)
}

/// Text and protected spans in turns, text first and last; a part of text can be empty.
pub fn split<'a, S: AsRef<str>>(text: &'a str, emotes: &[S]) -> Vec<&'a str> {
    let (mut parts, mut from, mut at) = (Vec::new(), 0, 0);
    let mut before = None;
    while let Some(c) = text[at..].chars().next() {
        match span(&text[at..], before, emotes) {
            Some(len) => {
                parts.push(&text[from..at]);
                parts.push(&text[at..at + len]);
                before = text[at..at + len].chars().next_back();
                at += len;
                from = at;
            }
            None => {
                before = Some(c);
                at += c.len_utf8();
            }
        }
    }
    parts.push(&text[from..]);
    parts
}

/// The length of the protected span that starts here, if there is one.
fn span<S: AsRef<str>>(rest: &str, before: Option<char>, emotes: &[S]) -> Option<usize> {
    let emote = emotes
        .iter()
        .map(AsRef::as_ref)
        .find(|e| !e.is_empty() && rest.starts_with(*e));
    if let Some(e) = emote {
        return Some(e.len());
    }
    if let Some(host) = rest
        .strip_prefix("https://")
        .or_else(|| rest.strip_prefix("http://"))
    {
        let len = link(host);
        if len > 0 {
            return Some(rest.len() - host.len() + len);
        }
    }
    // @name, !command, /command, #channel
    let name = rest.strip_prefix(['!', '@', '#', '/'])?;
    let len = name.len() - name.trim_start_matches(is_word).len();
    (len > 0 && !before.is_some_and(is_word)).then_some(1 + len)
}

/// A link's length after the scheme. A dot, comma or mark at the end belongs to the sentence.
fn link(rest: &str) -> usize {
    let label = |s: &str| {
        s.find(|c| is_space(c) || matches!(c, '!' | '?' | '.' | ','))
            .unwrap_or(s.len())
    };
    let mut len = label(rest);
    while len > 0 && rest[len..].starts_with('.') {
        match label(&rest[len + 1..]) {
            0 => break,
            more => len += 1 + more,
        }
    }
    len
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\x1c'..='\x1f')
}

fn words(text: &str) -> usize {
    text.split(|c| !is_word(c)).filter(|w| !w.is_empty()).count()
}

fn numbers(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_numeric()).filter(|n| !n.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: [&str; 0] = [];

    fn with(text: &str, emotes: &[&str], answer: &str) -> Shown<()> {
        translate(text, emotes, |_| Ok(answer.to_owned()))
    }

    fn kept(why: Kept<()>) -> Shown<()> {
        Shown::Source(why)
    }

    #[test]
    fn splits_like_the_reference() {
        assert_eq!(split("", &NONE), [""]);
        assert_eq!(
            split("hola @Luz, ve a #canal!", &NONE),
            ["hola ", "@Luz", ", ve a ", "#canal", "!"]
        );
        assert_eq!(split("a@b x/y !so", &NONE), ["a@b x/y ", "!so", ""]);
        // The mark right after a name is not a new span, the one after a space is.
        assert_eq!(split("@a@b @c", &NONE), ["", "@a", "@b ", "@c", ""]);
        assert_eq!(
            split("ve https://example.org/map?x. fin", &NONE),
            ["ve ", "https://example.org/map", "?x. fin"]
        );
        assert_eq!(
            split("http://a.b.. https://. x", &NONE),
            ["", "http://a.b", ".. https://. x"]
        );
        assert_eq!(
            split("KappaPride Kappa", &["Kappa"]),
            ["", "Kappa", "Pride ", "Kappa", ""]
        );
        // The first emote of the list wins, not the longest.
        assert_eq!(
            split("KappaPride", &["Kappa", "KappaPride"]),
            ["", "Kappa", "Pride"]
        );
        assert_eq!(split("(D: x", &["(D:", ""]), ["", "(D:", " x"]);
    }

    #[test]
    fn keeps_spans_and_spaces() {
        let mut seen = vec![];
        let shown = translate("  Gracias @Luz por el apoyo Kappa !", &["Kappa"], |s| {
            seen.push(s.to_owned());
            Ok::<_, ()>(
                if s == "Gracias" {
                    "Thank you"
                } else {
                    "for the support"
                }
                .to_owned(),
            )
        });
        assert_eq!(
            shown,
            Shown::New("  Thank you @Luz for the support Kappa !".into())
        );
        assert_eq!(seen, ["Gracias", "por el apoyo"]);
    }

    #[test]
    fn short_lines_never_reach_the_engine() {
        for text in [
            "",
            "una palabra",
            "@x !help #tv",
            "Kappa Kappa Kappa",
            "https://example.test/n",
        ] {
            let shown = translate(text, &["Kappa"], |_| -> Result<String, ()> { panic!("{text}") });
            assert_eq!(shown, kept(Kept::Short));
        }
    }

    #[test]
    fn any_doubt_keeps_the_source() {
        let text = "hola mundo entero";
        assert_eq!(
            with(text, &[], "hello whole world"),
            Shown::New("hello whole world".into())
        );
        for empty in ["", "  ", "...", "\u{200b}"] {
            assert_eq!(with(text, &[], empty), kept(Kept::EmptyPart), "{empty:?}");
        }
        assert_eq!(with(text, &[], "I have 5 items"), kept(Kept::Numbers));
        assert_eq!(
            with("tengo 12 cosas", &[], "I have 1 2 things"),
            kept(Kept::Numbers)
        );
        assert_eq!(with(text, &[], "@bob hello"), kept(Kept::Spans));
        assert_eq!(with(text, &["Kappa"], "hello Kappa"), kept(Kept::Spans));
        assert_eq!(with(text, &[], &"x".repeat(9000)), kept(Kept::Runaway));
        assert_eq!(translate(text, &NONE, |_| Err(7)), Shown::Source(Kept::Engine(7)));
    }

    #[test]
    fn one_empty_part_is_enough() {
        let shown = translate("ahora Kappa dis à @Luz de visiter", &["Kappa"], |s| {
            Ok::<_, ()>(if s == "dis à" {
                String::new()
            } else {
                "now".into()
            })
        });
        assert_eq!(shown, kept(Kept::EmptyPart));
    }

    #[test]
    fn bad_input_is_refused() {
        let long = "hola ".repeat(1000);
        for text in [long.as_str(), "abc xyz\neng foo", "abc xyz\0foo", "x y z\r"] {
            assert_eq!(with(text, &[], "x"), kept(Kept::Invalid));
        }
        let text = "hola mundo entero";
        assert_eq!(with(text, &[""], "x"), kept(Kept::Invalid));
        assert_eq!(with(text, &[&"e".repeat(129)], "x"), kept(Kept::Invalid));
        assert_eq!(with(text, &["e"; 65], "x"), kept(Kept::Invalid));
    }
}
