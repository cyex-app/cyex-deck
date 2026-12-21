//! Message text to fragments (ARCHITECTURE §8): tag ranges first (Twitch emotes, GIFs),
//! then words: provider emotes (with zero-width stacking and modifiers, C7; V114-43 cyex.tv's
//! `Name+code` modifiers), mentions, cheers, links.

mod embed;
mod links;
pub mod plus;
mod ranges;
pub mod roster;
mod targets;

pub use embed::{MEDIA_HOSTS, TRUSTED_HOSTS, media_host, trusted as trusted_link, trusted_host, trusted_media};
pub use links::detect as detect_link;

use std::sync::{Arc, OnceLock};

use cyex_core::pool::Pool;
use ranges::RangeKind;
use roster::Known;

use crate::model::{EmoteLook, Fragment, Layer, Provider, mods};

pub struct Input<'a> {
    pub text: &'a str,
    /// Sender's user id, for personal emotes (C9). Empty when unknown.
    pub sender: &'a str,
    /// Raw `emotes` tag, or "".
    pub emotes: &'a str,
    /// Raw `gifs` tag, or "".
    pub gifs: &'a str,
    pub bits: u32,
}

/// Emotes found by name in the word pass: provider emotes, personal ones (C9), and
/// Twitch emotes in our own messages (Twitch doesn't tag those).
pub trait Emotes {
    /// `sender`: the sender's user id, empty when unknown.
    fn find(&self, word: &str, sender: &str) -> Option<Found>;

    /// V114-43 Which cyex.tv modifiers (`KEKW+w`) this chat shows: the channel's setting.
    fn modifiers(&self) -> plus::Mode {
        plus::Mode::All
    }
}

pub struct NoEmotes;

impl Emotes for NoEmotes {
    fn find(&self, _: &str, _: &str) -> Option<Found> {
        None
    }
}

/// An emote matched by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub provider: Provider,
    /// V114-M23 Shared with the provider's record.
    pub id: Arc<str>,
    /// V114-M23 The record's name, shared, when it is the word that matched.
    pub name: Option<Arc<str>>,
    /// C7 Drawn on top of the emote before it.
    pub zero_width: bool,
    /// C7 FFZ modifier emote: its flags go to the emote before it.
    pub modifier: Option<u32>,
    /// 2.4
    pub unlisted: bool,
    pub look: EmoteLook,
}

impl Found {
    pub fn plain(provider: Provider, id: impl Into<Arc<str>>) -> Self {
        Self {
            provider,
            id: id.into(),
            name: None,
            zero_width: false,
            modifier: None,
            unlisted: false,
            look: EmoteLook::default(),
        }
    }
}

/// V114-M23 Emote ids and names, shared by every line and channel that shows them. Past
/// this many distinct ones the rest go unshared.
const EMOTE_WORDS_CAP: usize = 400_000;

/// V114-M23 The shared copy of an emote id or name.
pub fn emote_word(w: &str) -> Arc<str> {
    static WORDS: OnceLock<Pool<str>> = OnceLock::new();
    WORDS.get_or_init(|| Pool::new(EMOTE_WORDS_CAP)).str(w)
}

#[derive(Debug, Default, PartialEq)]
pub struct Tokens {
    pub body: Vec<Fragment>,
    /// The text names the signed-in account.
    pub mentions_me: bool,
}

/// R24 `word` (outer punctuation dropped) is one of your names: ASCII ignoring case,
/// else lowercased. The tokenizer and `build::privmsg` share it so they agree.
/// V114-M23 The record's own name when it is the word, else the pooled word.
fn shared_name(record: Option<Arc<str>>, word: &str) -> Arc<str> {
    record.filter(|n| &**n == word).unwrap_or_else(|| emote_word(word))
}

pub(crate) fn is_me(names: &[String], word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '_');
    !word.is_empty()
        && names.iter().any(|m| {
            if word.is_ascii() {
                m.eq_ignore_ascii_case(word)
            } else {
                *m == word.to_lowercase()
            }
        })
}

/// V110-F94 Text as it is shown: no control characters (a tab becomes a space) and none of the
/// bidi embeddings, overrides and isolates (U+202A–202E, U+2066–2069) that turn the text after
/// them around. Right-to-left text and its marks (U+200E, U+200F) stay.
pub fn shown(s: &str) -> std::borrow::Cow<'_, str> {
    let gone = |c: char| c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    if !s.contains(gone) {
        return s.into();
    }
    s.chars()
        .filter_map(|c| match c {
            '\t' => Some(' '),
            c if gone(c) => None,
            c => Some(c),
        })
        .collect::<String>()
        .into()
}

/// `me`: the account's login and display name, lowercase. Empty when anonymous.
pub fn tokenize(input: &Input<'_>, me: &[String], emotes: &dyn Emotes) -> Tokens {
    tokenize_with(input, me, emotes, None)
}

/// V111-48 `known`: names of the room, so a bare one becomes a mention too.
pub fn tokenize_with(input: &Input<'_>, me: &[String], emotes: &dyn Emotes, known: Option<Known<'_>>) -> Tokens {
    tokenize_on(input, me, emotes, known, None)
}

/// V117-27 `on`: the emote just before this text (a piece read again), so a zero-width emote
/// at its start stacks on it; it comes back as the first fragment.
fn tokenize_on(input: &Input<'_>, me: &[String], emotes: &dyn Emotes, known: Option<Known<'_>>, on: Option<Fragment>) -> Tokens {
    let text = input.text;
    let mut found = ranges::emotes(input.emotes);
    found.extend(ranges::gifs(input.gifs));

    let base = on.is_some().then_some(0);
    let mut b = Builder {
        out: on.into_iter().collect(),
        pending: String::new(),
        me,
        emotes,
        sender: input.sender,
        bits_left: input.bits,
        mentions_me: false,
        known,
        base,
        emoji: None,
        held: None,
        plus_mode: emotes.modifiers(),
        plus_table: None,
        plus_left: plus::MAX_PER_MESSAGE,
    };
    if found.is_empty() {
        b.words(text);
        return b.finish();
    }

    // Code point index → byte offset. ASCII text needs no table.
    let offsets: Option<Vec<usize>> = (!text.is_ascii())
        .then(|| text.char_indices().map(|(i, _)| i).chain([text.len()]).collect());
    let len = offsets.as_ref().map_or(text.len(), |o| o.len() - 1);
    let byte = |cp: usize| offsets.as_ref().map_or(cp, |o| o[cp]);

    let mut pos = 0;
    for r in ranges::clean(found, len) {
        let (start, end) = (byte(r.start), byte(r.end));
        b.words(&text[pos..start]);
        b.push(match r.kind {
            RangeKind::Emote { id } => Fragment::emote(Provider::Twitch, emote_word(id), emote_word(&shown(&text[start..end]))),
            RangeKind::Gif { id, url } => Fragment::Gif {
                id: id.to_owned(),
                url: url.to_owned(),
            },
        });
        pos = end;
    }
    b.words(&text[pos..]);
    b.finish()
}

