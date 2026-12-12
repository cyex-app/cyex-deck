//! V114-M20 Memory per chat line: struct sizes and the heap a parsed line keeps.
#![allow(unsafe_code)]
//! `cargo test -p cyex-deck --test mem -- --nocapture` prints the numbers; the asserts keep
//! the sizes from creeping back.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

use cyex_chat::build::{Colors, Ctx, Incoming, Me, build};
use cyex_chat::irc::Line;
use cyex_chat::model::{ChatMessage, EmoteLook, Fragment, Provider, Sender};
use cyex_chat::tokenize::{Emotes, Found};

/// Counts live heap bytes and blocks, for this test binary only.
struct Counting;

static BYTES: AtomicIsize = AtomicIsize::new(0);
static BLOCKS: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        BYTES.fetch_add(l.size() as isize, Ordering::Relaxed);
        BLOCKS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        BYTES.fetch_sub(l.size() as isize, Ordering::Relaxed);
        BLOCKS.fetch_sub(1, Ordering::Relaxed);
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        BYTES.fetch_add(new as isize - l.size() as isize, Ordering::Relaxed);
        unsafe { System.realloc(p, l, new) }
    }
}

#[global_allocator]
static A: Counting = Counting;

/// A few channel emotes, the way a provider lookup answers.
struct Some7tv;

impl Emotes for Some7tv {
    fn find(&self, word: &str, _: &str) -> Option<Found> {
        let id = match word {
            "OOOO" => "01F6MQ33FG000FFJ97ZB8MWV52",
            "REAL" => "01GBF5MV1R0006X1K4JTKG8HRJ",
            "LUL" => "01F6NPFNKG0006EC9TQTHAHHP2",
            _ => return None,
        };
        Some(Found {
            look: EmoteLook {
                animated: Some(false),
                size: Some((28, 28)),
            },
            ..Found::plain(Provider::Seventv, id)
        })
    }
}

const LINES: [&str; 4] = [
    "@badge-info=subscriber/26;badges=subscriber/24,premium/1;color=#1E90FF;display-name=SomeViewer;emotes=25:6-10,32-36/1902:12-16;first-msg=0;id=0b6d3a1e-1111-2222-3333-444455556666;mod=0;returning-chatter=0;room-id=71092938;subscriber=1;tmi-sent-ts=1791493255184;turbo=0;user-id=123456789;user-type= :someviewer!someviewer@someviewer.tmi.twitch.tv PRIVMSG #xqc :hello Kappa Keepo what a play, check twitch.tv/xqc Kappa @Other",
    "@badge-info=;badges=;color=;display-name=Plain;emotes=;id=a6b2c1d0-1111-2222-3333-444455556666;room-id=1;tmi-sent-ts=1;user-id=2 :plain!plain@plain.tmi.twitch.tv PRIVMSG #xqc :OOOO REAL",
    r"@badge-info=subscriber/10;badges=subscriber/9;color=#FF0000;display-name=Gifter;id=2;login=gifter;msg-id=resub;msg-param-cumulative-months=10;msg-param-sub-plan=1000;room-id=1;system-msg=Gifter\ssubscribed\sat\sTier\s1.\sThey've\ssubscribed\sfor\s10\smonths!;tmi-sent-ts=1;user-id=3 :tmi.twitch.tv USERNOTICE #xqc :ten months 👋🏽 LUL",
    r"@badge-info=;badges=vip/1;color=#00FF7F;display-name=Replier;id=3;reply-parent-display-name=SomeViewer;reply-parent-msg-body=hello\sKappa;reply-parent-msg-id=0b6d;reply-parent-user-id=123456789;reply-parent-user-login=someviewer;reply-thread-parent-msg-id=0b6d;room-id=1;tmi-sent-ts=1;user-id=4;vip=1 :replier!replier@replier.tmi.twitch.tv PRIVMSG #xqc :@SomeViewer agreed, https://example.com/a?b=c is the link",
];

fn message(raw: &str, colors: &mut Colors, me: &Me) -> ChatMessage {
    let line = Line::parse(raw).unwrap();
    let mut ctx = Ctx::new(Some(me), colors, 0);
    ctx.emotes = &Some7tv;
    match build(&line, &mut ctx).unwrap() {
        Incoming::Message(m) | Incoming::Gift { message: m, .. } => m,
        other => panic!("{other:?}"),
    }
}

