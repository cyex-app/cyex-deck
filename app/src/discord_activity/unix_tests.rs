//! V116-10 Linux: the worker against a fake Discord on a real Unix socket. Every socket lives in a
//! fresh folder standing in for `$XDG_RUNTIME_DIR`; paths outside it (`/tmp`) are never opened,
//! so a real Discord is never reached.

use std::io::{self, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::super::decide::{Channel, Shown};
use super::super::transport::{Endpoints, Stream, System, unix_paths};
use super::{Busy, Msg, Pipe, deliver, frame, hello, run_with};

/// A folder of its own, removed afterwards.
struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("cyex-dfake-{}-{tag}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The real Unix transport, with `base` as `$XDG_RUNTIME_DIR` and nothing outside it.
struct Under {
    base: PathBuf,
    opens: AtomicUsize,
}

impl Endpoints for Under {
    fn paths(&self) -> Vec<PathBuf> {
        let base = self.base.clone();
        unix_paths(|k| (k == "XDG_RUNTIME_DIR").then(|| base.clone()))
            .into_iter()
            .filter(|p| p.starts_with(&self.base))
            .collect()
    }
    fn open(&self, path: &Path) -> io::Result<Box<dyn Stream>> {
        self.opens.fetch_add(1, Ordering::SeqCst);
        System.open(path)
    }
}

#[derive(Default)]
struct Log {
    frames: Vec<(u32, Value)>,
    accepted: usize,
    /// Connections the app closed (the fake read end of file).
    eof: usize,
}

/// A fake Discord client listening on `path`: answers the handshake with READY and every
/// command with its nonce, and writes down what came in.
struct Fake {
    log: Arc<Mutex<Log>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Fake {
    fn listen(path: &Path) -> Self {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let log = Arc::new(Mutex::new(Log::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (l, s) = (Arc::clone(&log), Arc::clone(&stop));
        let thread = std::thread::spawn(move || {
            while !s.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((conn, _)) => {
                        conn.set_nonblocking(false).unwrap();
                        l.lock().unwrap().accepted += 1;
                        let l = Arc::clone(&l);
                        std::thread::spawn(move || answer(conn, &l));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        Self {
            log,
            stop,
            thread: Some(thread),
        }
    }

    fn wait(&self, what: impl Fn(&Log) -> bool) {
        let t0 = Instant::now();
        while !what(&self.log.lock().unwrap()) {
            assert!(t0.elapsed() < Duration::from_secs(5), "the fake Discord never saw it");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn answer(mut conn: UnixStream, log: &Mutex<Log>) {
    loop {
        let Ok((op, body)) = frame::read_frame(&mut conn) else {
            log.lock().unwrap().eof += 1;
            return;
        };
        let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let reply = match op {
            frame::HANDSHAKE => Some(json!({ "cmd": "DISPATCH", "evt": "READY" })),
            frame::FRAME => Some(json!({ "cmd": v["cmd"], "nonce": v["nonce"], "evt": null })),
            _ => None,
        };
        log.lock().unwrap().frames.push((op, v));
        if let Some(r) = reply {
            if conn.write_all(&frame::encode(frame::FRAME, r.to_string().as_bytes())).is_err() {
                return;
            }
        }
    }
}

fn chan(id: &str) -> Shown {
    Shown::Channel(Channel {
        id: id.into(),
        login: format!("c{id}"),
        name: format!("C{id}"),
        picture: None,
    })
}

fn worker(base: &Path) -> (mpsc::Sender<Msg>, std::thread::JoinHandle<()>, Arc<Under>) {
    let ends = Arc::new(Under {
        base: base.to_path_buf(),
        opens: AtomicUsize::new(0),
    });
    let e = Arc::clone(&ends);
    let (tx, rx) = mpsc::channel();
    let t = std::thread::spawn(move || run_with(&rx, "1234567890", &*e, Duration::from_secs(2)));
    (tx, t, ends)
}

#[test]
fn unix_socket_handshake_activity_then_close_on_clear() {
    let dir = Dir::new("plain");
    let fake = Fake::listen(&dir.0.join("discord-ipc-0"));
    let (tx, t, _) = worker(&dir.0);
    tx.send(Msg::Probe(true)).unwrap();
    tx.send(Msg::Show(Some(chan("7")))).unwrap();
    fake.wait(|l| l.frames.len() >= 2);
    {
        let l = fake.log.lock().unwrap();
        assert_eq!(l.accepted, 1);
        assert_eq!(l.frames[0], (frame::HANDSHAKE, json!({ "v": 1, "client_id": "1234567890" })));
        assert_eq!(l.frames[1].0, frame::FRAME);
        assert_eq!(l.frames[1].1["cmd"], "SET_ACTIVITY");
        assert_eq!(l.frames[1].1["args"]["activity"]["details"], "C7");
        assert_eq!(l.frames[1].1["args"]["pid"], std::process::id());
    }
    // Sharing turned off: the socket closes (Discord drops the activity at once), nothing else is sent.
    tx.send(Msg::Probe(false)).unwrap();
    tx.send(Msg::Show(None)).unwrap();
    fake.wait(|l| l.eof == 1);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(fake.log.lock().unwrap().frames.len(), 2);
    drop(tx);
    t.join().unwrap();
}

#[test]
fn unix_socket_flatpak_behind_a_stale_socket() {
    let dir = Dir::new("flatpak");
    // A socket file nobody listens on any more (Discord crashed): refused, skipped.
    drop(UnixListener::bind(dir.0.join("discord-ipc-0")).unwrap());
    assert!(dir.0.join("discord-ipc-0").exists());
    let fake = Fake::listen(&dir.0.join("app/com.discordapp.Discord/discord-ipc-0"));
    let (tx, t, _) = worker(&dir.0);
    tx.send(Msg::Show(Some(Shown::Generic))).unwrap();
    fake.wait(|l| l.frames.len() >= 2);
    assert_eq!(fake.log.lock().unwrap().accepted, 1);
    drop(tx);
    t.join().unwrap();
    fake.wait(|l| l.eof == 1);
}

#[test]
fn unix_socket_snap_folder() {
    let dir = Dir::new("snap");
    let fake = Fake::listen(&dir.0.join("snap.discord/discord-ipc-3"));
    let (tx, t, _) = worker(&dir.0);
    tx.send(Msg::Show(Some(Shown::Generic))).unwrap();
    fake.wait(|l| l.frames.len() >= 2);
    assert_eq!(fake.log.lock().unwrap().frames[1].1["cmd"], "SET_ACTIVITY");
    drop(tx);
    t.join().unwrap();
}

#[test]
fn unix_socket_discord_quits_mid_session_is_an_error_not_a_crash() {
    let dir = Dir::new("quit");
    let path = dir.0.join("discord-ipc-0");
    let listener = UnixListener::bind(&path).unwrap();
    let server = std::thread::spawn(move || {
        let (mut c, _) = listener.accept().unwrap();
        let _ = frame::read_frame(&mut c).unwrap();
        c.write_all(&frame::encode(
            frame::FRAME,
            json!({ "cmd": "DISPATCH", "evt": "READY" }).to_string().as_bytes(),
        ))
        .unwrap();
        // Discord quits: its end closes.
    });
    let mut pipe = Pipe::spawn::<Box<dyn Stream>>(System.open(&path).unwrap(), Duration::from_secs(2), Busy::default()).unwrap();
    hello(&mut pipe, "1").unwrap();
    server.join().unwrap();
    let mut c = super::Conn {
        pipe,
        style: super::Style::Watching,
        nonce: 0,
    };
    // Writes into a closed socket: EPIPE (SIGPIPE is ignored by the Rust runtime), or end of file on the read.
    assert!(deliver(&mut c, Some(&Shown::Generic), 1).is_err());
    assert!(deliver(&mut c, Some(&Shown::Generic), 1).is_err());
}

#[test]
fn unix_no_socket_one_round_then_waits() {
    let dir = Dir::new("none");
    let (tx, t, ends) = worker(&dir.0);
    tx.send(Msg::Show(Some(Shown::Generic))).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    // Ten slots in each of three folders, tried once; the next round is 20 s away.
    assert_eq!(ends.opens.load(Ordering::SeqCst), 30);
    drop(tx);
    t.join().unwrap();
}
