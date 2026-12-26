//! V118-30 Ignored highlights, V118-31 hidden and blocked people. Each case is checked without the
//! list first, so a way in that stopped matching by itself fails too.

use std::collections::HashSet;

use super::*;
use crate::build::Me;
use crate::irc::Line;
use crate::model::{HighlightKind, ModRole};
use crate::tokenize::NoEmotes;
use cyex_settings::schema::{
    Alert, AppRule, BadgeRule, Blocked, BlockedShow, Highlights, HiddenUser, PhraseRule, SentFrom, UserRule,
};

fn loud() -> Alert {
    Alert { sound: true, flash: true, notify: true, show: true, route: "Feed".into(), ..Alert::default() }
}

/// Every rule on and as loud as it gets; the sender is bob (id 7).
fn all_rules() -> Highlights {
    let word = |p: &str, alert| PhraseRule { pattern: p.into(), alert, ..PhraseRule::default() };
    let mut h = Highlights {
        phrases: vec![word("pizza", loud()), word("quiet", Alert { color: "#00bb00".into(), ..Alert::default() })],
        users: vec![UserRule { login: "vipbob".into(), alert: loud(), ..UserRule::default() }],
        badges: vec![BadgeRule { badge: "founder".into(), alert: loud(), ..BadgeRule::default() }],
        apps: vec![AppRule { app: SentFrom::Android, alert: loud(), ..AppRule::default() }],
        global: true,
        global_list: vec![word("cyex", loud())],
        ..Highlights::default()
    };
    for b in [&mut h.me, &mut h.replies, &mut h.first_message, &mut h.redeemed, &mut h.announcements, &mut h.subs] {
        b.enabled = true;
        b.alert = loud();
    }
    h
}

fn room(h: &Highlights) -> Room {
    let mut r = Room::new("chan", Some(Me::new("42", "me", "Me")));
    r.set_rules(Arc::new(Rules::new(h)));
    r
}

fn say(r: &mut Room, raw: &str) -> Option<Arc<ChatMessage>> {
    let line = Line::parse(raw).unwrap_or_else(|| panic!("{raw}"));
    r.handle_line(&line, 1_000, &NoEmotes).into_iter().find_map(|e| match e {
        RoomEvent::Message { message } => Some(message),
        _ => None,
    })
}

fn privmsg(tags: &str, login: &str, text: &str) -> String {
    format!("@id=m1;user-id=7;tmi-sent-ts=1000{tags} :{login}!{login}@x PRIVMSG #chan :{text}")
}

/// (what, the line): one for each way into Mentions, Global mentions, a feed or a ping.
fn ways_in() -> Vec<(&'static str, String)> {
    let reply = ";reply-parent-msg-id=p1;reply-parent-user-id=42;reply-parent-user-login=me;reply-parent-display-name=Me;reply-parent-msg-body=hey";
    vec![
        ("your name", privmsg("", "bob", "hi @me")),
        ("a reply", privmsg(reply, "bob", "@me yes")),
        ("a word", privmsg("", "bob", "pizza time")),
        ("a word that only colours", privmsg("", "bob", "quiet now")),
        ("a global word", privmsg("", "bob", "cyex is nice")),
        ("a badge", privmsg(";badges=founder/0", "bob", "hello")),
        ("a highlighted message", privmsg(";msg-id=highlighted-message", "bob", "hello")),
        ("a first message", privmsg(";first-msg=1", "bob", "hello")),
        (
            "an announcement",
            "@id=m1;user-id=7;login=bob;msg-id=announcement;tmi-sent-ts=1000 :tmi.twitch.tv USERNOTICE #chan :pizza for @me".to_owned(),
        ),
    ]
}

fn lit(m: &ChatMessage) -> bool {
    m.meta.highlight.is_some() || m.has(Flag::Mention)
}

#[test]
fn v118_30_ignored_highlights_close_every_way_in() {
    let open = all_rules();
    let by_login = Highlights { never: vec!["bob".into()], ..open.clone() };
    let by_id = Highlights {
        // Renamed since: the row still says the old name.
        never: vec!["oldbob".into()],
        never_ids: [("oldbob".to_owned(), "7".to_owned())].into(),
        ..open.clone()
    };
    for (what, raw) in ways_in() {
        assert!(lit(&say(&mut room(&open), &raw).unwrap()), "{what} highlights without the list");
        for (how, h) in [("login", &by_login), ("id", &by_id)] {
            let mut r = room(h);
            let m = say(&mut r, &raw).unwrap_or_else(|| panic!("{what}: the message still shows"));
            assert!(!lit(&m), "{what}, by {how}: {:?} {:?}", m.meta.highlight, m.flags);
            assert!(r.take_outcomes().is_empty(), "{what}, by {how}: no ping, no feed");
            // Loaded as history (a reload, a chat opened later).
            let old = room(h).history(std::slice::from_ref(&raw), 1_000, &NoEmotes);
            assert!(!lit(&old[0]), "{what}, by {how}, in history");
        }
    }
}