/// Live heap bytes and blocks `n` copies of each line keep, per line. `unique`: every copy
/// from another chatter (`user-id` and name changed), so nothing is shared between them.
fn kept(n: usize, unique: bool) -> [(isize, isize); 4] {
    let me = Me::new("42", "me", "Me");
    let mut colors = Colors::default();
    // Warm the colour cache and anything lazy, so only the lines are counted.
    let warm: Vec<_> = LINES.iter().map(|l| message(l, &mut colors, &me)).collect();
    drop(warm);
    let mut out = [(0, 0); 4];
    for (i, raw) in LINES.iter().enumerate() {
        let raws: Vec<String> = (0..n)
            .map(|k| {
                if unique {
                    raw.replace("user-id=", &format!("user-id=9{k}"))
                        .replace("display-name=", &format!("display-name=U{k}"))
                } else {
                    raw.to_string()
                }
            })
            .collect();
        let (b0, k0) = (BYTES.load(Ordering::SeqCst), BLOCKS.load(Ordering::SeqCst));
        // A room keeps lines as `Arc<ChatMessage>`.
        let keep: Vec<_> = raws
            .iter()
            .map(|r| std::sync::Arc::new(message(r, &mut colors, &me)))
            .collect();
        let (b1, k1) = (BYTES.load(Ordering::SeqCst), BLOCKS.load(Ordering::SeqCst));
        // The Vec of pointers isn't part of a line.
        let slots = (n * size_of::<usize>()) as isize;
        out[i] = ((b1 - b0 - slots) / n as isize, (k1 - k0 - 1) / n as isize);
        drop(keep);
    }
    out
}

#[test]
fn v114_m20_line_sizes() {
    let sizes = [
        ("ChatMessage", size_of::<ChatMessage>()),
        ("Fragment", size_of::<Fragment>()),
        ("Sender", size_of::<Sender>()),
    ];
    println!("{sizes:?}");
    let names = ["sub+emotes+link", "plain 7tv", "resub notice", "reply+link"];
    for unique in [false, true] {
        // 200 a kind keeps the shared pools under their first sweep, which would free
        // earlier kinds mid-count.
        let per = kept(200, unique);
        let who = if unique {
            "every line another chatter"
        } else {
            "one chatter"
        };
        for (name, (bytes, blocks)) in names.iter().zip(per) {
            println!("{who}: {name}: {bytes} B in {blocks} blocks per line");
        }
        let avg = per.iter().map(|p| p.0).sum::<isize>() / per.len() as isize;
        println!("{who}: average {avg} B per line");
    }
    // V114-M21, V114-M23 Before: 1.184 and 184 bytes.
    assert!(size_of::<ChatMessage>() <= 200, "{}", size_of::<ChatMessage>());
    assert!(size_of::<Fragment>() <= 88, "{}", size_of::<Fragment>());
}

/// A 7TV channel answer with `n` emotes, ids and names like 7TV's, two channels' worth of
/// the same emotes added at different times by different people (`salt`).
fn seventv_channel(n: usize, salt: usize) -> serde_json::Value {
    let items: Vec<_> = (0..n)
        .map(|i| {
            serde_json::json!({
                "id": format!("01GB{i:022}"),
                "alias": format!("Emote{i}"),
                "addedAt": format!("2023-0{}-1{}T10:22:33.{:03}Z", 1 + (i + salt) % 9, (i + salt) % 10, (i * 7 + salt) % 1000),
                "addedById": format!("01FE{:022}", (i + salt) % 40),
                "flags": { "zeroWidth": false },
                "emote": {
                    "defaultName": format!("Emote{i}"),
                    "aspectRatio": 1.0,
                    "ownerId": format!("01F0{:022}", i % 300),
                    "flags": { "animated": i % 3 == 0, "publicListed": true }
                }
            })
        })
        .collect();
    serde_json::json!({ "data": { "users": { "userByConnection": {
        "id": format!("01U{salt:023}"),
        "style": { "activeEmoteSet": { "id": format!("01S{salt:023}"), "emotes": { "items": items } } }
    } } } })
}

#[test]
fn v114_m20_emote_sizes() {
    use cyex_emotes::seventv::api::parse_channel;
    use cyex_emotes::{Emote, Lookup};
    println!("Emote: {} B", size_of::<Emote>());
    let (n, channels) = (400, 20);
    for same in [false, true] {
        // `same`: every channel added them alike, as BTTV and FFZ records are.
        let raws: Vec<_> = (0..channels)
            .map(|c| seventv_channel(n, if same { 0 } else { c }))
            .collect();
        let (b0, k0) = (BYTES.load(Ordering::SeqCst), BLOCKS.load(Ordering::SeqCst));
        let mut keep = Vec::new();
        for raw in &raws {
            let set = std::sync::Arc::new(parse_channel(raw).unwrap().unwrap().set.unwrap());
            let lookup = Lookup::build([set.as_ref()]);
            keep.push((set, lookup));
        }
        let (b1, k1) = (BYTES.load(Ordering::SeqCst), BLOCKS.load(Ordering::SeqCst));
        let per = |d: isize| d / (n * channels) as isize;
        let how = if same {
            "added alike"
        } else {
            "added at other times"
        };
        println!(
            "7TV channel emote with its lookup entry, {how}: {} B in {} blocks",
            per(b1 - b0),
            per(k1 - k0)
        );
        if same {
            assert!(
                std::sync::Arc::ptr_eq(&keep[0].0.emotes[0], &keep[1].0.emotes[0]),
                "one record for both"
            );
        }
        drop(keep);
    }
    // V114-M24 Before: 240 bytes.
    assert!(size_of::<Emote>() <= 176, "{}", size_of::<Emote>());
}