struct Builder<'a> {
    out: Vec<Fragment>,
    /// Plain text waiting to become one Text fragment.
    pending: String,
    me: &'a [String],
    emotes: &'a dyn Emotes,
    sender: &'a str,
    bits_left: u32,
    mentions_me: bool,
    known: Option<Known<'a>>,
    /// C7 The emote zero-width emotes and modifiers land on: the last one, as long as
    /// only spaces followed it.
    base: Option<usize>,
    /// V117-27 The single emoji word just before, as (start, length) in `pending`: a
    /// zero-width emote after it, with only spaces between, draws on it.
    emoji: Option<(usize, usize)>,
    /// C7 BTTV modifier words, held until we know an emote follows.
    held: Option<Held>,
    /// V114-43 The channel's choice of cyex.tv modifiers.
    plus_mode: plus::Mode,
    /// V114-43 The modifier table, read at the first word with a `+`.
    plus_table: Option<std::sync::Arc<[plus::Code]>>,
    /// V114-43 Modified emotes this message may still show.
    plus_left: usize,
}

/// V114-43 A `Name+code` word that is an emote: what goes on it.
struct Plus {
    /// The base name's length in the word.
    base: usize,
    /// Codes drawn, without `o`.
    codes: Vec<String>,
    /// The `+…` as typed.
    post: String,
    /// `o`: on the emote before it.
    over: bool,
}

struct Held {
    flags: u32,
    /// The words as typed, to give back if no emote follows.
    text: String,
    /// Where in `pending` they were.
    at: usize,
}

/// C7 BTTV's modifier words, written before a third-party emote (BTTV's `EMOTE_MODIFIERS`,
/// checked 2026/11/14). V111-20 `z!` takes the space before it out; `s!` is BTTV's own shake.
fn bttv_modifier(word: &str) -> Option<u32> {
    Some(match word {
        "w!" => mods::WIDE,
        "h!" => mods::FLIP_X,
        "v!" => mods::FLIP_Y,
        "z!" => mods::NO_SPACE,
        "c!" => mods::CURSED,
        "l!" => mods::ROTATE_LEFT,
        "r!" => mods::ROTATE_90,
        "p!" => mods::PARTY,
        "s!" => mods::JITTER,
        _ => return None,
    })
}

impl Builder<'_> {
    fn words(&mut self, s: &str) {
        // V110-F94 Cleaned here, one stretch between tag ranges at a time: the ranges count
        // code points of the text as Twitch sent it.
        let s = &*shown(s);
        for (i, word) in s.split(' ').enumerate() {
            if i > 0 {
                self.pending.push(' ');
            }
            if !word.is_empty() {
                self.word(word);
            }
        }
    }

    fn word(&mut self, word: &str) {
        if let Some(flag) = bttv_modifier(word) {
            self.emoji = None;
            match &mut self.held {
                Some(h) => {
                    h.text.push_str(&self.pending[h.at..]);
                    self.pending.truncate(h.at);
                    h.text.push_str(word);
                    h.flags |= flag;
                }
                None => {
                    self.held = Some(Held {
                        flags: flag,
                        text: word.to_owned(),
                        at: self.pending.len(),
                    });
                }
            }
            return;
        }
        // V114-43 A whole-word emote wins over a `Name+code` reading of it.
        let hit = match self.emotes.find(word, self.sender) {
            Some(found) => Some((found, None)),
            None => self.plus(word).map(|(f, p)| (f, Some(p))),
        };
        if let Some((found, plus)) = hit {
            let name = &word[..plus.as_ref().map_or(word.len(), |p| p.base)];
            let plain = found.provider != Provider::Twitch && !found.zero_width && found.modifier.is_none();
            match self.held.take() {
                Some(h) if plain => {
                    // V111-20 What the words took from the line, spaces included, goes with the
                    // emote: shown as text when effects are off, and copied.
                    let tail = self.pending.split_off(h.at);
                    let mut pre = String::new();
                    if h.flags & mods::NO_SPACE != 0 && self.pending.ends_with(' ') {
                        self.pending.pop();
                        pre.push(' ');
                    }
                    pre.push_str(&h.text);
                    pre.push_str(&tail);
                    self.base = None;
                    self.emote(found, name, plus);
                    if let Some(Fragment::Emote { mods: m, pre: p, .. }) = self.out.last_mut() {
                        *m = Some(h.flags);
                        *p = Some(Box::new(pre));
                    }
                }
                held => {
                    if let Some(h) = held {
                        self.release(h);
                    }
                    self.emote(found, name, plus);
                }
            }
            return;
        }
        if let Some(h) = self.held.take() {
            self.release(h);
        }
        self.base = None;
        self.emoji = None;
        if let Some((login, tail)) = mention(word) {
            self.check_me(login);
            self.push(Fragment::Mention {
                text: word[..word.len() - tail.len()].to_owned(),
                login: login.to_ascii_lowercase(),
            });
            self.pending.push_str(tail);
            return;
        }
        if let Some((login, tail)) = channel(word) {
            self.push(Fragment::Channel {
                text: word[..word.len() - tail.len()].to_owned(),
                login: login.to_ascii_lowercase(),
            });
            self.pending.push_str(tail);
            return;
        }
        if let Some((prefix, amount)) = cheer(word, self.bits_left) {
            self.bits_left -= amount;
            self.push(Fragment::Cheer {
                prefix: prefix.to_owned(),
                amount,
            });
            return;
        }
        if let Some(link) = links::detect(word) {
            self.pending.push_str(link.lead);
            self.push(Fragment::Link {
                text: link.text.to_owned(),
                embed: embed::trusted(&link.url),
                url: link.url,
                host: link.host,
                target: link.target.map(Box::new),
            });
            self.pending.push_str(link.tail);
            return;
        }
        if let Some((core, login)) = self.known.and_then(|k| k.find(word)) {
            self.check_me(&login);
            self.push(Fragment::Mention {
                text: core.to_owned(),
                login,
            });
            self.pending.push_str(&word[core.len()..]);
            return;
        }
        self.check_me(word);
        if one_emoji(word) {
            self.emoji = Some((self.pending.len(), word.len()));
        }
        self.pending.push_str(word);
    }

    /// V114-43 `word` as `Name+code` on an emote of this chat, codes the channel and the
    /// per-message cap allow. Past the cap, or with every code left off, the plain emote.
    fn plus(&mut self, word: &str) -> Option<(Found, Plus)> {
        if self.plus_mode == plus::Mode::Off || !word.contains('+') {
            return None;
        }
        let table = self.plus_table.get_or_insert_with(plus::table).clone();
        let (base, post, codes) = plus::parse(word, &table)?;
        let mut found = self.emotes.find(base, self.sender)?;
        // Drawn as an emote of its own; only `o` puts it on another.
        found.zero_width = false;
        found.modifier = None;
        let mut codes = plus::allowed(codes, self.plus_mode);
        if self.plus_left == 0 {
            codes.clear();
        }
        if !codes.is_empty() {
            self.plus_left -= 1;
        }
        let over = codes.iter().any(|c| c.code == plus::OVER);
        let codes = codes.iter().filter(|c| c.code != plus::OVER).map(|c| c.code.to_owned()).collect();
        Some((
            found,
            Plus {
                base: base.len(),
                codes,
                post: post.to_owned(),
                over,
            },
        ))
    }

    fn emote(&mut self, found: Found, name: &str, plus: Option<Plus>) {
        let (codes, post, over) = match plus {
            Some(p) => ((!p.codes.is_empty()).then_some(p.codes), Some(p.post), p.over),
            None => (None, None, false),
        };
        let zero = over || found.zero_width;
        // V117-27 With no emote to land on, a zero-width one lands on the emoji before it
        // (modifiers don't: they only change emotes).
        if self.base.is_none()
            && zero
            && let Some((at, len)) = self.emoji.take()
            && self.pending[at + len..].bytes().all(|b| b == b' ')
        {
            let text = self.pending[at..at + len].to_owned();
            self.pending.truncate(at);
            self.flush();
            self.out.push(Fragment::Emoji { text, stack: Box::default() });
            self.base = Some(self.out.len() - 1);
        }
        if let Some(i) = self.base {
            let on_top = zero || found.modifier.is_some();
            let layer = |found: Found| Layer {
                provider: found.provider,
                id: found.id,
                name: shared_name(found.name, name),
                codes: codes.clone(),
                post: post.clone(),
                look: found.look,
            };
            match self.out.get_mut(i) {
                Some(Fragment::Emote { stack, mods: base_mods, .. }) if on_top => {
                    // The spaces between belong to the stack now.
                    self.pending.clear();
                    let flags = found.modifier.unwrap_or(0);
                    if flags & !mods::HIDDEN != 0 {
                        *base_mods = Some(base_mods.unwrap_or(0) | (flags & !mods::HIDDEN));
                    }
                    if flags & mods::HIDDEN == 0 {
                        stack.get_or_insert_with(Default::default).push(layer(found));
                    }
                    return;
                }
                Some(Fragment::Emoji { stack, .. }) if zero => {
                    self.pending.clear();
                    stack.push(layer(found));
                    return;
                }
                _ => {}
            }
        }
        self.push(Fragment::Emote {
            provider: found.provider,
            id: found.id,
            name: shared_name(found.name, name),
            stack: None,
            mods: None,
            pre: None,
            unlisted: found.unlisted.then_some(true),
            codes: codes.map(Box::new),
            post: post.map(Box::new),
            look: found.look,
        });
    }

    fn check_me(&mut self, name: &str) {
        if !self.mentions_me {
            self.mentions_me = is_me(self.me, name);
        }
    }

    /// No emote followed the modifier words: they're plain text after all.
    fn release(&mut self, h: Held) {
        self.pending.insert_str(h.at, &h.text);
        // V111-20 They're words between: a zero-width emote or modifier after them doesn't
        // reach back over them (it used to, and took them out of the line).
        self.base = None;
        self.emoji = None;
    }

    fn push(&mut self, f: Fragment) {
        if let Some(h) = self.held.take() {
            self.release(h);
        }
        self.flush();
        self.emoji = None;
        let emote = matches!(f, Fragment::Emote { .. });
        self.out.push(f);
        self.base = emote.then(|| self.out.len() - 1);
    }

    fn flush(&mut self) {
        if !self.pending.is_empty() {
            // V114-M23 An exact-size copy: the buffer grew in steps and is reused.
            self.out.push(Fragment::text(self.pending.as_str()));
            self.pending.clear();
        }
    }

    fn finish(mut self) -> Tokens {
        if let Some(h) = self.held.take() {
            self.release(h);
        }
        self.flush();
        // V114-M23 Lines are kept for long: no spare slots.
        self.out.shrink_to_fit();
        Tokens {
            body: self.out,
            mentions_me: self.mentions_me,
        }
    }
}

