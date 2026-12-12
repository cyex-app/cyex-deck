//! V114-M20 The JSON the page gets for every kind of line stays byte for byte the same while
//! the Rust side changes how it keeps them. `fixtures/wire.json` was written before V114-M21;
//! delete it to write it again on purpose.

use std::path::Path;

use cyex_chat::build::{Colors, Ctx, Incoming, Me, build, system};
use cyex_chat::irc::Line;
use cyex_chat::model::{
    ChatMessage, Client, EmoteLook, Gone, GoneHow, Highlight, HighlightKind, NoticeKind, PluginTag, Provider,
    Translation, WordMark,
};
use cyex_chat::tokenize::{Emotes, Found};

struct Some7tv;

impl Emotes for Some7tv {
    fn find(&self, word: &str, _: &str) -> Option<Found> {
        let (id, zero_width, modifier) = match word {
            "OOOO" => ("01F6MQ33FG000FFJ97ZB8MWV52", false, None),
            "REAL" => ("01GBF5MV1R0006X1K4JTKG8HRJ", false, None),
            "RainTime" => ("01GB4CK01800090V9B3D8CGEEX", true, None),
            "ffzX" => ("720507", false, Some(1 << 1)),
            _ => return None,
        };
        Some(Found {
            zero_width,
            modifier,
            unlisted: word == "REAL",
            look: EmoteLook {
                animated: Some(true),
                size: Some((32, 32)),
            },
            ..Found::plain(Provider::Seventv, id)
        })
    }
}

const LINES: &[&str] = &[
    // Sub badges, Twitch emotes, a link, a mention.
    "@badge-info=subscriber/26;badges=subscriber/24,premium/1;color=#1E90FF;display-name=SomeViewer;emotes=25:6-10,32-36/1902:12-16;first-msg=1;id=0b6d3a1e-1111-2222-3333-444455556666;mod=0;returning-chatter=0;room-id=71092938;subscriber=1;tmi-sent-ts=1791493255184;turbo=0;user-id=123456789;user-type= :someviewer!someviewer@someviewer.tmi.twitch.tv PRIVMSG #xqc :hello Kappa Keepo what a play, check twitch.tv/xqc Kappa @Other",
    // Provider emotes, a zero-width one, a modifier, a clip link, a channel, a cheer, my name.
    "@badges=;color=;display-name=Plain;emotes=;id=a1;room-id=1;tmi-sent-ts=1;user-id=2;bits=100;client-nonce=0123456789abcdef0123456789abcdef :plain!plain@plain.tmi.twitch.tv PRIVMSG #xqc :OOOO RainTime REAL ffzX OOOO cheer100 #forsen me https://clips.twitch.tv/SomeSlug-abc",
    // Localized display name, action, reward, highlight, power-up.
    "@badges=vip/1;color=#00FF7F;display-name=サイ;id=a2;room-id=1;tmi-sent-ts=2;user-id=5;custom-reward-id=abc-123 :sai!sai@sai.tmi.twitch.tv PRIVMSG #xqc :\u{1}ACTION waves\u{1}",
    "@badges=;color=#123456;display-name=Hl;id=a3;msg-id=highlighted-message;room-id=1;tmi-sent-ts=3;user-id=6 :hl!hl@hl.tmi.twitch.tv PRIVMSG #xqc :look at me",
    "@badges=;color=#123456;display-name=Fx;id=a4;msg-id=animated-message;animation-id=simmer;room-id=1;tmi-sent-ts=4;user-id=7 :fx!fx@fx.tmi.twitch.tv PRIVMSG #xqc :sparkle",
    // A reply to me, shared chat, a history line that was deleted.
    r"@badge-info=;badges=vip/1;color=#00FF7F;display-name=Replier;id=a5;reply-parent-display-name=Me;reply-parent-msg-body=hello\sKappa;reply-parent-msg-id=0b6d;reply-parent-user-id=42;reply-parent-user-login=me;reply-thread-parent-msg-id=0b6d;room-id=1;tmi-sent-ts=5;user-id=4;vip=1 :replier!replier@replier.tmi.twitch.tv PRIVMSG #xqc :@Me agreed, https://example.com/a?b=c is the link",
    "@badges=;color=;display-name=Guest;id=a6;room-id=1;source-room-id=99;source-badges=moderator/1;source-badge-info=;tmi-sent-ts=6;user-id=8 :guest!guest@guest.tmi.twitch.tv PRIVMSG #xqc :from the other room",
    "@badges=;color=;display-name=Old;historical=1;rm-deleted=1;id=a7;room-id=1;tmi-sent-ts=7;user-id=9 :old!old@old.tmi.twitch.tv PRIVMSG #xqc :gone now",
    // My own line.
    "@badges=broadcaster/1;color=#FF0000;display-name=Me;id=a8;room-id=1;tmi-sent-ts=8;user-id=42 :me!me@me.tmi.twitch.tv PRIVMSG #xqc :my own words",
    // Notices.
    r"@badge-info=subscriber/10;badges=subscriber/9;color=#FF0000;display-name=Gifter;id=n1;login=gifter;msg-id=resub;msg-param-cumulative-months=10;msg-param-sub-plan=1000;room-id=1;system-msg=Gifter\ssubscribed\sat\sTier\s1.;tmi-sent-ts=10;user-id=3 :tmi.twitch.tv USERNOTICE #xqc :ten months 👋🏽 OOOO",
    r"@badges=;color=;display-name=Gifter;id=n2;login=gifter;msg-id=subgift;msg-param-recipient-display-name=Lucky;msg-param-recipient-id=77;msg-param-recipient-user-name=lucky;msg-param-sub-plan=1000;msg-param-months=1;room-id=1;system-msg=Gifter\sgifted\sa\sTier\s1\ssub\sto\sLucky!;tmi-sent-ts=11;user-id=3 :tmi.twitch.tv USERNOTICE #xqc",
    r"@badges=;color=;display-name=Gifter;id=n3;login=gifter;msg-id=submysterygift;msg-param-mass-gift-count=5;msg-param-origin-id=xyz;msg-param-sub-plan=1000;room-id=1;system-msg=Gifter\sis\sgifting\s5\ssubs!;tmi-sent-ts=12;user-id=3 :tmi.twitch.tv USERNOTICE #xqc",
    r"@badges=;color=;display-name=Raider;id=n4;login=raider;msg-id=raid;msg-param-displayName=Raider;msg-param-login=raider;msg-param-viewerCount=1234;room-id=1;system-msg=1234\sraiders\sfrom\sRaider\shave\sjoined!;tmi-sent-ts=13;user-id=10 :tmi.twitch.tv USERNOTICE #xqc",
    r"@badges=moderator/1;color=;display-name=Modder;id=n5;login=modder;msg-id=announcement;msg-param-color=PURPLE;room-id=1;system-msg=;tmi-sent-ts=14;user-id=11 :tmi.twitch.tv USERNOTICE #xqc :Read the rules",
    r"@badges=;color=;display-name=Bits;id=n6;login=bits;msg-id=bitsbadgetier;msg-param-threshold=1000;room-id=1;system-msg=bits\sjust\searned\sa\snew\s1K\sBits\sbadge!;tmi-sent-ts=15;user-id=12 :tmi.twitch.tv USERNOTICE #xqc",
    r"@badges=;color=;display-name=Streak;id=n7;login=streak;msg-id=viewermilestone;msg-param-category=watch-streak;msg-param-value=5;msg-param-copoReward=350;room-id=1;system-msg=Streak\swatched\s5\sconsecutive\sstreams!;tmi-sent-ts=16;user-id=13 :tmi.twitch.tv USERNOTICE #xqc :five",
    "@ban-duration=600;room-id=1;target-user-id=9;tmi-sent-ts=17 :tmi.twitch.tv CLEARCHAT #xqc :old",
    "@room-id=1;target-user-id=9;tmi-sent-ts=18 :tmi.twitch.tv CLEARCHAT #xqc :old",
    "@room-id=1;tmi-sent-ts=19 :tmi.twitch.tv CLEARCHAT #xqc",
    "@msg-id=msg_slowmode :tmi.twitch.tv NOTICE #xqc :This room is in slow mode and you are sending messages too quickly. You will be able to talk again in 5 seconds.",
];

