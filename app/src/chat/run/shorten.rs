//! V114-40 Shorten links you send. With a service chosen in Settings, links in a typed message
//! that are longer than the set length go out as the service's short link. Off, nothing is
//! looked up. A link the service can't shorten, or an answer that takes over `GIVE_UP`, leaves
//! the message as it was typed.

use std::collections::HashMap;
use std::future::Future;
use std::ops::Range;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use cyex_settings::Partition;
use cyex_settings::schema::{Chat, ShortenLinks, ShortenService};
use tauri::{AppHandle, Manager};

use super::RoomKey;
use crate::settings::Settings;

/// The whole lookup, for every link of a message.
const GIVE_UP: Duration = Duration::from_secs(2);
/// Links of one message that are looked up; later ones stay as typed.
const MAX_LINKS: usize = 4;
/// What an answer may be at most.
const ANSWER_MAX: usize = 300;

static CLIENT: LazyLock<Option<reqwest::Client>> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent(cyex_core::app::user_agent())
        .timeout(GIVE_UP)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()
});

type Turns = HashMap<RoomKey, Arc<tokio::sync::Mutex<()>>>;

/// V114-40 One turn at a time per room for typed lines, held from the lookup to the queueing.
static TURNS: LazyLock<std::sync::Mutex<Turns>> = LazyLock::new(Default::default);

/// Waits for this room's turn (first come, first served). Dropping the guard ends it.
pub async fn turn(key: &RoomKey) -> tokio::sync::OwnedMutexGuard<()> {
    let lock = turn_lock(&mut TURNS.lock().unwrap_or_else(|p| p.into_inner()), key);
    lock.lock_owned().await
}

/// This room's turn lock. V114-M8 Locks nobody holds or waits on go, so rooms typed in
/// once don't stay.
fn turn_lock(turns: &mut Turns, key: &RoomKey) -> Arc<tokio::sync::Mutex<()>> {
    turns.retain(|_, l| Arc::strong_count(l) > 1);
    turns.entry(key.clone()).or_default().clone()
}

/// `text` with its long links shortened, as Settings says. Off: `text` itself, at once.
pub async fn outgoing(app: &AppHandle, text: &str) -> String {
    let cfg = app.state::<Settings>().read::<Chat>(Partition::Chat).shorten_links;
    if cfg.service == ShortenService::Off {
        return text.to_owned();
    }
    let Some(client) = CLIENT.as_ref() else { return text.to_owned() };
    replace(text, usize::from(cfg.min_length), GIVE_UP, |link| {
        let ask = request_url(&cfg, &link);
        async move { fetch(client, &ask?).await }
    })
    .await
}

/// The address that shortens `link`, for the service in `cfg`.
fn request_url(cfg: &ShortenLinks, link: &str) -> Option<String> {
    let enc: String = url::form_urlencoded::byte_serialize(link.as_bytes()).collect();
    match cfg.service {
        ShortenService::Off => None,
        ShortenService::IsGd => Some(format!("https://is.gd/create.php?format=simple&url={enc}")),
        ShortenService::VGd => Some(format!("https://v.gd/create.php?format=simple&url={enc}")),
        ShortenService::Custom => {
            cyex_settings::schema::valid_template(&cfg.template).then(|| cfg.template.replace("{url}", &enc))
        }
    }
}

/// One GET; the answer's text when it is a single short link. The address is never logged.
async fn fetch(client: &reqwest::Client, url: &str) -> Option<String> {
    let mut res = client.get(url).send().await.ok()?;
    if !res.status().is_success() {
        return None;
    }
    let mut body = Vec::new();
    while body.len() <= ANSWER_MAX {
        match res.chunk().await.ok()? {
            Some(chunk) => body.extend_from_slice(&chunk),
            None => break,
        }
    }
    answer(&String::from_utf8_lossy(&body))
}

/// What a service said, when it is one http(s) link and nothing else (is.gd's errors are
/// words, a failing custom service may answer anything).
fn answer(body: &str) -> Option<String> {
    let t = body.trim();
    let one_line = !t.contains(['\n', '\r', ' ']);
    let link = (one_line && t.len() <= ANSWER_MAX && (t.starts_with("https://") || t.starts_with("http://"))).then_some(t)?;
    url::Url::parse(link).ok()?;
    Some(link.to_owned())
}