/// C9 Reads a message's plain text again, e.g. once its sender's personal emotes arrive
/// right after it. Everything already found stays. `None` if nothing new turned up.
pub fn retokenize(body: &[Fragment], sender: &str, emotes: &dyn Emotes) -> Option<Vec<Fragment>> {
    let mut out = Vec::with_capacity(body.len());
    let mut found = false;
    for f in body {
        let Fragment::Text { text } = f else {
            out.push(f.clone());
            continue;
        };
        let input = Input {
            text,
            sender,
            emotes: "",
            gifs: "",
            bits: 0,
        };
        // V117-27 A zero-width emote that only now turned up (a personal 7TV or cyex.tv one)
        // still stacks on the emote before the text, as it would have at first.
        let on = out.pop_if(|p: &mut Fragment| matches!(p, Fragment::Emote { .. } | Fragment::Emoji { .. }));
        let was: Vec<Fragment> = on.iter().cloned().chain([f.clone()]).collect();
        let pieces = tokenize_on(&input, &[], emotes, None, on).body;
        found |= pieces != was;
        out.extend(pieces);
    }
    found.then_some(out)
}

/// V117-27 `word` is exactly one emoji: a pictograph (with a variation selector, skin tone
/// or tag characters), pieces joined by ZWJ, a flag (two regional indicators) or a keycap.
fn one_emoji(word: &str) -> bool {
    let regional = |c: char| matches!(c as u32, 0x1F1E6..=0x1F1FF);
    let pictograph = |c: char| {
        matches!(c as u32,
            0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2300..=0x23FF | 0x2190..=0x21FF | 0x25A0..=0x25FF
            | 0x2B00..=0x2BFF | 0x3030 | 0x303D | 0x3297 | 0x3299 | 0xA9 | 0xAE | 0x203C | 0x2049
            | 0x2122 | 0x2139 | 0x24C2)
            && !regional(c)
    };
    let tail = |c: char| matches!(c as u32, 0xFE0F | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F);
    let mut chars = word.chars().peekable();
    // Keycap: [0-9#*] FE0F? 20E3.
    if let Some(&k) = chars.peek()
        && matches!(k, '0'..='9' | '#' | '*')
    {
        chars.next();
        if chars.peek() == Some(&'\u{FE0F}') {
            chars.next();
        }
        return chars.next() == Some('\u{20E3}') && chars.next().is_none();
    }
    loop {
        match chars.next() {
            Some(c) if regional(c) => {
                if !chars.next().is_some_and(regional) {
                    return false;
                }
            }
            Some(c) if pictograph(c) => {
                while chars.next_if(|&t| tail(t)).is_some() {}
            }
            _ => return false,
        }
        match chars.next() {
            None => return true,
            Some('\u{200D}') => {}
            Some(_) => return false,
        }
    }
}

