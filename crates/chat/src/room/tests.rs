use super::*;
use crate::build::seconds_in;
use crate::model::plain;
use crate::tokenize::NoEmotes;

fn room() -> Room {
    Room::new("Chan", Some(Me::new("42", "me", "Me")))
}

fn feed(r: &mut Room, raw: &str) -> Vec<RoomEvent> {
    r.handle_line(&Line::parse(raw).unwrap(), 1_000, &NoEmotes)
}

fn msg(id: &str, user: &str) -> String {
    format!("@id={id};user-id={user};tmi-sent-ts=5 :u{user}!u@u PRIVMSG #chan :hello {id}")
}

#[test]
fn buffer_is_capped() {
    let mut r = room();
    for i in 0..BUFFER + 10 {
        feed(&mut r, &msg(&i.to_string(), "7"));
    }
    let s = r.snapshot();
    assert_eq!(s.messages.len(), BUFFER);
    assert_eq!(s.messages[0].id, "10");
}

#[test]
fn scrollback_raises_the_cap_but_never_below_the_floor() {
    let mut r = room();
    r.set_keep(1_000);
    for i in 0..1_005 {
        feed(&mut r, &msg(&i.to_string(), "7"));
    }
    assert_eq!(r.snapshot().messages.len(), 1_000);
    r.set_keep(100);
    assert_eq!(r.keep(), BUFFER);
    let s = r.snapshot();
    assert_eq!(s.messages.len(), BUFFER);
    assert_eq!(s.messages[0].id, "505");
}

