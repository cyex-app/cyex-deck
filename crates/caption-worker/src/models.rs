//! The real `desk::Engine`: one mapped model per spoken language in use.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cyex_translate::protect::{self, Shown};
use cyex_translate::{DIR, Limits, Pack, Translator, into_english};
use sha2::{Digest, Sha256};

use crate::desk::Engine;

/// Room for the longest caption line.
const MAX_TOKENS: usize = 128;

pub struct Models {
    root: PathBuf,
    open: BTreeMap<&'static str, Translator>,
}

/// The spoken language as a pack knows it, if there is a pack from it into English.
pub fn from(lang: &str) -> Option<&'static str> {
    into_english(lang).map(|p| p.source)
}

impl Models {
    pub fn new(root: PathBuf) -> Self {
        Self { root, open: BTreeMap::new() }
    }

    fn ready(&self, lang: &str) -> Option<Translator> {
        let info = into_english(lang)?;
        let pack = Pack::open(&self.root.join(DIR).join(info.file)).ok()?;
        let hash = Sha256::digest(pack.as_bytes());
        let same = hash.iter().zip(info.sha256.as_bytes().as_chunks::<2>().0).all(|(b, hex)| format!("{b:02x}").as_bytes() == hex);
        if !same || hash.len() * 2 != info.sha256.len() {
            return None;
        }
        let mut t = Translator::new(pack);
        // The first line reads the weights from the disk: do that before anyone waits.
        let warm = match lang {
            "fr" => "Bonsoir tout le monde et bienvenue.",
            _ => "Buenas noches a todos y bienvenidos.",
        };
        t.translate(warm, &Limits { max_tokens: MAX_TOKENS, cancel: None }).ok()?;
        Some(t)
    }
}

/// The French recogniser writes capitals only, which nobody likes to read. Such a line gets
/// sentence case; lines with any small letter are left alone.
pub fn sentence_case(text: &str) -> Cow<'_, str> {
    let words = text.split_whitespace().filter(|w| w.chars().filter(|c| c.is_uppercase()).count() > 1).count();
    if words < 2 || text.chars().any(char::is_lowercase) {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    let mut first = true;
    for c in text.chars() {
        if first && c.is_alphabetic() {
            out.push(c);
            first = false;
        } else {
            out.extend(c.to_lowercase());
        }
    }
    out.into()
}

/// The model was made for ordinary text and turns capitals without a full stop into nonsense.
fn ordinary(text: &str) -> Cow<'_, str> {
    let mut text = sentence_case(text);
    if matches!(text, Cow::Owned(_)) && text.ends_with(char::is_alphanumeric) {
        text.to_mut().push('.');
    }
    text
}

impl Engine for Models {
    fn load(&mut self, lang: &'static str) -> bool {
        let Some(t) = self.ready(lang) else { return false };
        self.open.insert(lang, t);
        true
    }

    fn unload(&mut self, lang: &'static str) {
        self.open.remove(lang);
    }

    fn translate(&mut self, lang: &'static str, text: &str, cancel: &AtomicBool) -> Option<String> {
        let t = self.open.get_mut(lang)?;
        let limits = Limits { max_tokens: MAX_TOKENS, cancel: Some(cancel) };
        // Speech holds no emotes; names, links and numbers are found in the text itself.
        match protect::translate(&ordinary(text), &[""; 0], |part| t.translate(part, &limits)) {
            Shown::New(s) => Some(s),
            Shown::Source(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ordinary, sentence_case};

    #[test]
    fn capitals_become_a_sentence() {
        assert_eq!(ordinary("IL Y A L'ÉTÉ À PARIS"), "Il y a l'été à paris.");
        assert_eq!(sentence_case("IL Y A L'ÉTÉ À PARIS"), "Il y a l'été à paris");
        assert_eq!(ordinary("'ÇA VA BIEN ?"), "'Ça va bien ?");
        // Ordinary text, short shouts and scripts without case stay as they are.
        for s in ["Es la ONU y la OTAN.", "OK", "ONU", "¡GOL!", "你好 世界", ""] {
            assert_eq!(ordinary(s), s);
            assert_eq!(sentence_case(s), s);
        }
    }
}