// Your own rule for the same person: the ignore wins. The phone-app rule needs a nonce the parser
// reads, so it is asked of the rules directly.
#[test]
fn v118_30_the_ignore_wins_over_a_people_rule() {
    let raw = privmsg("", "vipbob", "hello");
    let h = all_rules();
    assert!(lit(&say(&mut room(&h), &raw).unwrap()));
    let mut r = room(&Highlights { never: vec!["vipbob".into()], ..h });
    assert!(!lit(&say(&mut r, &raw).unwrap()));
    assert!(r.take_outcomes().is_empty());
}

#[test]
fn v118_30_the_app_someone_writes_from_does_not_count_either() {
    let h = Highlights { never: vec!["bob".into()], ..all_rules() };
    let mut m = (*say(&mut room(&Highlights::default()), &privmsg("", "bob", "hello")).unwrap()).clone();
    m.meta.client = Some(crate::model::Client::Android);
    let ctx = Ctx { channel: "chan", ..Ctx::default() };
    assert!(Rules::new(&all_rules()).highlight(&mut m.clone(), &ctx).pings());
    assert_eq!(Rules::new(&h).highlight(&mut m, &ctx), Outcome::default());
    assert!(!lit(&m));
}

// A name whose id is known is that person only: whoever takes the old name isn't ignored.
#[test]
fn v118_30_someone_new_with_the_old_name_is_not_ignored() {
    let h = Highlights {
        never: vec!["bob".into()],
        never_ids: [("bob".to_owned(), "99".to_owned())].into(),
        ..all_rules()
    };
    assert!(lit(&say(&mut room(&h), &privmsg("", "bob", "hi @me")).unwrap()));
}

// Subs and raids are events, not something they wrote: the Subs row works as for anyone, but
// your name in the text that came with it doesn't count.
#[test]
fn v118_30_a_sub_still_looks_like_a_sub() {
    let raw = "@id=m1;user-id=7;login=bob;msg-id=resub;tmi-sent-ts=1000;system-msg=bob\\ssubscribed :tmi.twitch.tv USERNOTICE #chan :hi @me";
    let mut r = room(&Highlights { never: vec!["bob".into()], ..all_rules() });
    let m = say(&mut r, raw).unwrap();
    assert_eq!(m.meta.highlight.as_ref().map(|h| h.kind), Some(HighlightKind::Sub));
    assert!(!m.has(Flag::Mention));
}

// What Activity leaves out: what they typed, not the event.
#[test]
fn v118_30_activity_skips_what_they_typed() {
    let h = Highlights { never: vec!["bob".into()], ..Highlights::default() };
    let rules = Rules::new(&h);
    let skipped = |raw: &str| rules.ignored_line(&say(&mut room(&h), raw).unwrap());
    for (what, raw) in ways_in() {
        assert_eq!(skipped(&raw), matches!(what, "a highlighted message" | "an announcement"), "{what}");
    }
    assert!(!skipped("@id=m1;user-id=7;login=bob;msg-id=sub;tmi-sent-ts=1000;system-msg=x :tmi.twitch.tv USERNOTICE #chan"));
}

fn blocks_seven(show: BlockedShow, enabled: bool) -> Rules {
    let mut rules = Rules::new(&Highlights { blocked: Blocked { enabled, show }, ..Highlights::default() });
    rules.set_blocked(HashSet::from(["7".to_owned()]));
    rules
}

// V118-31 One answer for chat, Global mentions, quotes and Activity. An unknown role hides.
#[test]
fn v118_31_hidden_and_blocked_people_by_role() {
    let hide = |channel: &str| Highlights {
        hidden_users: vec![HiddenUser { id: "7".into(), login: "bob".into(), channel: channel.into() }],
        ..Highlights::default()
    };
    let mods = || Some(ModRole::Moderator);
    assert!(Rules::new(&hide("")).hides_person("7", "any", mods));
    assert!(Rules::new(&hide("chan")).hides_person("7", "chan", mods));
    assert!(!Rules::new(&hide("chan")).hides_person("7", "other", mods));
    for (show, role, hidden) in [
        (BlockedShow::Never, Some(ModRole::Broadcaster), true),
        (BlockedShow::Moderator, None, true),
        (BlockedShow::Moderator, Some(ModRole::Moderator), false),
        (BlockedShow::Broadcaster, Some(ModRole::LeadModerator), true),
        (BlockedShow::Broadcaster, Some(ModRole::Broadcaster), false),
    ] {
        assert_eq!(blocks_seven(show, true).hides_person("7", "chan", || role), hidden, "{show:?} {role:?}");
        assert!(!blocks_seven(show, false).hides_person("7", "chan", || role), "the switch is off");
    }
}

