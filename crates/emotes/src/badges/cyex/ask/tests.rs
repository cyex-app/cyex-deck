use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use super::super::{BASE, Loaded, build};
use super::*;

const APP_BADGES: &str = include_str!("../../../../tests/fixtures/cyex/app-badges.json");
const APP_USERS: &str = include_str!("../../../../tests/fixtures/cyex/app-users.json");
const DECK_BADGES: &str = include_str!("../../../../tests/fixtures/cyex/deck-badges.json");
const DECK_USERS: &str = include_str!("../../../../tests/fixtures/cyex/deck-users.json");

fn reply(status: u16, etag: Option<&str>, body: &str) -> Reply {
    Reply { status, etag: etag.map(str::to_owned), body: body.as_bytes().to_vec(), retry_after: None }
}

fn deck_kinds(json: &str) -> Kinds {
    serde_json::from_str::<deck::Badges>(json).unwrap().into()
}

fn deck_users(json: &str) -> Snapshot {
    serde_json::from_str::<deck::Users>(json).unwrap().into()
}

/// Everything chat gets, in one order.
fn text(l: &Loaded) -> (Vec<String>, Vec<String>) {
    let mut defs: Vec<String> = l.defs.iter().map(|d| format!("{d:?}")).collect();
    let mut users: Vec<String> = l.users.iter().map(|(u, b)| format!("{u} {b:?}")).collect();
    defs.sort();
    users.sort();
    (defs, users)
}

#[test]
fn v119_27_real_answers_of_both_apis_give_everyone_the_same_badges() {
    let (old_kinds, new_kinds): (Kinds, _) = (serde_json::from_str(APP_BADGES).unwrap(), deck_kinds(DECK_BADGES));
    let (old, new): (Snapshot, _) = (serde_json::from_str(APP_USERS).unwrap(), deck_users(DECK_USERS));
    assert_eq!(new.users, old.users);
    assert_eq!(new.users.len(), 16);
    let (a, b) = (build(Some(&old_kinds), BASE, &old.users), build(Some(&new_kinds), BASE, &new.users));
    assert_eq!(text(&b), text(&a), "ids, titles, every picture size, still and moving, numbers");
    assert_eq!((b.defs.len(), b.users.len()), (13, 16), "10 founders, Prism, Admin, Beta Tester");
    assert!(b.defs.iter().all(|d| d.image2x.contains("/2x.webp") && d.still.as_ref().is_some_and(|s| s.contains("/2x.png"))));
    assert_eq!(new_kinds.one_time(BASE), old_kinds.one_time(BASE), "the picker's list");
    assert_eq!(new_kinds.one_time(BASE).len(), 4, "without `custom`");
}

