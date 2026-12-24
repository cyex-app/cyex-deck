use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;
use crate::Http;
use crate::helix::{Auth, users_by_id};

fn limit(remaining: u32, reset: i64) -> Option<RateLimit> {
    Some(RateLimit { limit: 800, remaining, reset })
}

#[test]
fn v117_03_unknown_bucket_lets_a_few_go_at_once() {
    let t = Instant::now();
    let mut b = Bucket::default();
    for _ in 0..FIRST_IN_FLIGHT {
        assert_eq!(b.admit(t), None);
    }
    assert_eq!(b.admit(t), Some(t + POLL));
}

#[test]
fn v117_03_a_nearly_empty_bucket_waits_for_the_reset() {
    let t = Instant::now();
    let mut b = Bucket::default();
    assert_eq!(b.admit(t), None);
    assert!(!b.settle(t, 1_000, 200, limit(RESERVE + 2, 1_030)));
    // Two points above the reserve: one more may go, then the rest wait for the reset.
    assert_eq!(b.admit(t), None);
    assert_eq!(b.admit(t), None);
    assert_eq!(b.admit(t), Some(t + Duration::from_secs(30)));
    // Past the reset the bucket is full again.
    assert_eq!(b.admit(t + Duration::from_secs(30)), None);
}

#[test]
fn v117_03_only_an_empty_bucket_429_is_retried() {
    let t = Instant::now();
    let mut b = Bucket::default();
    b.admit(t);
    assert!(b.settle(t, 1_000, 429, limit(0, 1_005)), "empty bucket: again after the reset");
    assert_eq!(b.admit(t), Some(t + Duration::from_secs(5)));
    let mut cap = Bucket::default();
    cap.admit(t);
    assert!(!cap.settle(t, 1_000, 429, limit(640, 1_010)), "points left: an EventSub cap, not retried");
    assert!(!cap.settle(t, 1_000, 429, None), "no headers: not ours to guess");
}

#[test]
fn v117_03_a_passed_reset_still_waits_a_moment_after_a_429() {
    let t = Instant::now();
    let mut b = Bucket::default();
    b.admit(t);
    assert!(b.settle(t, 1_000, 429, limit(0, 999)));
    assert_eq!(b.reset_at, Some(t + MIN_WAIT));
}

#[test]
fn v117_03_answers_out_of_order_keep_the_lowest_count() {
    let t = Instant::now();
    let mut b = Bucket::default();
    b.admit(t);
    b.admit(t);
    b.settle(t, 1_000, 200, limit(700, 1_060));
    b.settle(t, 1_000, 200, limit(750, 1_060));
    assert_eq!(b.remaining, Some(700));
    assert_eq!(b.in_flight, 0);
}

#[test]
fn v117_03_only_helix_requests_have_a_bucket() {
    let http = Http::new().unwrap();
    let auth = Auth { client_id: "c", token: "t" };
    let helix = crate::helix::get(&http, auth, "/users").build().unwrap();
    assert!(key_of(&helix).is_some());
    let other = http.0.get("https://api.betterttv.net/3/cached/emotes/global").build().unwrap();
    assert_eq!(key_of(&other), None);
    let other_token = crate::helix::get(&http, Auth { client_id: "c", token: "u" }, "/users").build().unwrap();
    assert_ne!(key_of(&helix), key_of(&other_token), "one bucket per sign-in");
}

/// A Helix stand-in: answers every request with the next of `replies` (the last repeats) after
/// `delay`, and counts the requests.
async fn mock(replies: Vec<String>, delay: Duration) -> (String, Arc<AtomicUsize>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let seen = Arc::new(AtomicUsize::new(0));
    let count = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else { return };
            let n = count.fetch_add(1, Ordering::SeqCst);
            let reply = replies[n.min(replies.len() - 1)].clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 1024];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(k) => buf.extend_from_slice(&chunk[..k]),
                    }
                }
                tokio::time::sleep(delay).await;
                let _ = s.write_all(reply.as_bytes()).await;
            });
        }
    });
    (format!("http://{addr}"), seen)
}