#[test]
fn link_changes_leave_a_line() {
    let mut r = room();
    let text = |evs: &[RoomEvent]| -> Vec<String> {
        evs.iter()
            .filter_map(|e| match e {
                RoomEvent::Message { message } => message.notice.as_ref().map(|n| n.text.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(text(&r.set_status(ConnStatus::Joined, 1)), ["Joined chat"]);
    assert!(r.set_status(ConnStatus::Joined, 2).is_empty());
    assert_eq!(text(&r.set_status(ConnStatus::Reconnecting, 3)), ["Disconnected"]);
    assert_eq!(text(&r.set_status(ConnStatus::Joined, 4)), ["Reconnected"]);
    let auth = r.set_status(ConnStatus::AuthFailed, 5);
    assert!(matches!(auth.as_slice(), [RoomEvent::Status { status: ConnStatus::AuthFailed }]));
    assert_eq!(r.snapshot().messages.len(), 3);
}

fn notice(id: &str) -> String {
    format!("@msg-id={id} :tmi.twitch.tv NOTICE #chan :You can't join more chats.")
}

fn has_status(ev: &[RoomEvent], want: ConnStatus) -> bool {
    ev.iter().any(|e| matches!(e, RoomEvent::Status { status } if *status == want))
}

#[test]
fn notice_before_join_refuses() {
    let mut r = room();
    let ev = feed(&mut r, &notice("some_new_reason"));
    assert!(has_status(&ev, ConnStatus::Refused));
    assert!(ev.iter().any(|e| matches!(e, RoomEvent::Message { message }
        if message.notice.as_ref().is_some_and(|n| n.text.contains("can't join")))));
    assert_eq!(r.status, ConnStatus::Refused);
}

#[test]
fn suspended_is_unavailable_not_refused() {
    let mut r = room();
    feed(&mut r, &notice("msg_channel_suspended"));
    assert_eq!(r.status, ConnStatus::Unavailable);
    // Review: a second notice keeps it suspended, not refused.
    feed(&mut r, &notice("some_new_reason"));
    assert_eq!(r.status, ConnStatus::Unavailable);
}

#[test]
fn notice_after_join_changes_nothing() {
    let mut r = room();
    r.set_status(ConnStatus::Joined, 0);
    let ev = feed(&mut r, &notice("some_new_reason"));
    assert_eq!(r.status, ConnStatus::Joined);
    assert!(ev.iter().any(|e| matches!(e, RoomEvent::Message { .. })));
}

#[test]
fn send_answer_before_join_is_not_a_refusal() {
    let mut r = room();
    r.sending(PendingSend {
        text: "hi".into(),
        action: false,
        reply: None,
        at_ms: 900,
        nonce: None,
        written_ms: Some(0),
        ..PendingSend::default()
    });
    feed(&mut r, &notice("msg_duplicate"));
    assert_eq!(r.status, ConnStatus::Connecting);
}

#[test]
fn anonymous_rooms_are_never_refused() {
    let mut r = Room::new("Chan", None);
    feed(&mut r, &notice("some_new_reason"));
    assert_eq!(r.status, ConnStatus::Connecting);
}

#[test]
fn unanswered_join_refuses_only_while_waiting() {
    let mut r = room();
    // V109-F80 Silence isn't the join limit: the chat just isn't joined.
    let ev = r.join_unanswered(5);
    assert!(matches!(ev.as_slice(), [RoomEvent::Status { status: ConnStatus::NoAnswer }]));
    let mut r = room();
    r.set_status(ConnStatus::Joined, 0);
    r.set_status(ConnStatus::Reconnecting, 1);
    assert!(has_status(&r.join_unanswered(5), ConnStatus::NoAnswer));
    let mut r = room();
    r.set_status(ConnStatus::Joined, 0);
    assert!(r.join_unanswered(5).is_empty());
    assert_eq!(r.status, ConnStatus::Joined);
    let mut r = room();
    r.set_status(ConnStatus::Unavailable, 0);
    assert!(r.join_unanswered(5).is_empty());
    assert_eq!(r.status, ConnStatus::Unavailable);
}

#[test]
fn a_ban_at_join_is_a_ban_not_the_join_limit() {
    // V109-F80 A banned account's JOIN gets msg_banned instead of the echo.
    let mut r = room();
    let ev = feed(&mut r, "@msg-id=msg_banned :tmi.twitch.tv NOTICE #chan :You are permanently banned from talking in chan.");
    assert_eq!(r.status, ConnStatus::Banned);
    assert!(!has_status(&ev, ConnStatus::Refused));
    assert!(ev.iter().any(|e| matches!(e, RoomEvent::Restricted { how: Restriction::Banned })), "the box locks");
    let mut r = room();
    feed(&mut r, &notice("msg_channel_blocked"));
    assert_eq!(r.status, ConnStatus::Banned);
    // Unbanned later: the next JOIN echo lets it in.
    r.set_status(ConnStatus::Joined, 2);
    assert_eq!(r.status, ConnStatus::Joined);
}

#[test]
fn channel_and_send_notices_before_join_are_not_the_join_limit() {
    // V109-F80
    for id in ["msg_timedout", "msg_slowmode", "msg_subsonly", "msg_followersonly", "msg_r9k", "msg_ratelimit", "msg_warned", "msg_requires_verified_phone_number"] {
        let mut r = room();
        feed(&mut r, &notice(id));
        assert_eq!(r.status, ConnStatus::Connecting, "{id}");
    }
    let mut r = room();
    feed(&mut r, &notice("some_new_reason"));
    assert_eq!(r.status, ConnStatus::Refused, "an unknown one still counts");
}

#[test]
fn refused_room_joins_later() {
    let mut r = room();
    r.join_unanswered(1);
    let ev = r.set_status(ConnStatus::Joined, 2);
    assert_eq!(r.status, ConnStatus::Joined);
    assert!(ev.iter().any(|e| matches!(e, RoomEvent::Message { message }
        if message.notice.as_ref().is_some_and(|n| n.text == "Joined chat"))));
}

#[test]
fn deletions_and_timeouts_mark_messages() {
    let mut r = room();
    feed(&mut r, &msg("a", "7"));
    feed(&mut r, &msg("b", "7"));
    feed(&mut r, &msg("c", "8"));
    feed(&mut r, "@target-msg-id=c :tmi.twitch.tv CLEARMSG #chan :hello c");
    let ev = feed(&mut r, "@ban-duration=60;target-user-id=7 :tmi.twitch.tv CLEARCHAT #chan :u7");
    assert!(matches!(&ev[0], RoomEvent::ClearUser { user_id, gone }
        if user_id == "7" && gone.how == GoneHow::TimedOut));
    let s = r.snapshot();
    assert!(s.messages[..3].iter().all(|m| m.has(Flag::Deleted)));
    assert_eq!(s.messages[3].notice.as_ref().unwrap().kind, NoticeKind::Moderation);
    // V107-R34 Why, for the note.
    let how = |i: usize| s.messages[i].meta.gone.as_ref().map(|g| g.how);
    assert_eq!((how(0), how(2)), (Some(GoneHow::TimedOut), Some(GoneHow::Deleted)));
    assert_eq!(s.messages[0].meta.gone.as_ref().and_then(|g| g.secs), Some(60));
}

#[test]
fn v107_r34_a_mod_feed_names_the_mod_and_irc_keeps_it() {
    let mut r = room();
    feed(&mut r, &msg("a", "7"));
    feed(&mut r, &msg("c", "8"));
    let ev = r.gone_user("7", Gone::new(GoneHow::Banned, Some("Kuni".into())));
    assert!(matches!(&ev[..], [RoomEvent::ClearUser { gone, .. }] if gone.by.as_deref() == Some("Kuni")));
    feed(&mut r, "@target-user-id=7 :tmi.twitch.tv CLEARCHAT #chan :u7");
    r.gone_msg("c", Gone::new(GoneHow::Deleted, Some("Mod B".into())));
    feed(&mut r, "@target-msg-id=c :tmi.twitch.tv CLEARMSG #chan :hello c");
    let s = r.snapshot();
    let by = |i: usize| s.messages[i].meta.gone.as_ref().and_then(|g| g.by.clone());
    assert_eq!((by(0).as_deref(), by(1).as_deref()), (Some("Kuni"), Some("Mod B")));
}

#[test]
fn v107_r34_gone_without_a_changed_line_sends_nothing() {
    let mut r = room();
    feed(&mut r, &msg("a", "7"));
    assert!(r.gone_user("9", Gone::new(GoneHow::Banned, None)).is_empty(), "no lines");
    assert!(r.gone_msg("zz", Gone::new(GoneHow::Deleted, None)).is_empty());
    assert_eq!(r.gone_user("7", Gone::new(GoneHow::Banned, Some("Kuni".into()))).len(), 1);
    // The same again (IRC after the mod feed): nothing new.
    assert!(r.gone_user("7", Gone::new(GoneHow::Banned, None)).is_empty());
}

#[test]
fn own_messages_are_echoed_from_userstate() {
    let mut r = room();
    feed(&mut r, "@badges=moderator/1;mod=1 :tmi.twitch.tv USERSTATE #chan");
    assert!(r.privileged());
    r.sending(PendingSend {
        text: "hi there".into(),
        action: false,
        reply: None,
        at_ms: 900,
        nonce: None,
        written_ms: Some(0),
        ..PendingSend::default()
    });
    let ev = feed(&mut r, "@badges=moderator/1;color=#FF0000;display-name=Me;id=sent1;mod=1 :tmi.twitch.tv USERSTATE #chan");
    let RoomEvent::Message { message } = &ev[0] else { panic!("{ev:?}") };
    assert_eq!((message.id.as_str(), plain(&message.body).as_str()), ("sent1", "hi there"));
    assert!(message.has(Flag::Own));
    assert_eq!(message.sender.as_ref().unwrap().badges[0].set.as_ref(), "moderator");
}

/// A lost send leaves no stale entry: the next USERSTATE shows its own text, matched by
/// nonce, also when the lost one is still pending.
#[test]
fn echo_is_matched_by_nonce_after_a_lost_send() {
    let mut r = room();
    let send = |text: &str, nonce: &str| PendingSend {
        text: text.into(),
        action: false,
        reply: None,
        at_ms: 900,
        nonce: Some(nonce.into()),
        written_ms: Some(0),
        ..PendingSend::default()
    };
    r.sending(send("lost", "n1"));
    r.sending(send("dropped", "n2"));
    r.unsend("n2");
    r.sending(send("second", "n3"));
    let ev = lines(feed(&mut r, "@badges=;client-nonce=n3;id=s3;mod=0 :tmi.twitch.tv USERSTATE #chan"));
    let [RoomEvent::Message { message }] = ev.as_slice() else { panic!("{ev:?}") };
    assert_eq!(plain(&message.body), "second");
    // An echo for a send no longer pending shows nothing.
    let ev = feed(&mut r, "@badges=;client-nonce=n2;id=s2;mod=0 :tmi.twitch.tv USERSTATE #chan");
    assert!(lines(ev).is_empty());
    // Without a nonce, the oldest.
    let ev = lines(feed(&mut r, "@badges=;id=s1;mod=0 :tmi.twitch.tv USERSTATE #chan"));
    let [RoomEvent::Message { message }] = ev.as_slice() else { panic!("{ev:?}") };
    assert_eq!(plain(&message.body), "lost");
}

/// V105-06 A room whose rules highlight first messages.
fn first_room() -> Room {
    use crate::rules::Rules;
    use cyex_settings::schema::Highlights;
    let mut r = room();
    r.set_rules(Arc::new(Rules::new(&Highlights::default())));
    r
}

fn sent(r: &mut Room) {
    r.sending(PendingSend {
        text: "hi".into(),
        action: false,
        reply: None,
        at_ms: 900,
        nonce: None,
        written_ms: Some(0),
        ..PendingSend::default()
    });
}

/// Only the events that add or change a line.
fn lines(ev: Vec<RoomEvent>) -> Vec<RoomEvent> {
    ev.into_iter()
        .filter(|e| matches!(e, RoomEvent::Message { .. } | RoomEvent::Update { .. }))
        .collect()
}

const US: &str = "@badges=;color=#FF0000;display-name=Me;id=s1;mod=0 :tmi.twitch.tv USERSTATE #chan";
const RELAYED: &str = "@badge-info=;badges=;color=#FF0000;display-name=Me;first-msg=1;id=s1;room-id=1;tmi-sent-ts=1;user-id=42;mod=0 :me!me@me.tmi.twitch.tv PRIVMSG #chan :hi";

#[test]
fn relayed_own_line_replaces_the_echo() {
    use crate::model::HighlightKind;
    let mut r = first_room();
    sent(&mut r);
    let ev = lines(feed(&mut r, US));
    assert!(matches!(ev.as_slice(), [RoomEvent::Message { .. }]), "{ev:?}");
    let ev = lines(feed(&mut r, RELAYED));
    let [RoomEvent::Update { message }] = ev.as_slice() else { panic!("{ev:?}") };
    assert!(message.has(Flag::FirstMessage) && message.has(Flag::Own));
    assert_eq!(message.meta.highlight.as_ref().map(|h| h.kind), Some(HighlightKind::FirstMessage));
    let s = r.snapshot();
    assert_eq!(s.messages.iter().filter(|m| m.id == "s1").count(), 1);
}

#[test]
fn reader_first_then_userstate_adds_one_line() {
    let mut r = room();
    feed(&mut r, "@slow=10;room-id=1 :tmi.twitch.tv ROOMSTATE #chan");
    sent(&mut r);
    let ev = lines(feed(&mut r, RELAYED));
    assert!(matches!(ev.as_slice(), [RoomEvent::Message { .. }]), "{ev:?}");
    let ev = feed(&mut r, US);
    assert!(ev.iter().all(|e| !matches!(e, RoomEvent::Message { .. })), "{ev:?}");
    assert!(r.state.wait_until.is_some(), "slow mode wait still set");
    assert_eq!(r.snapshot().messages.iter().filter(|m| m.id == "s1").count(), 1);
}

#[test]
fn own_line_from_another_app_is_added() {
    let mut r = room();
    let ev = lines(feed(&mut r, RELAYED));
    assert!(matches!(ev.as_slice(), [RoomEvent::Message { .. }]), "{ev:?}");
}

#[test]
fn upgrade_keeps_deleted() {
    let mut r = first_room();
    sent(&mut r);
    feed(&mut r, US);
    feed(&mut r, "@target-msg-id=s1 :tmi.twitch.tv CLEARMSG #chan :hi");
    let ev = lines(feed(&mut r, RELAYED));
    let [RoomEvent::Update { message }] = ev.as_slice() else { panic!("{ev:?}") };
    assert!(message.has(Flag::Deleted));
}

#[test]
fn reply_to_a_reply_keeps_the_clicked_parent() {
    let mut r = room();
    feed(&mut r, "@id=r;user-id=7;tmi-sent-ts=5 :u7!u@u PRIVMSG #chan :root");
    feed(&mut r, "@id=c;user-id=8;tmi-sent-ts=6;reply-parent-msg-id=r;reply-thread-parent-msg-id=r;reply-parent-user-id=7;reply-parent-user-login=u7;reply-parent-display-name=u7;reply-parent-msg-body=root :u8!u@u PRIVMSG #chan :@u7 a");
    feed(&mut r, "@id=d;user-id=9;tmi-sent-ts=7;reply-parent-msg-id=c;reply-thread-parent-msg-id=r;reply-parent-user-id=8;reply-parent-user-login=u8;reply-parent-display-name=u8;reply-parent-msg-body=a :u9!u@u PRIVMSG #chan :@u8 b");
    let ids = |id: &str| {
        let x = r.reply_to(id).unwrap();
        (x.parent_id, x.thread_id)
    };
    assert_eq!(ids("d"), ("d".to_string(), "r".to_string()));
    assert_eq!(ids("c"), ("c".to_string(), "r".to_string()));
    assert_eq!(ids("r").1, "r");
}

#[test]
fn a_refused_send_is_dropped_and_explained() {
    let mut r = room();
    r.sending(PendingSend {
        text: "same".into(),
        action: false,
        reply: None,
        at_ms: 900,
        nonce: None,
        written_ms: Some(0),
        ..PendingSend::default()
    });
    let ev = feed(&mut r, "@msg-id=msg_duplicate :tmi.twitch.tv NOTICE #chan :Your message was not sent");
    assert_eq!(ev.len(), 1);
    // A later USERSTATE with an id has nothing to echo.
    let ev = feed(&mut r, "@id=x :tmi.twitch.tv USERSTATE #chan");
    assert!(ev.iter().all(|e| !matches!(e, RoomEvent::Message { .. })));
}

#[test]
fn history_goes_first_without_duplicates() {
    let mut r = room();
    feed(&mut r, &msg("live", "7"));
    let lines = [
        msg("h1", "7"),
        msg("h2", "8"),
        msg("live", "7"),
        "@ban-duration=5;target-user-id=8 :tmi.twitch.tv CLEARCHAT #chan :u8".to_owned(),
    ];
    let added = r.history(&lines, 1_000, &NoEmotes);
    assert_eq!(added.len(), 3);
    let ids: Vec<_> = r.snapshot().messages.iter().map(|m| m.id.clone()).collect();
    assert_eq!(ids[..2], ["h1", "h2"]);
    assert_eq!(ids.last().unwrap(), "live");
    let s = r.snapshot();
    assert!(s.messages[1].has(Flag::Deleted) && s.messages[1].has(Flag::History));
    assert!(!s.messages[0].has(Flag::Deleted));
}

#[test]
fn v118_85_a_line_twice_in_the_history_shows_once() {
    let mut r = room();
    let added = r.history(&[msg("h1", "7"), msg("h2", "8"), msg("h1", "7")], 1_000, &NoEmotes);
    assert_eq!(added.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["h1", "h2"]);
    assert_eq!(r.snapshot().messages.len(), 2);
}

#[test]
fn gift_subs_merge_into_their_mass_gift() {
    let mut r = room();
    let mass = r"@id=g0;login=a;msg-id=submysterygift;msg-param-mass-gift-count=2;msg-param-origin-id=77;system-msg=A\sis\sgifting\s2;user-id=9 :tmi.twitch.tv USERNOTICE #chan";
    let one = |n: &str| {
        format!(
            r"@id=g{n};login=a;msg-id=subgift;msg-param-community-gift-id=77;msg-param-origin-id=77;msg-param-recipient-display-name=R{n};msg-param-recipient-user-name=r{n};system-msg=A\sgifted;user-id=9 :tmi.twitch.tv USERNOTICE #chan"
        )
    };
    feed(&mut r, mass);
    let ev = feed(&mut r, &one("1"));
    assert!(
        matches!(&ev[0], RoomEvent::Update { message } if message.notice.as_ref().unwrap().recipients == [NoticeUser::new("R1", "r1")])
    );
    feed(&mut r, &one("2"));
    // The group is full: a third one stands alone.
    let ev = feed(&mut r, &one("3"));
    assert!(matches!(&ev[0], RoomEvent::Message { .. }));
    let s = r.snapshot();
    assert_eq!(s.messages.len(), 2);
    assert_eq!(s.messages[0].notice.as_ref().unwrap().recipients, [NoticeUser::new("R1", "r1"), NoticeUser::new("R2", "r2")]);
}

// V114-36 "Each notice": the single gifts keep their own lines.
#[test]
fn v114_36_each_notice_does_not_merge_gifts() {
    use crate::rules::Rules;
    use cyex_settings::schema::Highlights;
    let mut r = room();
    let mut rules = Rules::new(&Highlights::default());
    rules.gifts_each = true;
    r.set_rules(Arc::new(rules));
    feed(&mut r, r"@id=g0;login=a;msg-id=submysterygift;msg-param-mass-gift-count=2;msg-param-origin-id=77;system-msg=Asissgiftings2;user-id=9 :tmi.twitch.tv USERNOTICE #chan");
    let ev = feed(&mut r, r"@id=g1;login=a;msg-id=subgift;msg-param-community-gift-id=77;msg-param-origin-id=77;msg-param-recipient-display-name=R1;msg-param-recipient-user-name=r1;system-msg=Asgifted;user-id=9 :tmi.twitch.tv USERNOTICE #chan");
    assert!(matches!(&ev[0], RoomEvent::Message { .. }));
    let s = r.snapshot();
    assert_eq!(s.messages.len(), 2);
    assert!(s.messages[0].notice.as_ref().unwrap().recipients.is_empty());
}

#[test]
fn cooldowns_from_slow_mode_and_timeouts() {
    let mut r = room();
    feed(&mut r, "@slow=10;room-id=1 :tmi.twitch.tv ROOMSTATE #chan");
    r.sending(PendingSend {
        text: "x".into(),
        action: false,
        reply: None,
        at_ms: 1_000,
        nonce: None,
        written_ms: Some(0),
        ..PendingSend::default()
    });
    feed(&mut r, "@id=s1 :tmi.twitch.tv USERSTATE #chan");
    assert_eq!(r.state.wait_until, Some(11_000));
    feed(
        &mut r,
        "@msg-id=msg_timedout :tmi.twitch.tv NOTICE #chan :You are timed out for 600 more seconds.",
    );
    // V113-12 A timeout is the lock's clock, not the wait's: a lifted one left "1209423s" behind.
    assert_eq!(r.state.wait_until, Some(11_000), "a timeout NOTICE is no wait");
    feed(&mut r, "@ban-duration=1209600;target-user-id=42 :tmi.twitch.tv CLEARCHAT #chan :me");
    assert_eq!(r.state.wait_until, Some(11_000), "nor is our own CLEARCHAT");
    assert_eq!(seconds_in("You will be able to talk again in 3 seconds."), Some(3));
}

#[test]
fn a_lifted_timeout_leaves_no_wait_to_block_a_send() {
    // V113-12 send.rs refuses while `wait_until` is ahead; a 2-week timeout lifted early
    // used to leave it there (and its countdown in the box).
    let mut r = room();
    feed(&mut r, "@ban-duration=1209600;target-user-id=42 :tmi.twitch.tv CLEARCHAT #chan :me");
    feed(&mut r, "@msg-id=msg_timedout :tmi.twitch.tv NOTICE #chan :You are timed out for 1209423 more seconds.");
    let now = 5_000;
    assert!(r.state.wait_until.filter(|u| *u > now).is_none(), "{:?}", r.state.wait_until);
}

#[test]
fn huge_durations_hold_instead_of_wrapping() {
    // V110-F80
    let mut r = room();
    feed(&mut r, "@ban-duration=18446744073709551615;target-user-id=42 :tmi.twitch.tv CLEARCHAT #chan :me");
    // V113-12 The lock (not the wait) holds it; the room still says it was restricted.
    assert_eq!(r.state.wait_until, None);
    let mut r = room();
    let ev = feed(&mut r, "@msg-id=msg_timedout :tmi.twitch.tv NOTICE #chan :You are timed out for 9223372036854775807 more seconds.");
    assert_eq!(r.state.wait_until, None);
    assert!(ev.iter().all(|e| !matches!(e, RoomEvent::State { .. })), "{ev:?}");
}

#[test]
fn redemptions_get_their_title_and_replies_their_header() {
    let mut r = room();
    r.set_rewards(HashMap::from([("r1".to_owned(), ("Hydrate".to_owned(), 500))]));
    feed(&mut r, "@id=m1;user-id=7;custom-reward-id=r1 :u!u@u PRIVMSG #chan :drink");
    let s = r.snapshot();
    let reward = s.messages[0].reward.as_ref().unwrap();
    assert_eq!((reward.title.as_deref(), reward.cost), (Some("Hydrate"), Some(500)));
    let reply = r.reply_to("m1").unwrap();
    assert_eq!((reply.parent_body.as_str(), reply.thread_id.as_str()), ("drink", "m1"));
    assert!(r.reply_to("nope").is_none());
}

#[test]
fn points_highlight_gets_its_cost_when_known() {
    let mut r = room();
    feed(&mut r, "@id=h1;user-id=7;msg-id=highlighted-message :u!u@u PRIVMSG #chan :a");
    r.set_rewards(HashMap::from([("highlighted-message".to_owned(), ("Highlight My Message".to_owned(), 100))]));
    feed(&mut r, "@id=h2;user-id=7;msg-id=highlighted-message :u!u@u PRIVMSG #chan :b");
    let s = r.snapshot();
    let cost = |i: usize| s.messages[i].reward.as_ref().unwrap().cost;
    assert_eq!((cost(0), cost(1)), (None, Some(100)));
}

#[test]
fn recent_messages_of_a_user() {
    let mut r = room();
    for i in 0..15 {
        feed(&mut r, &msg(&format!("m{i}"), if i % 2 == 0 { "7" } else { "8" }));
    }
    let last = r.recent_from("7", 3);
    assert_eq!(last.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["m10", "m12", "m14"]);
}

#[test]
fn the_first_pin_read_is_news_even_with_nothing_pinned() {
    let mut r = room();
    assert!(!r.snapshot().pin_known);
    assert!(r.set_pinned(None).is_some(), "V103-04 first read");
    assert!(r.snapshot().pin_known);
    assert!(r.set_pinned(None).is_none(), "unchanged");
}

#[test]
fn a_new_pin_replaces_the_old_one() {
    let mut r = room();
    feed(&mut r, &msg("a", "7"));
    feed(&mut r, &msg("b", "8"));
    let pin = |id: &str, n: usize| Pinned {
        id: id.into(),
        by: Some("Mod".into()),
        by_login: Some("mod".into()),
        starts_at: None,
        ends_at: Some("2026-10-19T16:30:00Z".into()),
        paid: false,
        message: (*r.snapshot().messages[n]).clone(),
    };
    let (a, b) = (pin("p1", 0), pin("p2", 1));
    r.set_pinned(Some(a));
    let ev = r.set_pinned(Some(b.clone())).expect("V107 the second pin is news");
    assert!(matches!(ev, RoomEvent::Pinned { pin: Some(p) } if p.id == "p2" && p.message.id == "b"));
    assert_eq!(r.snapshot().pinned, Some(b), "only the new pin is kept");
    // V107 A delete reads the pin again only when it hit the pinned message.
    assert!(r.pins("b") && !r.pins("a"));
    // V107-P4 The delete notice names the sender, from chat or the pin.
    // V107-P7 …and quotes its text, in one lookup.
    assert_eq!(r.sender_and_text("a"), Some((Some("u7".into()), "hello a".into())));
    assert_eq!(r.sender_and_text("nope"), None);
    r.set_pinned(None);
    assert!(!r.pins("b"));
}

#[test]
fn shared_rooms_are_the_recent_source_rooms() {
    let mut r = room();
    let shared = |id: &str, src: &str, ts: i64| {
        format!("@id={id};user-id=7;room-id=1;source-room-id={src};tmi-sent-ts={ts} :u!u@u PRIVMSG #chan :hi")
    };
    feed(&mut r, &shared("a", "2", 100));
    feed(&mut r, &shared("b", "3", 500));
    feed(&mut r, &shared("c", "1", 600));
    feed(&mut r, &shared("d", "3", 700));
    // Newest line, no source room (the buffer is time-ordered).
    feed(&mut r, "@id=e;user-id=7;tmi-sent-ts=800 :u7!u@u PRIVMSG #chan :hello e");
    assert_eq!(r.shared_rooms(0), ["3", "2"]);
    assert_eq!(r.shared_rooms(400), ["3"]);
    assert!(r.shared_rooms(800).is_empty());
}

fn say_at(r: &mut Room, id: usize, text: &str, now_ms: i64) {
    let raw = format!("@id=m{id};user-id=7;tmi-sent-ts=5 :u7!u@u PRIVMSG #chan :{text}");
    r.handle_line(&Line::parse(&raw).unwrap(), now_ms, &NoEmotes);
}

#[test]
fn v108_n25_a_burst_becomes_a_moment_labelled_by_its_word() {
    let mut r = room();
    let mut id = 0;
    for s in 0..200 {
        id += 1;
        say_at(&mut r, id, &format!("calm talk {id}"), s * 1000);
    }
    assert!(r.take_moments().is_empty());
    for s in 200..210 {
        for _ in 0..6 {
            id += 1;
            say_at(&mut r, id, "clutch play", s * 1000 + 500);
        }
    }
    let found = r.take_moments();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, crate::moments::MomentKind::Spike);
    assert_eq!(found[0].label, "clutch");
    assert_eq!(r.moments().len(), 1);
    assert!(r.rate(209_900).per_sec > 4.0);
}

#[test]
fn v108_n25_history_does_not_count_and_a_raid_is_a_moment() {
    let mut r = room();
    let lines: Vec<String> = (0..50)
        .map(|i| format!("@id=h{i};user-id=7;tmi-sent-ts=5 :u7!u@u PRIVMSG #chan :old {i}"))
        .collect();
    r.history(&lines, 1_000, &NoEmotes);
    assert_eq!(r.rate(1_000).peak, 0);
    feed(
        &mut r,
        r"@id=r1;login=a;msg-id=raid;msg-param-displayName=Foo;msg-param-viewerCount=42;system-msg=42\sraiders\sfrom\sFoo\shave\sjoined!;user-id=9 :tmi.twitch.tv USERNOTICE #chan",
    );
    let found = r.take_moments();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, crate::moments::MomentKind::Raid);
}

#[test]
fn own_ban_timeout_and_warning_lock_the_box() {
    // V108-C40
    let restricted = |ev: &[RoomEvent]| {
        ev.iter().find_map(|e| match e {
            RoomEvent::Restricted { how } => Some(*how),
            _ => None,
        })
    };
    let mut r = room();
    let ev = feed(&mut r, "@ban-duration=300;target-user-id=42 :tmi.twitch.tv CLEARCHAT #chan :me");
    assert_eq!(restricted(&ev), Some(Restriction::TimedOut { secs: 300 }));
    let ev = feed(&mut r, "@target-user-id=42 :tmi.twitch.tv CLEARCHAT #chan :me");
    assert_eq!(restricted(&ev), Some(Restriction::Banned));
    let ev = feed(&mut r, "@target-user-id=7 :tmi.twitch.tv CLEARCHAT #chan :someone");
    assert_eq!(restricted(&ev), None, "someone else's ban");
    let ev = feed(&mut r, "@msg-id=msg_banned :tmi.twitch.tv NOTICE #chan :You are permanently banned from talking in chan.");
    assert_eq!(restricted(&ev), Some(Restriction::Banned));
    let ev = feed(&mut r, "@msg-id=msg_timedout :tmi.twitch.tv NOTICE #chan :You are timed out for 42 more seconds.");
    assert_eq!(restricted(&ev), Some(Restriction::TimedOut { secs: 42 }));
    let ev = feed(&mut r, "@msg-id=msg_warned :tmi.twitch.tv NOTICE #chan :Acknowledge the warning to chat.");
    assert_eq!(restricted(&ev), Some(Restriction::Warned));
    let ev = feed(&mut r, "@msg-id=msg_slowmode :tmi.twitch.tv NOTICE #chan :You can talk again in 3 seconds.");
    assert_eq!(restricted(&ev), None);
    let mut anon = Room::new("Chan", None);
    let ev = feed(&mut anon, "@msg-id=msg_banned :tmi.twitch.tv NOTICE #chan :x");
    assert_eq!(restricted(&ev), None, "reading anonymously");
}

#[test]
fn v110_f95_a_channel_id_learned_elsewhere_counts_once() {
    let mut r = room();
    assert!(matches!(r.learn_channel_id("7"), Some(RoomEvent::State { .. })));
    assert_eq!(r.state.channel_id.as_deref(), Some("7"));
    assert!(r.learn_channel_id("8").is_none());
    assert_eq!(r.state.channel_id.as_deref(), Some("7"));
}

/// V111-15 A 7TV set that lands late turns words already in chat into emotes, and only the
/// lines that gained one are sent again.
#[test]
fn v111_15_late_sets_update_lines_already_shown() {
    struct Late;
    impl Emotes for Late {
        fn find(&self, word: &str, _: &str) -> Option<crate::tokenize::Found> {
            (word == "peepoHappy").then(|| crate::tokenize::Found::plain(crate::model::Provider::Seventv, "01H"))
        }
    }
    let mut r = room();
    feed(&mut r, "@id=a;user-id=7;tmi-sent-ts=5 :u7!u@u PRIVMSG #chan :hi peepoHappy");
    feed(&mut r, "@id=b;user-id=8;tmi-sent-ts=6 :u8!u@u PRIVMSG #chan :no emote here");
    let events = r.retokenize_all(&Late);
    assert_eq!(events.len(), 1, "only the line that gained an emote");
    let RoomEvent::Update { message } = &events[0] else { panic!("an update") };
    assert_eq!(message.id, "a");
    assert!(message.body.iter().any(|f| matches!(f, crate::model::Fragment::Emote { id, .. } if &**id == "01H")));
    assert!(r.retokenize_all(&Late).is_empty(), "nothing new the second time");
}

// V111-48 Names typed without `@`: known from who chatted or joined, off unless the rule is on.
#[test]
fn v111_48_bare_names_follow_chatters_and_joins() {
    use crate::model::Fragment;
    use crate::rules::Rules;
    use cyex_settings::schema::Highlights;
    let mut r = room();
    let mut rules = Rules::new(&Highlights::default());
    rules.plain_names = true;
    r.set_rules(Arc::new(rules));
    let mention = |evs: &[RoomEvent]| {
        evs.iter().any(|e| {
            matches!(e, RoomEvent::Message { message }
                if message.body.iter().any(|f| matches!(f, Fragment::Mention { login, .. } if login == "u777")))
        })
    };
    feed(&mut r, &msg("1", "777"));
    let evs = feed(&mut r, "@id=2;user-id=8;tmi-sent-ts=5 :u8!u@u PRIVMSG #chan :hello U777 and joiner");
    assert!(mention(&evs));
    // Joined later: lines already tokenized aren't redone, new ones link.
    r.presence("joiner".into(), true, 2_000);
    let evs = feed(&mut r, "@id=3;user-id=8;tmi-sent-ts=5 :u8!u@u PRIVMSG #chan :hi joiner");
    assert!(evs.iter().any(|e| matches!(e, RoomEvent::Message { message }
        if message.body.iter().any(|f| matches!(f, Fragment::Mention { login, .. } if login == "joiner")))));
    // Setting off: plain text.
    r.set_rules(Arc::new(Rules::new(&Highlights::default())));
    let evs = feed(&mut r, "@id=4;user-id=8;tmi-sent-ts=5 :u8!u@u PRIVMSG #chan :hello u777");
    assert!(!mention(&evs));
}

#[test]
fn v114_m2_the_roster_fills_only_while_bare_names_are_on() {
    use crate::rules::Rules;
    use cyex_settings::schema::Highlights;
    let mut r = room();
    feed(&mut r, &msg("1", "777"));
    r.presence("joiner".into(), true, 2_000);
    assert!(r.roster.is_empty(), "off: nothing kept");
    let mut on = Rules::new(&Highlights::default());
    on.plain_names = true;
    r.set_rules(Arc::new(on));
    assert_eq!(r.roster.len(), 1, "on: who is in the buffer");
    let evs = feed(&mut r, "@id=2;user-id=8;tmi-sent-ts=5 :u8!u@u PRIVMSG #chan :hi u777");
    assert!(evs.iter().any(|e| matches!(e, RoomEvent::Message { message }
        if message.body.iter().any(|f| matches!(f, crate::model::Fragment::Mention { login, .. } if login == "u777")))));
    r.set_rules(Arc::new(Rules::new(&Highlights::default())));
    assert!(r.roster.is_empty(), "off again: it goes");
}

#[test]
fn v111_59_latest_from_is_their_newest_chat_line_here() {
    let mut r = room();
    feed(&mut r, "@id=a1;user-id=7;tmi-sent-ts=5 :bob!bob@bob PRIVMSG #chan :first");
    feed(&mut r, "@id=a2;user-id=7;tmi-sent-ts=6 :bob!bob@bob PRIVMSG #chan :second");
    feed(&mut r, "@id=x1;user-id=8;tmi-sent-ts=7 :eve!eve@eve PRIVMSG #chan :other");
    // Shared chat: bob in another channel doesn't count.
    feed(&mut r, "@id=s1;user-id=7;room-id=1;source-room-id=2;tmi-sent-ts=8 :bob!bob@bob PRIVMSG #chan :elsewhere");
    let got = r.latest_from("BOB").unwrap();
    assert_eq!((got.id.as_str(), plain(&got.body).as_str()), ("a2", "second"));
    // A deleted line is skipped.
    feed(&mut r, "@target-msg-id=a2;login=bob :tmi.twitch.tv CLEARMSG #chan :second");
    assert_eq!(r.latest_from("bob").unwrap().id, "a1");
    assert!(r.latest_from("nobody").is_none());
    assert_eq!(r.latest_from("eve").unwrap().id, "x1");
}
