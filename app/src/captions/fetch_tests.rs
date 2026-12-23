//! L1-L10, L13 of `docs/captions/pass7-download-test-plan.md`, against a small server in the test.

use std::io::{BufRead, BufReader};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use super::*;

/// What the server does with one request; `body` is what it sends before it hangs up.
struct Reply {
    status: &'static str,
    headers: Vec<String>,
    body: Vec<u8>,
}

fn whole(data: &[u8]) -> Reply {
    Reply { status: "200 OK", headers: vec![format!("Content-Length: {}", data.len())], body: data.to_vec() }
}

/// The rest from `from`, as a host with Range support answers.
fn rest(data: &[u8], from: usize) -> Reply {
    let headers = vec![
        format!("Content-Length: {}", data.len() - from),
        format!("Content-Range: bytes {from}-{}/{}", data.len() - 1, data.len()),
    ];
    Reply { status: "206 Partial Content", headers, body: data[from..].to_vec() }
}

fn status(status: &'static str) -> Reply {
    Reply { status, headers: vec!["Content-Length: 0".into()], body: Vec::new() }
}

/// A redirect, as GitHub answers for a release file.
fn to(url: &str) -> Reply {
    Reply { status: "302 Found", headers: vec![format!("Location: {url}"), "Content-Length: 0".into()], body: Vec::new() }
}

fn cut(mut r: Reply, at: usize) -> Reply {
    r.body.truncate(at);
    r
}

type Log = Arc<Mutex<Vec<Option<usize>>>>;

/// Serves `answer(request number, range start)`; the log holds every request's range start.
fn serve(answer: impl Fn(usize, Option<usize>) -> Reply + Send + 'static) -> (String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let log: Log = Arc::default();
    let seen = log.clone();
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { return };
            let Some(from) = request(&stream) else { continue };
            seen.lock().unwrap().push(from);
            let r = answer(n, from);
            let head = format!("HTTP/1.1 {}\r\nConnection: close\r\n{}\r\n\r\n", r.status, r.headers.join("\r\n"));
            let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&r.body));
            let _ = stream.flush();
        }
    });
    (base, log)
}

fn request(stream: &TcpStream) -> Option<Option<usize>> {
    let mut lines = BufReader::new(stream.try_clone().ok()?).lines();
    lines.next()?.ok()?;
    let mut from = None;
    for l in lines {
        let l = l.ok()?.to_ascii_lowercase();
        if l.is_empty() {
            break;
        }
        if let Some(v) = l.strip_prefix("range: bytes=") {
            from = v.trim_end_matches('-').parse().ok();
        }
    }
    Some(from)
}

fn data(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 % 251) as u8).collect()
}

fn spec(data: &[u8]) -> FileSpec {
    let hash: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
    FileSpec { rel: "models/x/a.bin".into(), size: data.len() as u64, sha256: hash.leak() }
}