#[test]
fn v119_27_a_wearers_own_picture_and_a_still_kind_match_too() {
    let old: Snapshot = serde_json::from_str(
        r#"{"users":{"900":[{"id":"spark"},{"id":"custom","images":{"1x":"https://m.example/1.png","2x":"https://m.example/2.png","4x":"https://m.example/4.png","large":"https://m.example/l.png"}}]}}"#,
    )
    .unwrap();
    let file = |n: &str, still: bool| format!(r#"{{"name":"{n}","is_static":{still},"url":"https://m.example/{n}","format":"x","width":1,"height":1}}"#);
    let own = [("1", "1x"), ("2", "2x"), ("4", "4x"), ("l", "large")]
        .map(|(f, n)| format!(r#"{{"name":"{n}.png","is_static":true,"url":"https://m.example/{f}.png"}}"#))
        .join(",");
    let new = deck_users(&format!(
        r#"{{"users":[{{"platform_user_id":"900","badges":[{{"badge_id":"spark","number":null,"image":null}},{{"badge_id":"custom","number":null,"image":{{"animated":false,"files":[{own}]}}}}]}}]}}"#
    ));
    assert_eq!(new.users, old.users);
    // A kind that doesn't move, its pictures on another host; WebP before PNG in the list.
    let files = ["1x.webp", "1x.png", "2x.png", "4x.png"].map(|n| file(n, true)).join(",");
    let kinds = deck_kinds(&format!(r#"{{"badges":[{{"id":"spark","name":"Spark","tooltip":" ","image":{{"files":[{files}]}}}},{{"id":"custom","name":"cyex Plus","tooltip":"cyex Plus","image":null}}]}}"#));
    let l = build(Some(&kinds), BASE, &new.users);
    let d = l.defs.iter().find(|d| d.id == "cyex:spark").unwrap();
    assert_eq!((d.title.as_str(), d.image1x.as_str(), d.still.as_deref()), ("Spark", "https://m.example/1x.png", None));
    assert_eq!(l.users["900"], ["cyex:spark", "cyex:u900"]);
    let own = l.defs.iter().find(|d| d.id == "cyex:u900").unwrap();
    assert_eq!((own.title.as_str(), own.image_large.as_deref()), ("cyex Plus", Some("https://m.example/l.png")));
}

#[test]
fn v119_27_pictures_stay_https_only() {
    let kinds = deck_kinds(r#"{"badges":[{"id":"spark","name":"Spark","image":{"files":[{"name":"1x.png","is_static":true,"url":"http://m.example/1x.png"}]}}]}"#);
    let new = deck_users(r#"{"users":[{"platform_user_id":"900","badges":[{"badge_id":"spark"}]}]}"#);
    assert!(build(Some(&kinds), BASE, &new.users).defs.is_empty());
}

#[test]
fn a_tag_goes_back_only_to_the_api_it_came_from() {
    let mut t = Tagged::default();
    assert_eq!(t.header(Source::Deck), None);
    let first = t.read(Source::Deck, reply(200, Some("W/\"abc-gz\""), DECK_USERS)).unwrap().unwrap();
    assert_eq!(first.users.len(), 16);
    assert_eq!((t.header(Source::Deck), t.header(Source::First)), (Some("W/\"abc-gz\""), None));
    assert!(t.read(Source::Deck, reply(304, None, "")).unwrap().is_none(), "unchanged");
    assert!(t.read(Source::First, reply(304, None, "")).is_err(), "not this one's tag");
    assert_eq!(t.header(Source::Deck), Some("W/\"abc-gz\""), "a 304 keeps the tag");
    t.read(Source::First, reply(200, Some("\"1\""), APP_USERS)).unwrap();
    assert_eq!((t.header(Source::Deck), t.header(Source::First)), (None, Some("\"1\"")));
    t.reset();
    assert!(t.read(Source::First, reply(304, None, "")).is_err(), "a 304 with nothing loaded is an error");
}

#[test]
fn bad_answers_keep_the_old_tag() {
    let mut t = Tagged::default();
    t.read(Source::Deck, reply(200, Some("\"1\""), r#"{"users":[]}"#)).unwrap();
    assert!(t.read(Source::Deck, reply(200, Some("\"2\""), "not json")).is_err());
    assert!(t.read(Source::Deck, reply(200, Some("\"2\""), "{}")).is_err(), "no list at all isn't an empty one");
    assert!(t.read(Source::Deck, reply(429, None, "")).unwrap_err().is_rate_limited());
    assert!(t.read(Source::Deck, reply(503, None, "")).unwrap_err().is_server_error());
    assert_eq!(t.header(Source::Deck), Some("\"1\""));
    let empty = t.read(Source::Deck, reply(200, None, r#"{"users":[]}"#)).unwrap().unwrap();
    assert!(empty.users.is_empty());
    assert_eq!(t.header(Source::Deck), None, "an answer without a tag asks in full next time");
}

/// Answers each request with `answer(path)` (status line and headers, body); keeps the paths.
fn serve(answer: impl Fn(&str) -> (&'static str, &'static str) + Send + 'static) -> (Bases, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            let mut buf = [0; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or_default().to_owned();
            let (status, body) = answer(&path);
            log.lock().unwrap().push(path);
            let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    (Bases { deck: base.clone(), first: base }, seen)
}

async fn users(answer: impl Fn(&str) -> (&'static str, &'static str) + Send + 'static) -> (Asked<Option<Snapshot>>, Vec<String>) {
    let (at, seen) = serve(answer);
    let got = fetch_users(&Http::new().unwrap(), &at, Source::Deck, &mut Tagged::default()).await;
    let seen = seen.lock().unwrap().clone();
    (got, seen)
}

#[tokio::test]
async fn v119_27_only_cyex_tv_is_asked_while_it_answers() {
    let (a, seen) = users(|_| ("200 OK", DECK_USERS)).await;
    assert_eq!(a.got.unwrap().unwrap().users.len(), 16);
    assert_eq!((a.hold, seen), (None, vec![deck::USERS.to_owned()]));
}

#[tokio::test]
async fn v119_27_slow_down_asks_nobody_else() {
    let (a, seen) = users(|_| ("429 Too Many Requests\r\nRetry-After: 900", "{}")).await;
    assert!(a.got.unwrap_err().is_rate_limited());
    assert_eq!((a.hold, seen.len()), (Some(Duration::from_secs(900)), 1));
    let (at, seen) = serve(|_| ("429 Too Many Requests\r\nRetry-After: 60", "{}"));
    let k = fetch_kinds(&Http::new().unwrap(), &at).await;
    assert!(k.got.is_err() && k.hold == Some(Duration::from_secs(60)));
    assert_eq!(*seen.lock().unwrap(), [deck::KINDS]);
}

#[tokio::test]
async fn v119_27_a_failure_asks_the_first_api_once() {
    for (status, body, hold) in [
        ("503 Service Unavailable\r\nRetry-After: 2400", "", Some(2400)),
        ("500 Internal Server Error", "", None),
        ("404 Not Found", "{}", None),
        ("200 OK", "<html>", None),
    ] {
        let (a, seen) = users(move |p| if p == deck::USERS { (status, body) } else { ("200 OK", APP_USERS) }).await;
        assert_eq!(a.got.unwrap().unwrap().users.len(), 16, "{status}");
        assert_eq!(a.hold, hold.map(Duration::from_secs), "{status}");
        assert_eq!(seen, [deck::USERS, USERS], "{status}");
    }
    let (at, seen) = serve(|p| if p == deck::KINDS { ("502 Bad Gateway", "") } else { ("200 OK", APP_BADGES) });
    let k = fetch_kinds(&Http::new().unwrap(), &at).await;
    assert!(k.got.unwrap().knows("cyex-tester"));
    assert_eq!(*seen.lock().unwrap(), [deck::KINDS, KINDS]);
    // cyex.tv asked for quiet with the kinds: only the first API.
    let (at, seen) = serve(|_| ("200 OK", APP_USERS));
    let a = fetch_users(&Http::new().unwrap(), &at, Source::First, &mut Tagged::default()).await;
    assert!(a.got.unwrap().is_some());
    assert_eq!(*seen.lock().unwrap(), [USERS]);
    // Both down: an error, once each.
    let (a, seen) = users(|_| ("503 Service Unavailable\r\nRetry-After: 30", "")).await;
    assert!(a.got.is_err() && a.hold == Some(Duration::from_secs(30)));
    assert_eq!(seen.len(), 2);
}