/// Links in `text` longer than `min` characters: their byte range and the link itself. Trailing
/// punctuation stays outside, and links of the shorteners themselves are left alone.
fn links(text: &str, min: usize) -> Vec<(Range<usize>, String)> {
    let mut out = Vec::new();
    let mut start = None;
    let bounds = text.char_indices().map(|(i, c)| (i, c.is_whitespace())).chain([(text.len(), true)]);
    for (i, space) in bounds {
        match (start, space) {
            (None, false) => start = Some(i),
            (Some(from), true) => {
                start = None;
                let word = &text[from..i];
                let trimmed = word.trim_end_matches(['.', ',', '!', '?', ';', ':', ')', ']', '}', '\'', '"']);
                if let Some(link) = candidate(trimmed, min) {
                    out.push((from..from + trimmed.len(), link));
                }
            }
            _ => {}
        }
    }
    out
}

fn candidate(word: &str, min: usize) -> Option<String> {
    let lower = word.get(..8).unwrap_or(word).to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) || word.chars().count() <= min {
        return None;
    }
    let host = url::Url::parse(word).ok()?.host_str()?.to_ascii_lowercase();
    (!matches!(host.as_str(), "is.gd" | "v.gd")).then(|| word.to_owned())
}

/// `text` with each long link replaced by what `ask` returns for it. Past `GIVE_UP`, or with no
/// answer for a link, that part stays as typed.
async fn replace<F, Fut>(text: &str, min: usize, limit: Duration, ask: F) -> String
where
    F: Fn(String) -> Fut,
    Fut: Future<Output = Option<String>>,
{
    let found = links(text, min);
    if found.is_empty() {
        return text.to_owned();
    }
    let work = async {
        let mut answers = Vec::new();
        for (_, link) in found.iter().take(MAX_LINKS) {
            answers.push(ask(link.clone()).await);
        }
        answers
    };
    match tokio::time::timeout(limit, work).await {
        Ok(answers) => apply(text, &found, &answers),
        Err(_) => text.to_owned(),
    }
}