// V118-31 Someone else's reply that quotes a hidden or blocked person keeps the reply only, live
// and in history.
#[test]
fn v118_31_a_quote_of_a_hidden_person_goes() {
    let raw = "@id=m2;user-id=8;tmi-sent-ts=1000;reply-parent-msg-id=p1;reply-parent-user-id=7;reply-parent-user-login=bob;reply-parent-display-name=Bob;reply-parent-msg-body=secret :amy!a@x PRIVMSG #chan :@Bob no";
    let hidden = Rules::new(&Highlights {
        hidden_users: vec![HiddenUser { id: "7".into(), login: "bob".into(), channel: String::new() }],
        ..Highlights::default()
    });
    let quote = |rules: Rules| {
        let mut r = Room::new("chan", None);
        r.set_rules(Arc::new(rules));
        let live = say(&mut r, raw).unwrap().reply.as_ref().unwrap().parent_body.clone();
        let old = r.history(&[raw.replace("id=m2", "id=m3")], 1_000, &NoEmotes);
        assert_eq!(old[0].reply.as_ref().unwrap().parent_body, live, "history says the same");
        live
    };
    assert_eq!(quote(Rules::default()), "secret");
    assert_eq!(quote(hidden), "Message hidden");
    assert_eq!(quote(blocks_seven(BlockedShow::Never, true)), "Message hidden");
}

// V118-S2 Shown again: the quotes that were hidden meanwhile come back, in lines and in history, and
// the open chat hears of each once. Someone else who is still hidden stays so.
#[test]
fn v118_s2_a_quote_comes_back_with_the_person() {
    let reply = |id: &str, user: &str| format!("@id={id};user-id=8;tmi-sent-ts=1000;reply-parent-msg-id=p1;reply-parent-user-id={user};reply-parent-user-login=bob;reply-parent-display-name=Bob;reply-parent-msg-body=secret :amy!a@x PRIVMSG #chan :@Bob no");
    let hide = |ids: &[&str]| {
        let hidden_users = ids.iter().map(|id| HiddenUser { id: (*id).into(), login: format!("u{id}"), channel: String::new() }).collect();
        Arc::new(Rules::new(&Highlights { hidden_users, ..Highlights::default() }))
    };
    let mut r = Room::new("chan", None);
    r.set_rules(hide(&["7", "9"]));
    r.history(&[reply("h1", "7")], 1_000, &NoEmotes);
    say(&mut r, &reply("m1", "7"));
    say(&mut r, &reply("m2", "9"));
    let quotes = |r: &Room| -> Vec<String> { r.buffer.iter().map(|m| m.reply.as_ref().unwrap().parent_body.clone()).collect() };
    assert_eq!(quotes(&r), ["Message hidden"; 3]);
    assert!(r.set_rules(hide(&["7", "9"])).is_empty(), "nothing changed");
    let back: Vec<String> = r
        .set_rules(hide(&["9"]))
        .into_iter()
        .map(|e| match e {
            RoomEvent::Update { message } => message.id.clone(),
            e => panic!("{e:?}"),
        })
        .collect();
    assert_eq!(back, ["h1", "m1"]);
    assert_eq!(quotes(&r), ["secret", "secret", "Message hidden"]);
    assert!(r.set_rules(hide(&["9"])).is_empty(), "told once");
}

// V118-79 The block list came after the history: what a blocked person said there goes, a quote of
// them is hushed. V119-10 Live lines go too; a chat without blocked people stays as it is.
#[test]
fn v118_79_a_late_block_list_takes_their_history() {
    let line = |id: &str, user: &str, tags: &str| format!("@id={id};user-id={user};tmi-sent-ts=1000{tags} :u{user}!u@x PRIVMSG #chan :hi");
    let quoting = ";reply-parent-msg-id=h7;reply-parent-user-id=7;reply-parent-user-login=bob;reply-parent-display-name=Bob;reply-parent-msg-body=secret";
    let mut r = Room::new("chan", None);
    r.history(&[line("h7", "7", ""), line("h8", "8", quoting), line("h9", "9", "")], 1_000, &NoEmotes);
    say(&mut r, &line("m7", "7", ""));
    assert!(r.drop_hidden(&Rules::default()).is_empty(), "nobody blocked: nothing to redraw");
    let got: Vec<String> = r
        .drop_hidden(&blocks_seven(BlockedShow::Never, true))
        .into_iter()
        .map(|e| match e {
            RoomEvent::Remove { id } => format!("gone {id}"),
            RoomEvent::Update { message } => format!("{} {}", message.id, message.reply.as_ref().unwrap().parent_body),
            e => panic!("{e:?}"),
        })
        .collect();
    assert_eq!(got, ["gone h7", "h8 Message hidden", "gone m7"]);
    let ids: Vec<&str> = r.buffer.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["h8", "h9"]);
    assert!(r.drop_hidden(&blocks_seven(BlockedShow::Never, true)).is_empty(), "told once");
    // V119-10 Hidden by hand: here, and not when it was for another chat.
    let hide = |channel: &str| {
        let hidden_users = vec![HiddenUser { id: "9".into(), login: "u9".into(), channel: channel.into() }];
        Rules::new(&Highlights { hidden_users, ..Highlights::default() })
    };
    assert!(r.drop_hidden(&hide("other")).is_empty());
    assert_eq!(r.drop_hidden(&hide("chan")).len(), 1);
    assert!(hide("chan").same_people(&hide("chan")) && !hide("chan").same_people(&hide("")));
}