fn reply(status: &str, remaining: u32, reset: i64, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nRatelimit-Limit: 800\r\nRatelimit-Remaining: {remaining}\r\nRatelimit-Reset: {reset}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

const USER: &str = r#"{"data":[{"id":"1","login":"a","display_name":"A"}]}"#;
const AUTH: Auth<'static> = Auth { client_id: "c", token: "t" };

#[tokio::test]
async fn v117_03_an_empty_bucket_429_waits_and_goes_again() {
    let now = now_unix();
    let (base, seen) = mock(
        vec![
            reply("429 Too Many Requests", 0, now, r#"{"status":429,"message":"Too Many Requests"}"#),
            reply("200 OK", 799, now + 60, USER),
        ],
        Duration::ZERO,
    )
    .await;
    let http = Http::new().unwrap().mocked(&base);
    let t0 = Instant::now();
    let users = users_by_id(&http, AUTH, &["1"]).await.unwrap();
    assert_eq!(users[0].login, "a");
    assert_eq!(seen.load(Ordering::SeqCst), 2);
    assert!(t0.elapsed() >= MIN_WAIT, "waited for the bucket");
}

#[tokio::test]
async fn v117_03_a_429_with_points_left_comes_back_at_once() {
    let now = now_unix();
    let body = r#"{"status":429,"message":"websocket transport cost exceeded"}"#;
    let (base, seen) = mock(vec![reply("429 Too Many Requests", 640, now + 30, body)], Duration::ZERO).await;
    let http = Http::new().unwrap().mocked(&base);
    let err = users_by_id(&http, AUTH, &["1"]).await.unwrap_err();
    assert!(err.is_rate_limited() && err.api_message() == Some("websocket transport cost exceeded"), "{err:?}");
    assert_eq!(seen.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn v117_03_the_same_get_at_once_is_sent_once() {
    let now = now_unix();
    let (base, seen) = mock(vec![reply("200 OK", 799, now + 60, USER)], Duration::from_millis(200)).await;
    let http = Http::new().unwrap().mocked(&base);
    let (a, b, c) = tokio::join!(
        users_by_id(&http, AUTH, &["1"]),
        users_by_id(&http, AUTH, &["1"]),
        users_by_id(&http, AUTH, &["1"]),
    );
    assert_eq!((a.unwrap()[0].id.clone(), b.unwrap()[0].id.clone(), c.unwrap()[0].id.clone()), ("1".into(), "1".into(), "1".into()));
    assert_eq!(seen.load(Ordering::SeqCst), 1);
    // Once it's back, the next one asks again.
    users_by_id(&http, AUTH, &["1"]).await.unwrap();
    assert_eq!(seen.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn v117_03_a_cancelled_call_gives_its_place_back() {
    // A server that never answers: every call is cancelled by its timeout.
    let (base, _) = mock(vec![reply("200 OK", 700, 0, USER)], Duration::from_secs(60)).await;
    let limiter = Limiter::default();
    let client = reqwest::Client::new();
    let key = 7;
    for _ in 0..FIRST_IN_FLIGHT * 2 {
        let req = client.post(format!("{base}/helix/x")).build().unwrap();
        let call = limiter.send(&client, req, key, 1024);
        assert!(tokio::time::timeout(Duration::from_millis(20), call).await.is_err());
    }
    assert_eq!(locked(&limiter.buckets)[&key].in_flight, 0);
}

/// V117-18 Watches a limiter's busy reports: (busy, time since start).
fn watch_busy(limiter: &Limiter) -> Arc<Mutex<Vec<(bool, Duration)>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (log, t0) = (seen.clone(), Instant::now());
    *locked(&limiter.on_busy) = Some(Arc::new(move |busy| locked(&log).push((busy, t0.elapsed()))));
    seen
}

/// The bucket for `key` is empty for the next `wait`.
fn empty_for(limiter: &Limiter, key: u64, wait: Duration) {
    let mut buckets = locked(&limiter.buckets);
    let b = buckets.entry(key).or_default();
    b.remaining = Some(0);
    b.reset_at = Some(Instant::now() + wait);
}

#[tokio::test]
async fn v117_18_a_user_call_waiting_past_the_threshold_is_reported() {
    let (base, _) = mock(vec![reply("200 OK", 700, now_unix() + 60, USER)], Duration::ZERO).await;
    let limiter = Limiter { busy_after: Duration::from_millis(250), ..Limiter::default() };
    let seen = watch_busy(&limiter);
    let client = reqwest::Client::new();
    // Long enough that a busy PC's late timers can't make the report look like the end of the wait.
    empty_for(&limiter, 1, Duration::from_millis(2000));
    // A write is the user's own action.
    let req = client.post(format!("{base}/helix/x")).build().unwrap();
    let t0 = Instant::now();
    let (out, _) = limiter.send(&client, req, 1, 1024).await;
    assert!(out.is_ok());
    assert!(t0.elapsed() >= Duration::from_millis(2000), "it did wait");
    let seen = locked(&seen).clone();
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(seen[0].0 && seen[0].1 >= Duration::from_millis(250), "reported only after the threshold: {seen:?}");
    assert!(seen[0].1 < Duration::from_millis(1500), "and not at the end of the wait: {seen:?}");
    assert!(!seen[1].0 && seen[1].1 >= Duration::from_millis(2000), "cleared when it goes: {seen:?}");
}

#[tokio::test]
async fn v117_18_a_short_wait_and_background_reads_are_not_reported() {
    let (base, _) = mock(vec![reply("200 OK", 700, now_unix() + 60, USER)], Duration::ZERO).await;
    let limiter = Limiter { busy_after: Duration::from_millis(400), ..Limiter::default() };
    let seen = watch_busy(&limiter);
    let client = reqwest::Client::new();
    // A user's call that waits less than the threshold.
    empty_for(&limiter, 1, Duration::from_millis(150));
    let req = client.post(format!("{base}/helix/x")).build().unwrap();
    limiter.send(&client, req, 1, 1024).await.0.unwrap();
    // A background read waits longer than the threshold: no report.
    empty_for(&limiter, 2, Duration::from_millis(600));
    let req = client.get(format!("{base}/helix/x")).build().unwrap();
    limiter.send(&client, req, 2, 1024).await.0.unwrap();
    assert!(locked(&seen).is_empty(), "{:?}", locked(&seen));
    // The same read inside `as_user` is the user's own.
    empty_for(&limiter, 3, Duration::from_millis(600));
    let req = client.get(format!("{base}/helix/y")).build().unwrap();
    as_user(limiter.send(&client, req, 3, 1024)).await.0.unwrap();
    assert_eq!(locked(&seen).iter().map(|(b, _)| *b).collect::<Vec<_>>(), [true, false]);
}