fn root(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cyex-fetch-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn quick(base: &str) -> Fetcher {
    let mut f = Fetcher::new(base, true).unwrap();
    f.waits = [Duration::from_millis(5); 4];
    f
}

/// One download; the steps as `Some(bytes)` or `None` for "trying again".
async fn get(f: &Fetcher, s: &FileSpec, root: &Path) -> (Result<(), FetchError>, Vec<Option<u64>>) {
    let (_tx, stop) = watch::channel(false);
    let mut steps = Vec::new();
    let r = f
        .file(s, root, &stop, |s| {
            steps.push(match s {
                Step::Have(n) => Some(n),
                Step::Retrying => None,
            });
        })
        .await;
    (r, steps)
}

fn nothing_there(root: &Path, s: &FileSpec) -> bool {
    let dest = root.join(&s.rel);
    !dest.exists() && !part_path(&dest).exists()
}

#[tokio::test]
async fn l1_a_file_arrives_checked_and_in_place() {
    let (d, dir) = (data(300_000), root("l1"));
    let s = spec(&d);
    let body = d.clone();
    let (base, log) = serve(move |_, _| whole(&body));
    let (r, steps) = get(&quick(&base), &s, &dir).await;
    r.unwrap();
    assert_eq!(fs::read(dir.join(&s.rel)).unwrap(), d);
    assert!(!part_path(&dir.join(&s.rel)).exists());
    assert_eq!(steps.last(), Some(&Some(300_000)));
    assert_eq!(*log.lock().unwrap(), [None]);
}

#[tokio::test]
async fn l2_a_cut_download_goes_on_where_it_stopped() {
    let (d, dir) = (data(300_000), root("l2"));
    let s = spec(&d);
    let body = d.clone();
    let (base, log) = serve(move |n, from| match n {
        0 => cut(whole(&body), 100_000),
        1 => cut(rest(&body, from.unwrap()), 50_000),
        _ => rest(&body, from.unwrap()),
    });
    let (r, steps) = get(&quick(&base), &s, &dir).await;
    r.unwrap();
    assert_eq!(fs::read(dir.join(&s.rel)).unwrap(), d);
    // Nothing fetched twice: each request starts exactly where the last one ended.
    assert_eq!(*log.lock().unwrap(), [None, Some(100_000), Some(150_000)]);
    assert_eq!(steps.iter().filter(|s| s.is_none()).count(), 2);
}

#[tokio::test]
async fn l2_a_part_from_before_a_restart_is_used() {
    let (d, dir) = (data(200_000), root("l2b"));
    let s = spec(&d);
    let part = part_path(&dir.join(&s.rel));
    fs::create_dir_all(part.parent().unwrap()).unwrap();
    fs::write(&part, &d[..120_000]).unwrap();
    let body = d.clone();
    let (base, log) = serve(move |_, from| rest(&body, from.unwrap()));
    get(&quick(&base), &s, &dir).await.0.unwrap();
    assert_eq!(*log.lock().unwrap(), [Some(120_000)]);
    // A part that is whole already needs no request at all.
    fs::rename(dir.join(&s.rel), &part).unwrap();
    get(&quick(&base), &s, &dir).await.0.unwrap();
    assert_eq!(log.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn l3_a_host_without_range_starts_over() {
    let (d, dir) = (data(200_000), root("l3"));
    let s = spec(&d);
    let body = d.clone();
    let (base, _) = serve(move |n, _| if n == 0 { cut(whole(&body), 90_000) } else { whole(&body) });
    get(&quick(&base), &s, &dir).await.0.unwrap();
    assert_eq!(fs::read(dir.join(&s.rel)).unwrap(), d);
}

#[tokio::test]
async fn l4_a_wrong_byte_installs_nothing() {
    let (d, dir) = (data(200_000), root("l4"));
    let s = spec(&d);
    let mut bad = d.clone();
    bad[150_000] ^= 1;
    let (base, log) = serve(move |n, _| if n == 0 { whole(&bad) } else { whole(&d) });
    let f = quick(&base);
    assert!(matches!(get(&f, &s, &dir).await.0, Err(FetchError::Wrong)));
    assert!(nothing_there(&dir, &s));
    assert_eq!(log.lock().unwrap().len(), 1, "a fresh wrong file isn't fetched again");
    // The host is right again: the same press works.
    get(&f, &s, &dir).await.0.unwrap();
}

#[tokio::test]
async fn l5_a_file_that_changed_in_between_is_fetched_once_more() {
    let (d, dir) = (data(200_000), root("l5"));
    let s = spec(&d);
    let old = vec![7u8; 200_000];
    let body = d.clone();
    let (base, log) = serve(move |n, from| match n {
        0 => cut(whole(&old), 90_000),
        1 => rest(&body, from.unwrap()),
        _ => whole(&body),
    });
    get(&quick(&base), &s, &dir).await.0.unwrap();
    assert_eq!(fs::read(dir.join(&s.rel)).unwrap(), d);
    assert_eq!(*log.lock().unwrap(), [None, Some(90_000), None]);
    // Another size on the host now, or a shorter file: also from zero, once.
    for answer in ["206 Partial Content", "416 Range Not Satisfiable"] {
        let dir = root("l5b");
        let body = d.clone();
        let (base, log) = serve(move |n, _| match n {
            0 => cut(whole(&body), 90_000),
            1 => Reply { status: answer, headers: vec!["Content-Range: bytes 0-9/10".into(), "Content-Length: 0".into()], body: vec![] },
            _ => whole(&body),
        });
        get(&quick(&base), &s, &dir).await.0.unwrap();
        assert_eq!(*log.lock().unwrap(), [None, Some(90_000), None], "{answer}");
    }
}

#[tokio::test]
async fn l6_never_more_than_the_pinned_size() {
    let (d, dir) = (data(100_000), root("l6"));
    let s = spec(&d);
    let long = data(5_000_000);
    let body = long.clone();
    let (base, _) = serve(move |_, _| whole(&body));
    let (r, steps) = get(&quick(&base), &s, &dir).await;
    assert!(matches!(r, Err(FetchError::Wrong)));
    assert!(steps.iter().flatten().all(|n| *n == 0), "a wrong length is refused before the body");
    // No length given: it stops at the size.
    let (base, _) = serve(move |_, _| Reply { status: "200 OK", headers: vec!["X-A: b".into()], body: long.clone() });
    let (r, steps) = get(&quick(&base), &s, &dir).await;
    assert!(matches!(r, Err(FetchError::Wrong)));
    assert!(steps.iter().flatten().all(|n| *n <= 100_000));
    assert!(nothing_there(&dir, &s));
}

#[tokio::test]
async fn l7_a_full_drive_ends_it() {
    let (d, dir) = (data(200_000), root("l7"));
    let s = spec(&d);
    let (base, log) = serve(move |_, _| whole(&d));
    let mut f = quick(&base);
    f.room = 50_000;
    let r = get(&f, &s, &dir).await.0;
    assert!(matches!(r, Err(FetchError::Disk(e)) if e.kind() == io::ErrorKind::StorageFull));
    assert!(!dir.join(&s.rel).exists());
    assert_eq!(log.lock().unwrap().len(), 1, "no second try");
}

#[tokio::test]
async fn l8_offline_gives_up_after_five_tries() {
    let dir = root("l8");
    // Nobody listens on port 1. A free one from the system could go to another test meanwhile.
    let port = 1;
    let (r, steps) = get(&quick(&format!("http://127.0.0.1:{port}")), &spec(&data(10)), &dir).await;
    assert!(matches!(r, Err(FetchError::Offline)));
    assert_eq!(steps, [None; 4], "four waits between five tries");
    assert!(WAITS.windows(2).all(|w| w[0] < w[1]));
}

#[tokio::test]
async fn l9_not_found_ends_it_and_a_broken_host_gets_time() {
    let (d, dir) = (data(1_000), root("l9"));
    let s = spec(&d);
    let (base, log) = serve(|_, _| status("404 Not Found"));
    assert!(matches!(get(&quick(&base), &s, &dir).await.0, Err(FetchError::Gone(404))));
    assert_eq!(log.lock().unwrap().len(), 1);
    let (base, log) = serve(move |n, _| if n < 3 { status("500 Internal Server Error") } else { whole(&d) });
    get(&quick(&base), &s, &dir).await.0.unwrap();
    assert_eq!(log.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn l10_stop_works_while_nothing_comes() {
    let dir = root("l10");
    let s = spec(&data(100_000));
    // The body never ends: the connection stays open.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        request(&stream);
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100000\r\n\r\nabc");
        std::thread::sleep(Duration::from_secs(20));
    });
    let (tx, stop) = watch::channel(false);
    let f = quick(&base);
    let began = std::time::Instant::now();
    let (r, ()) = tokio::join!(f.file(&s, &dir, &stop, |_| {}), async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        tx.send(true).unwrap();
    });
    assert!(matches!(r, Err(FetchError::Cancelled)));
    assert!(began.elapsed() < Duration::from_millis(1_200));
}

#[tokio::test]
async fn l13_only_https_or_the_mock_on_this_computer() {
    for bad in ["", " ", "http://models.example", "ftp://models.example", "https://models.example/a?b=1", "models.example"] {
        assert!(Fetcher::new(bad, false).is_none(), "{bad}");
    }
    assert_eq!(Fetcher::new("https://models.example/captions/", false).unwrap().base, "https://models.example/captions");
    for bad in ["https://models.example", "http://localhost:1", "http://127.0.0.1:80@evil.example", "http://10.0.0.1:80"] {
        assert!(Fetcher::new(bad, true).is_none(), "{bad}");
    }
    // A redirect off this computer isn't followed; the real client refuses plain http.
    let (target, seen) = serve(|_, _| status("200 OK"));
    let target = target.replace("127.0.0.1", "localhost");
    let (base, _) = serve(move |_, _| to(&format!("{target}/x")));
    let r = get(&quick(&base), &spec(&data(10)), &root("l13")).await.0;
    assert!(matches!(r, Err(FetchError::Gone(302))));
    assert!(seen.lock().unwrap().is_empty());
    let real = Fetcher::new("https://models.example", false).unwrap();
    assert!(real.client.get("http://127.0.0.1:9/x").send().await.unwrap_err().is_builder());
}

/// R1 the release's address sends on to a file server; a cut download asks the release again and
/// goes on there where it stopped.
#[tokio::test]
async fn r1_a_redirect_is_followed_and_resumed() {
    let (d, dir) = (data(300_000), root("r1"));
    let s = spec(&d);
    let body = d.clone();
    let (files, at_files) = serve(move |n, from| if n == 0 { cut(whole(&body), 100_000) } else { rest(&body, from.unwrap()) });
    // Another address every time, as with GitHub's short-lived ones.
    let (base, at_host) = serve(move |n, _| to(&format!("{files}/short-lived?sig={n}")));
    get(&quick(&base), &s, &dir).await.0.unwrap();
    assert_eq!(fs::read(dir.join(&s.rel)).unwrap(), d);
    assert_eq!(*at_files.lock().unwrap(), [None, Some(100_000)]);
    assert_eq!(at_host.lock().unwrap().len(), 2);
}

/// R2 the fixed list: only https, only the host itself and GitHub's file servers.
#[test]
fn r2_where_a_redirect_may_go() {
    let url = |s: &str| url::Url::parse(s).unwrap();
    let base = url("https://github.com/cyex-app/x/releases/download/v1");
    for ok in [
        "https://release-assets.githubusercontent.com/a?sig=b",
        "https://objects.githubusercontent.com/a?X-Amz-Signature=b",
        "https://github.com/cyex-app/y/releases/download/v1/a",
    ] {
        assert!(follow(&base, &url(ok), false), "{ok}");
    }
    for bad in [
        "http://release-assets.githubusercontent.com/a",
        "http://github.com/a",
        "https://github.com.evil.example/a",
        "https://evil.example/release-assets.githubusercontent.com",
        "https://raw.githubusercontent.com/a",
        "https://x.release-assets.githubusercontent.com/a",
        "https://release-assets.githubusercontent.com:8443/a",
        "https://a:b@github.com/a",
        "https://127.0.0.1/a",
        "http://127.0.0.1:80/a",
    ] {
        assert!(!follow(&base, &url(bad), false), "{bad}");
    }
    assert!(follow(&base, &url("http://127.0.0.1:81/a"), true));
    assert!(!follow(&base, &url("https://github.com/a"), true));
}

/// R3 a circle ends.
#[tokio::test]
async fn r3_redirects_end() {
    let (base, log) = serve(|n, from| {
        assert!(from.is_none() && n < 20);
        to(&format!("/{n}"))
    });
    let r = get(&quick(&base), &spec(&data(10)), &root("r3")).await.0;
    assert!(matches!(r, Err(FetchError::Gone(302))), "{r:?}");
    assert_eq!(log.lock().unwrap().len(), 1 + MAX_HOPS);
}
