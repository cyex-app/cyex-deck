//! V116-13 Global mentions rows in a chat. V117-16 Every chat, open when the line came or later.

use std::collections::HashSet;

use super::*;
use crate::build::Me;
use crate::irc::Line;
use crate::model::{HighlightKind, RoomEvent};
use crate::tokenize::NoEmotes;
use cyex_settings::schema::{Alert, Highlights, PhraseRule};

fn row(pattern: &str, color: &str, show: bool) -> PhraseRule {
    PhraseRule { pattern: pattern.into(), alert: Alert { color: color.into(), show, ..Alert::default() }, ..PhraseRule::default() }
}

/// Me is `me` (id 42); "cyex" is on the global list only.
fn room(h: Highlights) -> Room {
    let h = Highlights { global: true, global_list: vec![row("cyex", "#aa0000", true)], ..h };
    let mut rules = Rules::new(&h);
    rules.set_own_ids(HashSet::from(["42".to_owned(), "43".to_owned()]));
    let mut r = Room::new("chan", Some(Me::new("42", "me", "Me")));
    r.set_rules(Arc::new(rules));
    r
}

fn say(r: &mut Room, user: &str, text: &str) -> Vec<RoomEvent> {
    let raw = format!("@id=m{user};user-id={user};tmi-sent-ts=1000 :u{user}!u@u PRIVMSG #chan :{text}");
    r.handle_line(&Line::parse(&raw).unwrap(), 1_000, &NoEmotes)
}

fn message(ev: &[RoomEvent]) -> &ChatMessage {
    match ev.iter().find(|e| matches!(e, RoomEvent::Message { .. })) {
        Some(RoomEvent::Message { message }) => message,
        _ => panic!("{ev:?}"),
    }
}

fn kind(m: &ChatMessage) -> Option<(HighlightKind, Option<&str>)> {
    m.meta.highlight.as_ref().map(|h| (h.kind, h.color.as_deref()))
}

// The owner's case: a word only the global list has, in an open chat, is that chat's mention.
// The room asks for no sound or feed of its own: the global path does that, once per message.
#[test]
fn v116_13_a_global_word_in_an_open_chat_is_its_mention() {
    let mut r = room(Highlights::default());
    let ev = say(&mut r, "7", "I use cyex daily");
    let m = message(&ev);
    assert_eq!(kind(m), Some((HighlightKind::Mention, Some("#aa0000"))));
    assert!(m.has(Flag::Mention));
    assert!(r.take_outcomes().is_empty(), "no second alert or copy from the room");
}

// V117-16 (was V116-13's "not open: left alone") A room the app has no tab or window for yet,
// e.g. one only the miner sits in: its lines keep the global colour, so opening it later shows
// them highlighted, live lines and history alike.
#[test]
fn v117_16_a_chat_opened_later_shows_global_words_highlighted() {
    let mut r = room(Highlights::default());
    let ev = say(&mut r, "7", "I use cyex daily");
    let m = message(&ev);
    assert_eq!(kind(m), Some((HighlightKind::Mention, Some("#aa0000"))));
    assert!(m.has(Flag::Mention));
    let line = "@id=h2;user-id=8;tmi-sent-ts=900 :u8!u@u PRIVMSG #chan :old cyex line".to_owned();
    let old = r.history(&[line], 1_000, &NoEmotes);
    assert_eq!(kind(&old[0]), Some((HighlightKind::Mention, Some("#aa0000"))));
    // What a view opening now gets: the kept lines, highlighted.
    let kept = r.snapshot_tail(10).messages;
    assert!(kept.iter().all(|m| kind(m) == Some((HighlightKind::Mention, Some("#aa0000")))), "{kept:?}");
    assert!(r.take_outcomes().is_empty(), "no alert or feed copy from the room");
}

// One highlight: the chat's own rule keeps its kind and colour; the line still counts as a
// mention when the own rule already made it one.
#[test]
fn v116_13_the_own_rule_wins() {
    let own = Highlights { phrases: vec![row("daily", "#00bb00", false)], ..Highlights::default() };
    let mut r = room(own.clone());
    let ev = say(&mut r, "7", "I use cyex daily");
    let m = message(&ev);
    assert_eq!(kind(m), Some((HighlightKind::Rule, Some("#00bb00"))));
    assert!(m.has(Flag::Mention), "the global row still lights the tab as a mention");
    let own = Highlights { phrases: vec![row("cyex", "#0000cc", true)], ..Highlights::default() };
    let mut r = room(own);
    let m = message(&say(&mut r, "7", "I use cyex daily")).clone();
    assert_eq!(kind(&m), Some((HighlightKind::Mention, Some("#0000cc"))));
}

// Your own lines, any signed-in account's, and never-highlight senders aren't global mentions.
#[test]
fn v116_13_not_from_you_or_never_highlight() {
    let mut r = room(Highlights { never: vec!["u9".into()], ..Highlights::default() });
    for user in ["42", "43", "9"] {
        let ev = say(&mut r, user, "cyex is nice");
        let m = message(&ev);
        assert_eq!(kind(m), None, "{user}");
        assert!(!m.has(Flag::Mention), "{user}");
    }
}

// A row with the Mentions tab off colours the line, like an own word without it.
#[test]
fn v116_13_a_row_without_the_tab_only_colours() {
    let mut r = room(Highlights::default());
    let mut rules = Rules::new(&Highlights {
        global: true,
        global_list: vec![row("cyex", "#aa0000", false)],
        ..Highlights::default()
    });
    rules.set_own_ids(HashSet::new());
    r.set_rules(Arc::new(rules));
    let ev = say(&mut r, "7", "cyex");
    let m = message(&ev);
    assert_eq!(kind(m), Some((HighlightKind::Rule, Some("#aa0000"))));
    assert!(!m.has(Flag::Mention));
}

// The switch off: the list finds nothing anywhere.
#[test]
fn v116_13_the_switch_off_finds_nothing() {
    let h = Highlights { global: false, global_list: vec![row("cyex", "#aa0000", true)], ..Highlights::default() };
    let mut r = Room::new("chan", None);
    r.set_rules(Arc::new(Rules::new(&h)));
    assert_eq!(kind(message(&say(&mut r, "7", "cyex"))), None);
    r.set_rules(Arc::new(Rules::new(&Highlights { global: true, ..h })));
    assert_eq!(kind(message(&say(&mut r, "8", "I use cyex"))), Some((HighlightKind::Mention, Some("#aa0000"))));
    assert_eq!(kind(message(&say(&mut r, "9", "cyexdeck"))), None, "whole words");
}

// History is highlighted the same way as own rules highlight it.
#[test]
fn v116_13_history_is_highlighted_too() {
    let line = "@id=h1;user-id=7;tmi-sent-ts=900 :u7!u@u PRIVMSG #chan :cyex in history".to_owned();
    let mut r = room(Highlights::default());
    let old = r.history(std::slice::from_ref(&line), 1_000, &NoEmotes);
    assert_eq!(kind(&old[0]), Some((HighlightKind::Mention, Some("#aa0000"))));
    assert!(old[0].has(Flag::History) && old[0].has(Flag::Mention));
}