/// `@name,` → (`name`, `,`).
fn mention(word: &str) -> Option<(&str, &str)> {
    let rest = word.strip_prefix('@')?;
    let end = rest
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .unwrap_or(rest.len());
    (1..=25).contains(&end).then(|| rest.split_at(end))
}

/// V102-05 `#name,` → (`name`, `,`). Three to 25 name characters, not starting with `_`
/// and not only digits, so `#1` and `#2026` stay text.
fn channel(word: &str) -> Option<(&str, &str)> {
    let rest = word.strip_prefix('#')?;
    let end = rest
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .unwrap_or(rest.len());
    let name = &rest[..end];
    let ok = (3..=25).contains(&end) && !name.starts_with('_') && !name.bytes().all(|b| b.is_ascii_digit());
    ok.then(|| rest.split_at(end))
}

/// `cheer100` → (`cheer`, 100), only while the message's bits aren't used up. V107-Bn
/// Twitch's rule: `^([A-Za-z0-9]+[A-Za-z])(\d+)$` (`4Head100` too).
fn cheer(word: &str, bits_left: u32) -> Option<(&str, u32)> {
    if bits_left == 0 {
        return None;
    }
    let (prefix, digits) = word.split_at(word.trim_end_matches(|c: char| c.is_ascii_digit()).len());
    let prefix_ok = prefix.len() >= 2
        && prefix.chars().all(|c| c.is_ascii_alphanumeric())
        && prefix.ends_with(|c: char| c.is_ascii_alphabetic());
    if !prefix_ok || digits.is_empty() || digits.len() > 7 {
        return None;
    }
    let amount: u32 = digits.parse().ok()?;
    (amount > 0 && amount <= bits_left).then_some((prefix, amount))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, emotes: &str) -> Vec<Fragment> {
        tokenize(
            &Input {
                text,
                sender: "",
                emotes,
                gifs: "",
                bits: 0,
            },
            &[],
            &NoEmotes,
        )
        .body
    }

    fn emote(id: &str, name: &str) -> Fragment {
        Fragment::emote(Provider::Twitch, id, name)
    }

    #[test]
    fn plain_text_is_one_fragment() {
        assert_eq!(run("hello  there ", ""), [Fragment::text("hello  there ")]);
        assert!(run("", "").is_empty());
    }

    #[test]
    fn twitch_emotes_by_code_point() {
        assert_eq!(
            run("Kappa hi Kappa", "25:0-4,9-13"),
            [emote("25", "Kappa"), Fragment::text(" hi "), emote("25", "Kappa")]
        );
        // Emoji take one code point each but several bytes (and two UTF-16 units).
        assert_eq!(
            run("👋🏽 Kappa ü", "25:3-7"),
            [Fragment::text("👋🏽 "), emote("25", "Kappa"), Fragment::text(" ü")]
        );
    }

    #[test]
    fn v110_f94_controls_and_bidi_overrides_are_not_shown() {
        assert_eq!(
            run("zero\u{200b}width \u{202e}evil\u{202c} ctrl\u{1}\u{2}", ""),
            [Fragment::text("zero\u{200b}width evil ctrl")]
        );
        assert_eq!(run("a\tb\u{7f}\u{85}\u{2066}c\u{2069}\r\n", ""), [Fragment::text("a bc")]);
        // Right-to-left text and its marks stay as sent.
        for text in ["שלום \u{200f}عالم\u{200e}!", "hello  there ", "👋🏽 ü"] {
            assert_eq!(run(text, ""), [Fragment::text(text)], "{text}");
            assert!(matches!(shown(text), std::borrow::Cow::Borrowed(_)));
        }
        assert!(run("\u{202e}\u{1}", "").is_empty());
    }

    #[test]
    fn v110_f94_ranges_still_line_up_after_an_override() {
        // The ranges count the override and the control: the emotes sit where Twitch said.
        assert_eq!(
            run("\u{202e}abc Kappa \u{1}x Kappa", "25:5-9,14-18"),
            [Fragment::text("abc "), emote("25", "Kappa"), Fragment::text(" x "), emote("25", "Kappa")]
        );
        let body = tokenize(
            &Input {
                sender: "",
                text: "\u{202d}look\u{202c} [gif] \u{202e}@Foo twitch.tv/bar\u{202c} Cheer100\u{2}",
                emotes: "",
                gifs: "7-11|g1|https://media.giphy.com/g1.gif",
                bits: 100,
            },
            &[],
            &NoEmotes,
        )
        .body;
        assert_eq!(body[0], Fragment::text("look "));
        assert!(matches!(&body[1], Fragment::Gif { id, .. } if id == "g1"));
        assert_eq!(body[2], Fragment::text(" "));
        assert!(matches!(&body[3], Fragment::Mention { text, login } if text == "@Foo" && login == "foo"));
        assert!(matches!(&body[5], Fragment::Link { text, url, .. } if text == "twitch.tv/bar" && url == "https://twitch.tv/bar"));
        assert_eq!(body[7], Fragment::Cheer { prefix: "Cheer".into(), amount: 100 });
        assert_eq!(body.len(), 8);
        assert!(!crate::model::plain(&body).contains(['\u{202e}', '\u{202c}', '\u{2}']));
    }

    #[test]
    fn bad_emote_ranges_are_ignored() {
        assert_eq!(run("hi", "25:0-9"), [Fragment::text("hi")]);
    }

    #[test]
    fn channel_names() {
        assert_eq!(
            run("go to #Forsen, or #xqc!", ""),
            [
                Fragment::text("go to "),
                Fragment::Channel {
                    text: "#Forsen".into(),
                    login: "forsen".into()
                },
                Fragment::text(", or "),
                Fragment::Channel {
                    text: "#xqc".into(),
                    login: "xqc".into()
                },
                Fragment::text("!"),
            ]
        );
        // Too short, only digits, a leading underscore, a lone `#`: plain text.
        for text in ["#1", "#gg", "#2026", "#_abc", "#", "##", "a#bcd"] {
            assert_eq!(run(text, ""), [Fragment::text(text)], "{text}");
        }
    }

    #[test]
    fn mentions_and_links() {
        let body = run("@Foo, look: twitch.tv/bar.", "");
        assert_eq!(
            body,
            [
                Fragment::Mention {
                    text: "@Foo".into(),
                    login: "foo".into()
                },
                Fragment::text(", look: "),
                Fragment::Link {
                    text: "twitch.tv/bar".into(),
                    url: "https://twitch.tv/bar".into(),
                    host: "twitch.tv".into(),
                    target: None,
                    embed: true,
                },
                Fragment::text("."),
            ]
        );
    }

    #[test]
    fn detects_mentions_of_me() {
        let me = ["cyex".to_owned(), "サイ".to_owned()];
        let t = |text: &str| {
            tokenize(
                &Input {
                    text,
                    sender: "",
                    emotes: "",
                    gifs: "",
                    bits: 0,
                },
                &me,
                &NoEmotes,
            )
            .mentions_me
        };
        assert!(t("hey CYEX!"));
        assert!(t("@cyex hi"));
        assert!(t("サイ さん"));
        assert!(!t("cyexfan hi"));
        assert!(!t("hello"));
    }

    #[test]
    fn cheers_only_up_to_the_bits_sent() {
        let body = tokenize(
            &Input {
                sender: "",
                text: "Cheer100 Cheer50 abc123",
                emotes: "",
                gifs: "",
                bits: 100,
            },
            &[],
            &NoEmotes,
        )
        .body;
        assert_eq!(
            body,
            [
                Fragment::Cheer {
                    prefix: "Cheer".into(),
                    amount: 100
                },
                Fragment::text(" Cheer50 abc123"),
            ]
        );
    }

    #[test]
    fn v107_bn_cheer_prefixes_may_hold_digits() {
        assert_eq!(cheer("4Head100", 500), Some(("4Head", 100)));
        assert_eq!(cheer("uni4corn5", 500), Some(("uni4corn", 5)));
        assert_eq!(cheer("a100", 500), None);
        assert_eq!(cheer("Cheer100x", 500), None);
        assert_eq!(cheer("gg2ez", 500), None);
    }

    #[test]
    fn emotes_by_name() {
        struct Kappa;
        impl Emotes for Kappa {
            fn find(&self, word: &str, _: &str) -> Option<Found> {
                (word == "Kappa").then(|| Found::plain(Provider::Twitch, "25"))
            }
        }
        let body = tokenize(
            &Input {
                sender: "",
                text: "hi Kappa",
                emotes: "",
                gifs: "",
                bits: 0,
            },
            &[],
            &Kappa,
        )
        .body;
        assert_eq!(body, [Fragment::text("hi "), emote("25", "Kappa")]);
    }

    #[test]
    fn gifs_replace_their_range() {
        let body = tokenize(
            &Input {
                sender: "",
                text: "look [gif] nice",
                emotes: "",
                gifs: "5-9|g1|https://media.giphy.com/g1.gif",
                bits: 0,
            },
            &[],
            &NoEmotes,
        )
        .body;
        assert_eq!(body.len(), 3);
        assert!(matches!(&body[1], Fragment::Gif { id, .. } if id == "g1"));
    }

    /// 7TV-style: `zw` is zero-width, `mod` an FFZ modifier that flips, `hid` a hidden one.
    struct Stack;
    impl Emotes for Stack {
        fn find(&self, word: &str, sender: &str) -> Option<Found> {
            let mut f = Found::plain(Provider::Seventv, word);
            match word {
                "base" | "other" => {}
                "zw" => f.zero_width = true,
                // V117-27 cyex.tv ones next to the 7TV ones.
                "cbase" => f = Found::plain(Provider::Cyextv, word),
                "czw" => {
                    f = Found::plain(Provider::Cyextv, word);
                    f.zero_width = true;
                }
                "mod" => f.modifier = Some(mods::FLIP_X),
                "hid" => f.modifier = Some(mods::HIDDEN | mods::GROW_X),
                // V111-20 FFZ's real ones, all hidden (flags from its global set, 2026/11/14).
                "ffzX" => f.modifier = Some(mods::HIDDEN | mods::FLIP_X),
                "ffzW" => f.modifier = Some(mods::HIDDEN | mods::GROW_X),
                "ffzHyper" => f.modifier = Some(mods::HIDDEN | mods::HYPER_RED | mods::SHAKE),
                "mine" if sender == "7" => {}
                _ => return None,
            }
            Some(f)
        }
    }

    fn stacked(text: &str, sender: &str) -> Vec<Fragment> {
        let input = Input {
            text,
            sender,
            emotes: "",
            gifs: "",
            bits: 0,
        };
        tokenize(&input, &[], &Stack).body
    }

    #[test]
    fn zero_width_emotes_stack_on_the_last_emote() {
        let body = stacked("base zw  zw hi zw", "");
        assert_eq!(body.len(), 3, "{body:?}");
        let Fragment::Emote { stack: Some(stack), .. } = &body[0] else { panic!("{body:?}") };
        assert_eq!(stack.len(), 2);
        assert_eq!(body[1], Fragment::text(" hi "));
        // Nothing to sit on after a word: shown on its own.
        assert!(matches!(&body[2], Fragment::Emote { stack: None, id, .. } if &**id == "zw"));
    }

    #[test]
    fn v117_27_zero_width_stacks_across_services() {
        // cyex.tv on 7TV, 7TV on cyex.tv, and both on one base.
        for (text, ids) in [("base czw", vec!["czw"]), ("cbase zw", vec!["zw"]), ("base zw czw", vec!["zw", "czw"]), ("cbase czw zw", vec!["czw", "zw"])] {
            let body = stacked(text, "");
            assert_eq!(body.len(), 1, "{text}: {body:?}");
            let Fragment::Emote { stack: Some(stack), .. } = &body[0] else { panic!("{text}: {body:?}") };
            assert_eq!(stack.iter().map(|l| &*l.id).collect::<Vec<_>>(), ids, "{text}");
        }
        // A cyex.tv zero-width emote on a Twitch emote (sub or global, from the tags).
        let input = Input {
            text: "Kappa czw",
            sender: "",
            emotes: "25:0-4",
            gifs: "",
            bits: 0,
        };
        let body = tokenize(&input, &[], &Stack).body;
        assert!(matches!(&body[..], [Fragment::Emote { stack: Some(s), .. }] if &*s[0].id == "czw"), "{body:?}");
    }

    #[test]
    fn v117_27_a_zero_width_emote_found_later_stacks_on_the_emote_before() {
        // The line as first read: a Twitch emote, then a personal emote nobody knew yet.
        let first = vec![Fragment::emote(Provider::Twitch, "25", "Kappa"), Fragment::text(" zw hi")];
        let again = retokenize(&first, "", &Stack).expect("something new");
        assert_eq!(again.len(), 2, "{again:?}");
        assert!(matches!(&again[0], Fragment::Emote { stack: Some(s), id, .. } if &**id == "25" && &*s[0].id == "zw"), "{again:?}");
        assert_eq!(again[1], Fragment::text(" hi"));
        // Nothing new: nothing changes.
        let plain = vec![Fragment::emote(Provider::Twitch, "25", "Kappa"), Fragment::text(" hi")];
        assert!(retokenize(&plain, "", &Stack).is_none());
    }

    fn emoji_stack(f: &Fragment) -> Option<(&str, Vec<&str>)> {
        match f {
            Fragment::Emoji { text, stack } => Some((text, stack.iter().map(|l| &*l.id).collect())),
            _ => None,
        }
    }

    #[test]
    fn v117_27_zero_width_emotes_stack_on_an_emoji() {
        let body = stacked("🙂 zw", "");
        assert_eq!(body.len(), 1, "{body:?}");
        assert_eq!(emoji_stack(&body[0]), Some(("🙂", vec!["zw"])));
        // Mixed services, in order, on one emoji; text before it stays.
        let body = stacked("hi 🙂  zw czw zw", "");
        assert_eq!(body.len(), 2, "{body:?}");
        assert_eq!(body[0], Fragment::text("hi "));
        assert_eq!(emoji_stack(&body[1]), Some(("🙂", vec!["zw", "czw", "zw"])));
        // Skin tone, flag, ZWJ family, keycap, text-style sign with selector.
        for e in ["👍🏽", "🇨🇭", "👨‍👩‍👧", "1️⃣", "❤️", "🏴󠁧󠁢󠁥󠁮󠁧󠁿"] {
            let body = stacked(&format!("{e} czw"), "");
            assert_eq!(body.len(), 1, "{e}: {body:?}");
            assert_eq!(emoji_stack(&body[0]), Some((e, vec!["czw"])), "{e}");
        }
        // Text after the stack is its own fragment.
        let body = stacked("🙂 zw yo", "");
        assert_eq!(emoji_stack(&body[0]), Some(("🙂", vec!["zw"])));
        assert_eq!(body[1], Fragment::text(" yo"));
    }

    #[test]
    fn v117_27_only_one_emoji_alone_takes_a_zero_width_emote() {
        for text in ["🙂🙂 zw", "hi🙂 zw", "🙂 hi zw", "🙂hi zw", "👍🏽🇨🇭 zw", "a1️⃣ zw", "🙂 @foo zw", "🙂 h! zw", "‍ zw"] {
            let body = stacked(text, "");
            assert!(body.iter().all(|f| !matches!(f, Fragment::Emoji { .. })), "{text}: {body:?}");
            assert!(matches!(body.last(), Some(Fragment::Emote { stack: None, id, .. }) if &**id == "zw"), "{text}: {body:?}");
        }
        assert_eq!(stacked("🙂 hi zw", "")[0], Fragment::text("🙂 hi "));
        // A modifier doesn't land on an emoji.
        let body = stacked("🙂 mod", "");
        assert_eq!(body[0], Fragment::text("🙂 "));
        assert!(matches!(&body[1], Fragment::Emote { stack: None, mods: None, .. }), "{body:?}");
        let body = stacked("🙂 hid", "");
        assert!(body.iter().all(|f| !matches!(f, Fragment::Emoji { .. })), "{body:?}");
        // A plain emote after an emoji stays text + emote.
        assert_eq!(stacked("🙂 base", "")[0], Fragment::text("🙂 "));
    }

    #[test]
    fn v117_27_a_zero_width_emote_found_later_stacks_on_an_emoji() {
        let first = vec![Fragment::text("🙂 zw hi")];
        let again = retokenize(&first, "", &Stack).expect("something new");
        assert_eq!(again.len(), 2, "{again:?}");
        assert_eq!(emoji_stack(&again[0]), Some(("🙂", vec!["zw"])));
        assert_eq!(again[1], Fragment::text(" hi"));
        // The emoji already carrying a layer takes one more from the text after it.
        let first = vec![again[0].clone(), Fragment::text(" czw")];
        let again = retokenize(&first, "", &Stack).expect("something new");
        assert_eq!(again.len(), 1, "{again:?}");
        assert_eq!(emoji_stack(&again[0]), Some(("🙂", vec!["zw", "czw"])));
    }

    #[test]
    fn v117_27_one_emoji_words() {
        for e in ["🙂", "👍🏽", "🇨🇭", "👨‍👩‍👧", "❤️", "❤", "#️⃣", "1️⃣", "*⃣", "©️", "™"] {
            assert!(one_emoji(e), "{e}");
        }
        for e in ["", "a", "🙂a", "🙂🙂", "🇨", "🇨🇭🇨", "🙂\u{200d}", "\u{200d}🙂", "1", "1️", "🙂.", "#"] {
            assert!(!one_emoji(e), "{e:?}");
        }
    }

    #[test]
    fn zero_width_stacks_on_twitch_emotes_too() {
        let input = Input {
            text: "Kappa zw",
            sender: "",
            emotes: "25:0-4",
            gifs: "",
            bits: 0,
        };
        let body = tokenize(&input, &[], &Stack).body;
        assert_eq!(body.len(), 1);
        assert!(matches!(&body[0], Fragment::Emote { stack: Some(s), .. } if &*s[0].id == "zw"));
    }

    #[test]
    fn modifiers_change_the_emote_before() {
        let body = stacked("base mod hid other", "");
        assert_eq!(body.len(), 3, "{body:?}");
        let Fragment::Emote { mods: Some(m), stack, .. } = &body[0] else { panic!("{body:?}") };
        assert_eq!(*m, mods::FLIP_X | mods::GROW_X);
        // The visible modifier sits on top; the hidden one is gone.
        assert_eq!(stack.as_ref().map(|s| s.len()), Some(1));
    }

    #[test]
    fn personal_emotes_need_their_sender() {
        assert!(matches!(&stacked("mine", "7")[0], Fragment::Emote { .. }));
        assert_eq!(stacked("mine", "8"), [Fragment::text("mine")]);
    }

    #[test]
    fn bttv_modifier_words_change_the_next_emote() {
        let body = stacked("hi h! v! base", "");
        assert_eq!(body[0], Fragment::text("hi "));
        let Fragment::Emote { mods: Some(m), .. } = &body[1] else { panic!("{body:?}") };
        assert_eq!(*m, mods::FLIP_X | mods::FLIP_Y);
        // No emote after them: they stay as typed.
        assert_eq!(stacked("h!  v! hi", ""), [Fragment::text("h!  v! hi")]);
        assert_eq!(stacked("w! hi base", ""), [Fragment::text("w! hi "), stacked("base", "")[0].clone()]);
        // Not for Twitch emotes.
        let input = Input {
            text: "w! Kappa",
            sender: "",
            emotes: "25:3-7",
            gifs: "",
            bits: 0,
        };
        assert_eq!(tokenize(&input, &[], &Stack).body[0], Fragment::text("w! "));
        // z! eats the space before the emote.
        assert_eq!(stacked("a z! other", "")[0], Fragment::text("a"));
    }

    fn mods_of(f: &Fragment) -> (Option<u32>, Option<&str>) {
        match f {
            Fragment::Emote { mods, pre, .. } => (*mods, pre.as_ref().map(|p| p.as_str())),
            _ => panic!("not an emote: {f:?}"),
        }
    }

    #[test]
    fn bttv_words_keep_what_they_took_from_the_line() {
        // V111-20 Every word maps to its effect; s! is BTTV's shake, not FFZ's hyper one.
        for (word, bit) in [
            ("w!", mods::WIDE),
            ("h!", mods::FLIP_X),
            ("v!", mods::FLIP_Y),
            ("z!", mods::NO_SPACE),
            ("c!", mods::CURSED),
            ("l!", mods::ROTATE_LEFT),
            ("r!", mods::ROTATE_90),
            ("p!", mods::PARTY),
            ("s!", mods::JITTER),
        ] {
            let body = stacked(&format!("{word} base"), "");
            assert_eq!(body.len(), 1, "{word}: {body:?}");
            assert_eq!(mods_of(&body[0]), (Some(bit), Some(&*format!("{word} "))), "{word}");
        }
        // Several, with double spaces: all of it comes back in the copy.
        let body = stacked("hi h!  s! base", "");
        assert_eq!(mods_of(&body[1]), (Some(mods::FLIP_X | mods::JITTER), Some("h!  s! ")));
        assert_eq!(crate::model::plain(&body), "hi h!  s! base");
        // z! keeps the space it took, so the copy is whole too.
        let body = stacked("a z! other", "");
        assert_eq!(mods_of(&body[1]), (Some(mods::NO_SPACE), Some(" z! ")));
        assert_eq!(crate::model::plain(&body), "a z! other");
        // An unknown word in the run breaks it: the words before it stay text.
        let body = stacked("h! x! base", "");
        assert_eq!(body[0], Fragment::text("h! x! "));
        assert_eq!(mods_of(&body[1]), (None, None));
        // On a word that isn't an emote, or at the end: plain text.
        assert_eq!(stacked("h! hello", ""), [Fragment::text("h! hello")]);
        assert_eq!(stacked("base h!", "")[1], Fragment::text(" h!"));
        // Not on a modifier or zero-width emote: those keep their own job.
        assert_eq!(stacked("h! ffzX", "")[0], Fragment::text("h! "));
        let body = stacked("base h! zw", "");
        assert_eq!(body[1], Fragment::text(" h! "));
    }

    #[test]
    fn ffz_modifier_emotes_change_the_emote_before() {
        // V111-20 Hidden ones leave no picture and no text; the base gets their flags.
        let body = stacked("base ffzX", "");
        assert_eq!(body.len(), 1, "{body:?}");
        assert_eq!(mods_of(&body[0]), (Some(mods::FLIP_X), None));
        assert!(matches!(&body[0], Fragment::Emote { stack: None, .. }));
        // A chain adds up, on Twitch emotes too.
        let input = Input {
            text: "Kappa ffzX  ffzW ffzHyper hi",
            sender: "",
            emotes: "25:0-4",
            gifs: "",
            bits: 0,
        };
        let body = tokenize(&input, &[], &Stack).body;
        assert_eq!(body.len(), 2, "{body:?}");
        assert_eq!(
            mods_of(&body[0]).0,
            Some(mods::FLIP_X | mods::GROW_X | mods::HYPER_RED | mods::SHAKE)
        );
        assert_eq!(body[1], Fragment::text(" hi"));
        // BTTV words and FFZ modifiers on one emote.
        let body = stacked("h! base ffzW", "");
        assert_eq!(mods_of(&body[0]), (Some(mods::FLIP_X | mods::GROW_X), Some("h! ")));
        // After a word there's nothing to change: shown as its own emote.
        let body = stacked("hi ffzX", "");
        assert!(matches!(&body[1], Fragment::Emote { id, mods: None, .. } if &**id == "ffzX"));
        // Only the emote right before: a word in between ends it.
        let body = stacked("base hi ffzX", "");
        assert_eq!(mods_of(&body[0]), (None, None));
    }

    #[test]
    fn retokenizing_finds_late_emotes() {
        let body = vec![emote("25", "Kappa"), Fragment::text(" mine and more")];
        let again = retokenize(&body, "7", &Stack).unwrap();
        assert_eq!(again.len(), 4);
        assert!(matches!(&again[2], Fragment::Emote { id, .. } if &**id == "mine"));
        assert!(retokenize(&body, "8", &Stack).is_none());
    }

    /// V114-43 A chat with KEKW (7TV), pepeHands (BTTV), an emote literally named `a+w`, and
    /// the channel's modifier setting.
    struct Tv(plus::Mode);
    impl Emotes for Tv {
        fn find(&self, word: &str, _: &str) -> Option<Found> {
            match word {
                "KEKW" | "a+w" => Some(Found::plain(Provider::Seventv, word)),
                "pepeHands" => Some(Found::plain(Provider::Bttv, word)),
                "RainTime" => Some(Found {
                    zero_width: true,
                    ..Found::plain(Provider::Seventv, word)
                }),
                _ => None,
            }
        }
        fn modifiers(&self) -> plus::Mode {
            self.0
        }
    }

    fn tv(text: &str, mode: plus::Mode) -> Vec<Fragment> {
        let input = Input { text, sender: "", emotes: "", gifs: "", bits: 0 };
        tokenize(&input, &[], &Tv(mode)).body
    }

    /// (id, name, codes, post) of an emote.
    fn tv_of(f: &Fragment) -> (&str, &str, Option<Vec<&str>>, Option<&str>) {
        match f {
            Fragment::Emote { id, name, codes, post, .. } => (
                id,
                name,
                codes.as_ref().map(|c| c.iter().map(String::as_str).collect()),
                post.as_ref().map(|p| p.as_str()),
            ),
            _ => panic!("not an emote: {f:?}"),
        }
    }

    #[test]
    fn v114_43_name_plus_codes_modify_the_emote() {
        use plus::Mode::All;
        let body = tv("KEKW+w", All);
        assert_eq!(body.len(), 1, "{body:?}");
        assert_eq!(tv_of(&body[0]), ("KEKW", "KEKW", Some(vec!["w"]), Some("+w")));
        let body = tv("hi KEKW+f+rb !", All);
        assert_eq!(body[0], Fragment::text("hi "));
        assert_eq!(tv_of(&body[1]), ("KEKW", "KEKW", Some(vec!["f", "rb"]), Some("+f+rb")));
        assert_eq!(body[2], Fragment::text(" !"));
        // Copied as typed, repeats included.
        assert_eq!(crate::model::plain(&tv("a KEKW+w+w b", All)), "a KEKW+w+w b");
        assert_eq!(tv_of(&tv("KEKW+w+w", All)[0]).2, Some(vec!["w"]));
        // A zero-width emote with codes is drawn on its own.
        let body = tv("KEKW RainTime+w", All);
        assert_eq!(body.len(), 3, "{body:?}");
        assert_eq!(tv_of(&body[2]).2, Some(vec!["w"]));
    }

    #[test]
    fn v114_43_bad_words_stay_plain_text() {
        use plus::Mode::All;
        for text in [
            "KEKW+zz", "KEKW+w+f+s+t", "KEKW+W", "KEKW+", "+w", "KEKW++w", "KEKW+w+", "notAnEmote+w", "kekw+w",
        ] {
            assert_eq!(tv(text, All), [Fragment::text(text)], "{text}");
        }
    }

    #[test]
    fn v114_43_whole_word_emotes_win() {
        let body = tv("a+w", plus::Mode::All);
        assert_eq!(tv_of(&body[0]), ("a+w", "a+w", None, None));
    }

    #[test]
    fn v114_43_over_stacks_on_the_emote_before() {
        use plus::Mode::All;
        let body = tv("pepeHands KEKW+o", All);
        assert_eq!(body.len(), 1, "the space went with it: {body:?}");
        let Fragment::Emote { id, stack: Some(stack), codes: None, .. } = &body[0] else { panic!("{body:?}") };
        assert_eq!(&**id, "pepeHands");
        assert_eq!((&*stack[0].id, stack[0].codes.as_deref(), stack[0].post.as_deref()), ("KEKW", None, Some("+o")));
        // Keeps its other codes; several stack on the same base, modified or not.
        let body = tv("KEKW+w KEKW+o+sm  pepeHands+o", All);
        assert_eq!(body.len(), 1, "{body:?}");
        let Fragment::Emote { stack: Some(stack), codes, .. } = &body[0] else { panic!("{body:?}") };
        assert_eq!(codes.as_deref().map(|c| c.as_slice()), Some(&["w".to_owned()][..]));
        assert_eq!(stack.len(), 2);
        assert_eq!(stack[0].codes.as_deref(), Some(&["sm".to_owned()][..]));
        // Nothing to sit on: the plain emote, with the rest of its codes.
        let body = tv("hello KEKW+o+f", All);
        assert_eq!(body[0], Fragment::text("hello "));
        assert_eq!(tv_of(&body[1]), ("KEKW", "KEKW", Some(vec!["f"]), Some("+o+f")));
        assert_eq!(tv_of(&tv("KEKW+o", All)[0]).2, None);
    }

    #[test]
    fn v114_43_the_channel_setting() {
        use plus::Mode::{Off, Still};
        // Still: the still codes apply, the moving ones are dropped.
        assert_eq!(tv_of(&tv("KEKW+w", Still)[0]).2, Some(vec!["w"]));
        assert_eq!(tv_of(&tv("KEKW+w+s", Still)[0]).2, Some(vec!["w"]));
        assert_eq!(tv_of(&tv("KEKW+s", Still)[0]), ("KEKW", "KEKW", None, Some("+s")));
        // Off: plain text, but whole-word emotes stay.
        assert_eq!(tv("KEKW+w", Off), [Fragment::text("KEKW+w")]);
        assert_eq!(tv_of(&tv("a+w", Off)[0]).1, "a+w");
    }

    #[test]
    fn v114_43_at_most_eight_modified_emotes_a_message() {
        let text = ["KEKW+w"; 10].join(" ");
        let body = tv(&text, plus::Mode::All);
        let emotes: Vec<_> = body.iter().filter(|f| matches!(f, Fragment::Emote { .. })).map(tv_of).collect();
        assert_eq!(emotes.len(), 10);
        assert!(emotes[..8].iter().all(|e| e.2 == Some(vec!["w"])));
        assert!(emotes[8..].iter().all(|e| e.2.is_none() && e.3 == Some("+w")), "past the eighth: the plain emote");
        assert_eq!(crate::model::plain(&body), text);
        // A word whose codes were all left off doesn't use the budget.
        let text = format!("{} KEKW+w", ["KEKW+s"; 9].join(" "));
        let body = tv(&text, plus::Mode::Still);
        assert_eq!(tv_of(body.last().unwrap()).2, Some(vec!["w"]));
    }

    // V111-48
    fn bare(text: &str, names: &[&str], sender: &str) -> Tokens {
        let mut r = roster::Roster::new();
        for n in names {
            r.add(n);
        }
        tokenize_with(
            &Input { text, sender: "", emotes: "", gifs: "", bits: 0 },
            &["meee".to_owned()],
            &NoEmotes,
            Some(Known { roster: &r, sender }),
        )
    }

    fn mention_frag(text: &str, login: &str) -> Fragment {
        Fragment::Mention { text: text.into(), login: login.into() }
    }

    #[test]
    fn v111_48_known_bare_names_become_mentions() {
        let t = bare("hi Bob, how is Carl?! and ghost", &["bob", "CARL"], "");
        assert_eq!(
            t.body,
            [
                Fragment::text("hi "),
                mention_frag("Bob", "bob"),
                Fragment::text(", how is "),
                mention_frag("Carl", "carl"),
                Fragment::text("?! and ghost"),
            ]
        );
    }

    #[test]
    fn v111_48_unknown_short_and_embedded_names_stay_text() {
        let t = bare("ab xyz bobby (bob) bob's", &["ab", "bob"], "");
        assert_eq!(t.body, [Fragment::text("ab xyz bobby (bob) bob's")]);
        // Without a roster nothing changes.
        assert_eq!(run("bob", ""), [Fragment::text("bob")]);
    }

    #[test]
    fn v111_48_not_the_sender_links_emotes_or_at_names() {
        let t = bare("bob", &["bob"], "Bob");
        assert_eq!(t.body, [Fragment::text("bob")]);
        let t = bare("bob.tv @bob", &["bob", "bob.tv"], "");
        assert!(matches!(&t.body[0], Fragment::Link { .. }));
        assert_eq!(t.body[2], mention_frag("@bob", "bob"));
        struct Kappa;
        impl Emotes for Kappa {
            fn find(&self, word: &str, _: &str) -> Option<Found> {
                (word == "kappa").then(|| Found::plain(Provider::Twitch, "25"))
            }
        }
        let mut r = roster::Roster::new();
        r.add("kappa");
        let t = tokenize_with(
            &Input { text: "kappa", sender: "", emotes: "", gifs: "", bits: 0 },
            &[],
            &Kappa,
            Some(Known { roster: &r, sender: "" }),
        );
        assert!(matches!(&t.body[0], Fragment::Emote { .. }));
    }

    #[test]
    fn v111_48_your_own_name_still_counts() {
        let t = bare("hey me", &["me"], "");
        assert!(!t.mentions_me);
        let t = bare("hey Meee", &["meee"], "");
        assert!(t.mentions_me);
        assert_eq!(t.body[1], mention_frag("Meee", "meee"));
    }
}