fn lines() -> Vec<ChatMessage> {
    let me = Me::new("42", "me", "Me");
    let mut colors = Colors::default();
    let mut out = Vec::new();
    for raw in LINES {
        let line = Line::parse(raw).unwrap();
        let mut ctx = Ctx::new(Some(&me), &mut colors, 1_000);
        ctx.emotes = &Some7tv;
        match build(&line, &mut ctx) {
            Some(Incoming::Message(m) | Incoming::Gift { message: m, .. }) => out.push(m),
            Some(
                Incoming::ClearUser { notice, .. }
                | Incoming::Clear { notice }
                | Incoming::Notice { notice, .. },
            ) => out.push(notice),
            other => panic!("{raw}: {other:?}"),
        }
    }
    // Everything phase 8 and the rooms add later, on a copy of the first line.
    let mut m = out[0].clone();
    m.id = "every-meta".into();
    set_meta(&mut m);
    out.push(m);
    let mut s = system(NoticeKind::Info, "Connected", 20);
    s.id = "system".into();
    out.push(s);
    out
}

fn set_meta(m: &mut ChatMessage) {
    m.meta.highlight = Some(
        Highlight {
            kind: HighlightKind::Rule,
            color: Some("#ff000080".into()),
            words: Some(vec![WordMark {
                frag: 0,
                from: 0,
                to: 5,
            }]),
        }
        .into(),
    );
    m.meta.repeat = Some(3);
    m.meta.client = Some(Client::Android);
    m.meta.translation = Some(
        Translation {
            text: "hallo".into(),
            from: "de".into(),
        }
        .into(),
    );
    m.meta.effect = Some("rainbow-eclipse".into());
    m.meta.whisper_to = Some("friend".into());
    m.meta.plugin = Some(
        PluginTag {
            id: "p".into(),
            name: "Plug".into(),
        }
        .into(),
    );
    m.meta.gone = Some(
        Gone::new(GoneHow::TimedOut, Some("Kuni".into()))
            .with_login(Some("kuni".into()))
            .with_secs(Some(600))
            .into(),
    );
}

#[test]
fn v114_m20_wire_json_unchanged() {
    let json = serde_json::to_string_pretty(&lines()).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wire.json");
    match std::fs::read_to_string(&path) {
        Ok(want) => assert!(
            want.replace("\r\n", "\n") == json,
            "the page's JSON changed; diff {}",
            path.display()
        ),
        Err(_) => {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &json).unwrap();
        }
    }
}