/// The links swapped for their answers, when the answer is shorter.
fn apply(text: &str, found: &[(Range<usize>, String)], answers: &[Option<String>]) -> String {
    let mut out = text.to_owned();
    for ((range, link), short) in found.iter().zip(answers).rev() {
        if let Some(short) = short.as_ref().filter(|s| s.chars().count() < link.chars().count()) {
            out.replace_range(range.clone(), short);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    use super::*;

    #[test]
    fn v114_m8_turns_of_rooms_typed_in_once_go() {
        let mut turns = Turns::new();
        let key = |l: &str| (crate::chat::Identity::Anon, l.to_owned());
        for i in 0..100 {
            drop(turn_lock(&mut turns, &key(&format!("c{i}"))));
        }
        let held = turn_lock(&mut turns, &key("busy"));
        let again = turn_lock(&mut turns, &key("busy"));
        assert!(Arc::ptr_eq(&held, &again), "one lock per room while it's in use");
        assert_eq!(turns.len(), 1);
    }

    const LONG: &str = "https://example.com/a/very/long/path/that/goes/on/and/on?with=query&and=more";

    #[test]
    fn a_room_takes_one_line_at_a_time() {
        use crate::chat::Identity;
        tauri::async_runtime::block_on(async {
            let key = (Identity::Anon, "turns-test".to_owned());
            let other = (Identity::Anon, "turns-test-2".to_owned());
            let first = turn(&key).await;
            // The same room waits; another room doesn't.
            assert!(tokio::time::timeout(Duration::from_millis(50), turn(&key)).await.is_err());
            drop(turn(&other).await);
            drop(first);
            assert!(tokio::time::timeout(Duration::from_millis(50), turn(&key)).await.is_ok());
        });
    }

    #[test]
    fn finds_long_links_and_leaves_punctuation_out() {
        let text = format!("look at {LONG}, and https://x.test/short or {LONG}.");
        let found = links(&text, 40);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|(r, l)| &text[r.clone()] == l && l == LONG));
        // Not long enough, not a link, or a shortener's own.
        assert!(links("https://example.com/abc", 40).is_empty());
        assert!(links("example.com/a/very/long/path/that/goes/on/and/on/and/on", 40).is_empty());
        assert!(links("https://is.gd/a_link_that_is_long_enough_to_count_if_it_were_not_ours", 40).is_empty());
        assert!(links("", 40).is_empty());
    }

    #[test]
    fn answers_are_one_short_link_or_nothing() {
        assert_eq!(answer("https://is.gd/abc\n").as_deref(), Some("https://is.gd/abc"));
        for bad in ["Error: Sorry, the URL you entered is on our internal blacklist.", "", "https://a.test/x y", "ftp://a.test/x", "<html>", "https://"] {
            assert_eq!(answer(bad), None, "{bad}");
        }
    }

    #[test]
    fn builds_each_service_address_and_never_a_bad_template() {
        let mut cfg = ShortenLinks { service: ShortenService::IsGd, ..Default::default() };
        assert_eq!(
            request_url(&cfg, "https://a.test/?x=1&y=2").as_deref(),
            Some("https://is.gd/create.php?format=simple&url=https%3A%2F%2Fa.test%2F%3Fx%3D1%26y%3D2")
        );
        cfg.service = ShortenService::VGd;
        assert!(request_url(&cfg, "https://a.test/").unwrap().starts_with("https://v.gd/create.php?"));
        cfg.service = ShortenService::Custom;
        cfg.template = "https://s.test/api?u={url}".into();
        assert_eq!(request_url(&cfg, "https://a.test/b").as_deref(), Some("https://s.test/api?u=https%3A%2F%2Fa.test%2Fb"));
        cfg.template = "https://{url}".into();
        assert_eq!(request_url(&cfg, "https://a.test/b"), None);
        cfg.service = ShortenService::Off;
        assert_eq!(request_url(&cfg, "https://a.test/b"), None);
    }

    #[tokio::test]
    async fn replaces_the_long_links_and_keeps_the_rest() {
        let asked = Mutex::new(Vec::new());
        let text = format!("/me see {LONG} and https://x.test/short!");
        let out = replace(&text, 40, GIVE_UP, |link| {
            asked.lock().unwrap().push(link);
            async { Some("https://is.gd/Ab1".to_owned()) }
        })
        .await;
        assert_eq!(out, "/me see https://is.gd/Ab1 and https://x.test/short!");
        assert_eq!(asked.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_failed_or_longer_answer_keeps_the_original() {
        let text = format!("{LONG} then {LONG}");
        let out = replace(&text, 40, GIVE_UP, |_| async { None }).await;
        assert_eq!(out, text);
        let out = replace(&text, 40, GIVE_UP, |_| async { Some(format!("{LONG}/longer")) }).await;
        assert_eq!(out, text);
        // One answers, one doesn't.
        let n = Mutex::new(0);
        let out = replace(&text, 40, GIVE_UP, |_| {
            let mut n = n.lock().unwrap();
            *n += 1;
            let a = (*n == 2).then(|| "https://v.gd/z".to_owned());
            async move { a }
        })
        .await;
        assert_eq!(out, format!("{LONG} then https://v.gd/z"));
    }

    #[tokio::test]
    async fn a_slow_service_leaves_the_message_as_typed() {
        let text = format!("go {LONG}");
        let out = replace(&text, 40, Duration::from_millis(30), |_| async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Some("https://is.gd/x".to_owned())
        })
        .await;
        assert_eq!(out, text);
    }

    /// A local server answering one GET with `reply`; returns its address and, once it has
    /// answered, the request line.
    fn mock(reply: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        let task = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let n = sock.read(&mut buf).unwrap();
            let head = String::from_utf8_lossy(&buf[..n]).into_owned();
            let _ = sock.write_all(reply.as_bytes());
            head.lines().next().unwrap_or_default().to_owned()
        });
        (addr, task)
    }

    #[tokio::test]
    async fn fetch_reads_the_short_link_from_a_local_service() {
        let client = reqwest::Client::new();
        let (addr, task) = mock("HTTP/1.1 200 OK\r\nContent-Length: 17\r\nConnection: close\r\n\r\nhttps://is.gd/abc");
        let got = fetch(&client, &format!("{addr}/create?u=x")).await;
        assert_eq!(got.as_deref(), Some("https://is.gd/abc"));
        assert!(task.join().unwrap().starts_with("GET /create?u=x "));
        // A refusal, and a page that isn't a link.
        let (addr, _t) = mock("HTTP/1.1 500 Oops\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        assert_eq!(fetch(&client, &addr).await, None);
        let (addr, _t) = mock("HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nSorry.");
        assert_eq!(fetch(&client, &addr).await, None);
    }
}
