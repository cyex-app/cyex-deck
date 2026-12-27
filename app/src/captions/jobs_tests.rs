//! L7, L8, L12 and M8 of `docs/captions/pass7-download-test-plan.md`: more than one file.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;

use sha2::{Digest, Sha256};

use super::*;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cyex-jobs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A host with `files`; returns its address and the paths asked for.
fn host_of(files: Vec<(FileSpec, Vec<u8>)>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = log.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
            let Some(first) = lines.next() else { continue };
            let _ = lines.find(String::is_empty);
            let name = first.split(' ').nth(1).unwrap().trim_start_matches('/').to_owned();
            let body = files.iter().find(|(f, _)| f.sha256 == name).map(|(_, b)| b.clone());
            seen.lock().unwrap().push(name);
            let (status, body) = body.map_or(("404 Not Found", vec![]), |b| ("200 OK", b));
            let _ = stream.write_all(format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    (base, log)
}

fn file(rel: &str, fill: u8, len: usize) -> (FileSpec, Vec<u8>) {
    let body = vec![fill; len];
    let hash: String = Sha256::digest(&body).iter().map(|b| format!("{b:02x}")).collect();
    (FileSpec { rel: rel.into(), size: len as u64, sha256: hash.leak() }, body)
}

/// Two downloads that share files, one after the other as the queue runs them.
#[tokio::test]
async fn l12_shared_files_are_fetched_once() {
    let d = dir("l12");
    let (a, b, c) = (file("rt/a.dll", 1, 5_000), file("m/b.bin", 2, 70_000), file("m/c.bin", 3, 90_000));
    let (base, log) = host_of(vec![a.clone(), b.clone(), c.clone()]);
    let f = Fetcher::new(&base, true).unwrap();
    let (_tx, stop) = watch::channel(false);
    let mut last = 0;
    all(&f, &d, &[a.0.clone(), b.0.clone()], &stop, |_, done| {
        assert!(done >= last, "progress only goes up");
        last = done;
    })
    .await
    .unwrap();
    assert_eq!(last, 75_000);
    all(&f, &d, &[a.0.clone(), c.0.clone()], &stop, |_, done| last = done).await.unwrap();
    assert_eq!(last, 95_000);
    assert_eq!(*log.lock().unwrap(), [a.0.sha256, b.0.sha256, c.0.sha256]);
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_missing_file_ends_the_download() {
    let d = dir("gone");
    let (a, b) = (file("a", 1, 10), file("b", 2, 10));
    let (base, log) = host_of(vec![a.clone()]);
    let f = Fetcher::new(&base, true).unwrap();
    let (_tx, stop) = watch::channel(false);
    let r = all(&f, &d, &[a.0, b.0], &stop, |_, _| {}).await;
    assert_eq!(r, Err(Some(Problem::Gone)));
    assert_eq!(log.lock().unwrap().len(), 2);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn l7_room_is_checked_with_what_is_already_here() {
    let d = dir("l7");
    let (a, b) = (file("a", 1, 1_000).0, file("m/b", 2, 5_000).0);
    assert_eq!(left(&d, &[a.clone(), b.clone()]), 6_000);
    std::fs::create_dir_all(d.join("m")).unwrap();
    std::fs::write(d.join("m/b.part"), vec![0; 4_000]).unwrap();
    assert_eq!(left(&d, &[a, b]), 2_000);
    assert_eq!(too_little(2_000, Some(SPARE + 1_999)), Some(Problem::Space { need: SPARE + 2_000, free: SPARE + 1_999 }));
    assert_eq!(too_little(2_000, Some(SPARE + 2_000)), None);
    assert_eq!(too_little(2_000, None), None, "a system that doesn't say isn't in the way");
    let _ = std::fs::remove_dir_all(&d);
}

/// M8 with an empty address there is no host. When one is set, it must be https.
#[test]
fn m8_the_address() {
    if HOST.is_empty() {
        assert!(host().is_none());
    } else {
        assert!(Fetcher::new(HOST, false).is_some(), "https, without a query");
    }
    assert!(!can(&Root { path: "x".into(), own: false }));
}

/// French downloads while English is removed: the detector both use was here already and has to stay.
#[test]
fn a_download_holds_what_it_found_here_too() {
    let fr = cyex_captions::packs::by_id("tiny-fr-de").unwrap();
    let needs: Vec<String> = plan::pack_files(fr).into_iter().map(|f| f.rel).collect();
    let shared = needs.iter().find(|n| n.ends_with(cyex_captions::packs::TINY_VAD)).unwrap().clone();
    let shown = Shown { key: "test-holds".into(), spoken: "fr", accurate: false, english: false, total: 1, done: 0, state: State::Waiting };
    let files = plan::pack_files(fr).into_iter().filter(|f| f.rel != shared).collect();
    jobs().list.push(Job { shown, files, needs, stop: watch::channel(false).0 });
    let held = busy();
    jobs().list.retain(|j| j.shown.key != "test-holds");
    assert!(held.contains(&shared));
}
