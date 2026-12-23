//! One sentence at a time. The models were made for that: given a line of several, they translate
//! one or two and leave out the rest.

use std::collections::VecDeque;

/// Sentences kept: more than six streams say at once.
const KEPT: usize = 32;

/// The sentences of a line of speech, in order and trimmed, nothing left out.
///
/// A mark ends a sentence when a space follows it, but not after a single letter ("D. C."). One
/// lone word ("Bueno.", "chat.") stays with its neighbour: alone it says too little to translate.
pub fn split(text: &str) -> Vec<&str> {
    let (mut starts, mut from) = (vec![0], 0);
    for (at, space) in text.char_indices().filter(|(_, c)| c.is_whitespace()) {
        let done = text[from..at].trim_end_matches(['"', '\'', '»', '”', ')']);
        let words = done.trim_end_matches(['.', '?', '!', '…']);
        let last = words.split_whitespace().next_back().unwrap_or_default();
        let initial = done.ends_with('.') && last.chars().filter(|c| c.is_alphanumeric()).count() < 2;
        if words.len() < done.len() && !initial && words.split_whitespace().count() > 1 {
            from = at + space.len_utf8();
            starts.push(from);
        }
    }
    if starts.len() > 1 && text[from..].split_whitespace().count() < 2 {
        starts.pop();
    }
    let ends = starts.iter().skip(1).copied().chain([text.len()]);
    starts.iter().zip(ends).map(|(from, to)| text[*from..to].trim()).collect()
}

/// The last sentences and what they became. A line grows while someone speaks, so its finished
/// sentences come again with every revision: they aren't translated twice and never change.
#[derive(Debug, Default)]
pub struct Memory(VecDeque<(String, String)>);

impl Memory {
    /// Translates a line sentence by sentence with `engine`. The first error ends it: half a line
    /// would look like all of it.
    pub fn translate<E>(&mut self, text: &str, mut engine: impl FnMut(&str) -> Result<String, E>) -> Result<String, E> {
        let mut out = String::with_capacity(text.len() + 16);
        for s in split(text) {
            let i = match self.0.iter().position(|(from, _)| from == s) {
                Some(i) => i,
                None => {
                    let to = engine(s)?;
                    self.0.truncate(KEPT - 1);
                    self.0.push_front((s.to_owned(), to));
                    0
                }
            };
            let to = self.0[i].1.trim();
            if !out.is_empty() && !to.is_empty() {
                out.push(' ');
            }
            out.push_str(to);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_comes_apart_at_its_sentences() {
        let cases: [(&str, &[&str]); 12] = [
            ("Serían veinte mil pesos, ¿verdad? Es perfecto. Mil dólares cada", &["Serían veinte mil pesos, ¿verdad?", "Es perfecto.", "Mil dólares cada"]),
            // The recogniser starts sentences small too.
            ("no es nuestro. ¿no sabemos dónde ha salido? sony lo ha dicho.", &["no es nuestro.", "¿no sabemos dónde ha salido?", "sony lo ha dicho."]),
            ("Il a dit «c'est bon.» Et puis il part", &["Il a dit «c'est bon.»", "Et puis il part"]),
            // A lone word stays with its neighbour, at either end.
            ("Toma. Son dos mil", &["Toma. Son dos mil"]),
            ("Está animando la cosa. chat.", &["Está animando la cosa. chat."]),
            ("Va a ser D. C. Gratis de verdad", &["Va a ser D. C. Gratis de verdad"]),
            ("cuesta 2.500 euros... o más", &["cuesta 2.500 euros...", "o más"]),
            ("  dos  espacios.  y más ", &["dos  espacios.", "y más"]),
            // No marks at all, as in French.
            ("et le train est parti sans nous hier soir", &["et le train est parti sans nous hier soir"]),
            ("¿Qué?", &["¿Qué?"]),
            ("... ? !", &["... ? !"]),
            ("", &[""]),
        ];
        for (text, want) in cases {
            assert_eq!(split(text), want, "{text}");
        }
    }

    #[test]
    fn nothing_gets_lost() {
        // The longest line the recogniser gives is 360 characters.
        for part in ["Sí. ", "ya está hecho. ", "¿por qué? ", "sin ningún punto ", "D. C. ", "...", "é) ", "\u{a0}a.\u{3000}b c! "] {
            let text = part.repeat(360 / part.len() + 1);
            let bare = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
            assert_eq!(split(&text).into_iter().flat_map(bare).collect::<Vec<_>>(), bare(&text), "{text}");
        }
    }

    /// Like the real model: only the first sentence of what it gets comes back.
    fn model(asked: &mut Vec<String>, s: &str) -> Result<String, ()> {
        asked.push(s.to_owned());
        Ok(split(s)[0].to_uppercase())
    }

    #[test]
    fn every_sentence_comes_back() {
        let mut asked = Vec::new();
        let out = Memory::default().translate("uno dos. tres cuatro. cinco seis", |s| model(&mut asked, s));
        assert_eq!(out.as_deref(), Ok("UNO DOS. TRES CUATRO. CINCO SEIS"));
    }

    #[test]
    fn a_growing_line_asks_only_for_what_is_new() {
        let (mut m, mut asked) = (Memory::default(), Vec::new());
        for text in ["uno dos", "uno dos. tres cuatro", "uno dos. tres cuatro cinco", "uno dos. tres cuatro cinco."] {
            let out = m.translate(text, |s| model(&mut asked, s)).unwrap();
            assert_eq!(out, text.to_uppercase());
        }
        assert_eq!(asked, ["uno dos", "uno dos.", "tres cuatro", "tres cuatro cinco", "tres cuatro cinco."]);
    }

    #[test]
    fn an_error_ends_the_line_and_is_not_kept() {
        let mut m = Memory::default();
        assert_eq!(m.translate("uno dos. tres cuatro", |s| if s.starts_with('t') { Err(()) } else { Ok(s.into()) }), Err(()));
        assert_eq!(m.translate("tres cuatro", |_| Ok::<_, ()>("three four".into())).as_deref(), Ok("three four"));
    }

    #[test]
    fn the_memory_stays_small() {
        let mut m = Memory::default();
        for i in 0..200 {
            m.translate(&format!("frase número {i}"), |s| Ok::<_, ()>(s.into())).unwrap();
        }
        assert_eq!(m.0.len(), KEPT);
    }

    #[test]
    fn an_empty_answer_leaves_no_gap() {
        let out = Memory::default().translate("uno dos. tres eh. cinco seis.", |s| Ok::<_, ()>(if s == "tres eh." { String::new() } else { s.into() }));
        assert_eq!(out.as_deref(), Ok("uno dos. cinco seis."));
    }
}
