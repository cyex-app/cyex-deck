//! V116-10 (from V108-N26) The worker thread: owns the pipe, follows the plan. Each read or
//! write runs on its own pipe thread and gets 5 s, so a Discord that stops answering can't
//! hang the worker; a timeout counts as a lost pipe.

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use super::activity::{Style, activity as build_activity, handshake, set_activity};
use super::decide::Shown;
use super::frame;
use super::plan::{Plan, Step};
use super::status::{self, DiscordStatus};
use super::transport::{Endpoints, Stream};

/// How long Discord gets for one read or write before the pipe counts as lost.
const ANSWER: Duration = Duration::from_secs(5);
/// What was shown and cleared for less than this keeps its start time when it comes back.
const KEEP_START: Duration = Duration::from_secs(5 * 60);

/// What the app tells the worker.
pub enum Msg {
    Show(Option<Shown>),
    /// Sharing is on (keep checking the link) or off.
    Probe(bool),
}

// ---- the pipe, on its own thread ----

/// Pipe threads inside a read or write right now, one count per worker. One left behind by a
/// Discord that stopped answering holds it up; no new pipe is opened until it ends, so at most
/// one waits.
type Busy = Arc<AtomicUsize>;

enum Op {
    Write(Vec<u8>),
    Read,
}

type Done = io::Result<Option<(u32, Vec<u8>)>>;

/// Runs one read or write at a time on its thread and waits `timeout` for each. Dropping this
/// ends the thread and closes the pipe, which clears the activity.
pub struct Pipe {
    ops: Sender<Op>,
    done: Receiver<Done>,
    timeout: Duration,
    broken: bool,
}

impl Pipe {
    pub fn spawn<T: Read + Write + Send + 'static>(
        mut t: T,
        timeout: Duration,
        busy: Busy,
    ) -> io::Result<Self> {
        let (ops, op_rx) = mpsc::channel::<Op>();
        let (done_tx, done) = mpsc::channel::<Done>();
        std::thread::Builder::new()
            .name("discord-pipe".into())
            .spawn(move || {
                for op in op_rx {
                    busy.fetch_add(1, Ordering::SeqCst);
                    let r = match op {
                        Op::Write(bytes) => t.write_all(&bytes).and_then(|()| t.flush()).map(|()| None),
                        Op::Read => frame::read_frame(&mut t).map(Some),
                    };
                    busy.fetch_sub(1, Ordering::SeqCst);
                    if done_tx.send(r).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            ops,
            done,
            timeout,
            broken: false,
        })
    }

    /// After any failure (a timeout above all, whose answer may still come) the pipe is done.
    fn run(&mut self, op: Op) -> Done {
        if self.broken {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let r = match self.ops.send(op) {
            Err(_) => Err(io::ErrorKind::BrokenPipe.into()),
            Ok(()) => match self.done.recv_timeout(self.timeout) {
                Ok(r) => r,
                Err(RecvTimeoutError::Timeout) => {
                    Err(io::Error::new(io::ErrorKind::TimedOut, "Discord didn't answer"))
                }
                Err(RecvTimeoutError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
            },
        };
        self.broken |= r.is_err();
        r
    }

    fn write(&mut self, bytes: Vec<u8>) -> io::Result<()> {
        self.run(Op::Write(bytes)).map(|_| ())
    }

    fn read(&mut self) -> io::Result<(u32, Vec<u8>)> {
        self.run(Op::Read)?.ok_or_else(|| io::Error::other("no frame"))
    }
}

// ---- protocol ----

/// Discord's answer to a SET_ACTIVITY.
#[derive(Debug, PartialEq, Eq)]
enum Reply {
    Accepted,
    /// An error event, e.g. a field it doesn't know.
    Rejected,
}

fn json(body: &[u8]) -> Value {
    serde_json::from_slice(body).unwrap_or(Value::Null)
}

/// Handshake, then waits for READY. Anything but READY (a close frame, an error) fails.
fn hello(p: &mut Pipe, client_id: &str) -> io::Result<()> {
    p.write(frame::encode(frame::HANDSHAKE, &handshake(client_id)))?;
    loop {
        let (op, body) = p.read()?;
        match op {
            frame::FRAME if json(&body)["evt"] == "READY" => return Ok(()),
            frame::FRAME | frame::PONG => {}
            frame::PING => p.write(frame::encode(frame::PONG, &body))?,
            _ => return Err(io::Error::other("Discord refused")),
        }
    }
}

/// Sends one activity (or none) and reads until its answer, answering pings on the way.
fn send(p: &mut Pipe, pid: u32, nonce: &str, act: Option<Value>) -> io::Result<Reply> {
    p.write(frame::encode(frame::FRAME, &set_activity(pid, nonce, act)))?;
    loop {
        let (op, body) = p.read()?;
        match op {
            frame::PING => p.write(frame::encode(frame::PONG, &body))?,
            frame::FRAME => {
                let v = json(&body);
                if v["nonce"] == nonce {
                    return Ok(if v["evt"] == "ERROR" {
                        Reply::Rejected
                    } else {
                        Reply::Accepted
                    });
                }
            }
            frame::CLOSE => return Err(io::Error::other("Discord closed")),
            _ => {}
        }
    }
}

// ---- the worker ----

struct Conn {
    pipe: Pipe,
    style: Style,
    nonce: u64,
}

fn connect(ends: &dyn Endpoints, client_id: &str, timeout: Duration, busy: &Busy) -> Option<Conn> {
    if busy.load(Ordering::SeqCst) > 0 {
        return None;
    }
    for path in ends.paths() {
        let Ok(stream) = ends.open(&path) else { continue };
        let Ok(mut pipe) = Pipe::spawn::<Box<dyn Stream>>(stream, timeout, Arc::clone(busy)) else {
            continue;
        };
        if hello(&mut pipe, client_id).is_ok() {
            return Some(Conn {
                pipe,
                style: Style::Watching,
                nonce: 0,
            });
        }
    }
    None
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Sends the activity, or clears it for `None`. A rejected activity is tried again in the next
/// plainer style, which stays for this pipe.
fn deliver(c: &mut Conn, s: Option<&Shown>, since_ms: u64) -> io::Result<()> {
    loop {
        c.nonce += 1;
        let nonce = format!("cyex-{}", c.nonce);
        let act = s.map(|s| build_activity(s, since_ms, c.style));
        match send(&mut c.pipe, std::process::id(), &nonce, act)? {
            Reply::Accepted => return Ok(()),
            Reply::Rejected if s.is_some() => match c.style.fallback() {
                Some(next) => c.style = next,
                None => return Ok(()),
            },
            // A rejected clear: nothing more to try for this one.
            Reply::Rejected => return Ok(()),
        }
    }
}

/// The start time is when this was first wanted, not when Discord got it. A short clear (a
/// reload, a moment off air) keeps it. The generic line keeps its own across channel switches,
/// so a switch can't be read off it.
#[derive(Default)]
struct Start {
    key: Option<String>,
    at_ms: u64,
    cleared: Option<Instant>,
}

fn key_of(s: &Shown) -> String {
    match s {
        Shown::Generic => String::new(),
        Shown::Channel(c) => format!("c:{}", c.id),
    }
}

impl Start {
    fn note(&mut self, s: Option<&Shown>, now: Instant, ms: u64) {
        match s {
            None => {
                self.cleared.get_or_insert(now);
            }
            Some(s) => {
                let key = key_of(s);
                let long_gone = self
                    .cleared
                    .is_some_and(|t| now.saturating_duration_since(t) > KEEP_START);
                if long_gone || self.key.as_deref() != Some(&key) {
                    self.at_ms = ms;
                    self.key = Some(key);
                }
                self.cleared = None;
            }
        }
    }
}

/// Publishes the link state, but only while sharing is on.
fn report(plan: &Plan, connected: bool) {
    if plan.probing() {
        status::set(DiscordStatus::of_connect(connected));
    }
}

pub fn run(rx: &Receiver<Msg>, client_id: &str, ends: &dyn Endpoints) {
    run_with(rx, client_id, ends, ANSWER);
}

fn run_with(rx: &Receiver<Msg>, client_id: &str, ends: &dyn Endpoints, timeout: Duration) {
    let mut plan = Plan::default();
    let mut conn: Option<Conn> = None;
    let mut start = Start::default();
    let busy = Busy::default();
    loop {
        let now = Instant::now();
        let wait: Option<Duration> = match plan.step(now) {
            Step::Idle => None,
            Step::Wait(d) => Some(d),
            Step::Connect => {
                match connect(ends, client_id, timeout, &busy) {
                    Some(c) => {
                        conn = Some(c);
                        plan.connected(Instant::now());
                        report(&plan, true);
                    }
                    None => {
                        plan.connect_failed(Instant::now());
                        report(&plan, false);
                    }
                }
                continue;
            }
            Step::Disconnect => {
                conn = None;
                plan.disconnected();
                continue;
            }
            Step::Send(s) => {
                let ok = conn
                    .as_mut()
                    .is_some_and(|c| deliver(c, s.as_ref(), start.at_ms).is_ok());
                if ok {
                    plan.sent(s, Instant::now());
                } else {
                    conn = None;
                    plan.lost(Instant::now());
                    report(&plan, false);
                }
                continue;
            }
        };
        let got = match wait {
            None => rx.recv().map_err(|_| ()),
            Some(d) => match rx.recv_timeout(d) {
                Ok(m) => Ok(m),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => Err(()),
            },
        };
        let Ok(first) = got else { return };
        for m in std::iter::once(first).chain(rx.try_iter()) {
            match m {
                Msg::Show(s) => {
                    start.note(s.as_ref(), Instant::now(), now_ms());
                    plan.want(s);
                }
                Msg::Probe(on) => {
                    plan.set_probe(on);
                    if !on {
                        status::set(DiscordStatus::Off);
                    }
                }
            }
        }
    }
}

// V116-10 Linux: the same worker against a fake Discord on a real Unix socket.
#[cfg(all(test, unix))]
#[path = "unix_tests.rs"]
mod unix_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discord_activity::decide::Channel;
    use serde_json::json;
    use std::io::Cursor;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    /// A pipe whose answers are written down beforehand; reads can be made slow.
    struct Fake {
        input: Cursor<Vec<u8>>,
        output: Arc<Mutex<Vec<u8>>>,
        delay: Duration,
    }

    fn written(out: &Mutex<Vec<u8>>) -> Vec<(u32, Value)> {
        let mut c = Cursor::new(out.lock().unwrap().clone());
        let mut frames = Vec::new();
        while let Ok((op, body)) = frame::read_frame(&mut c) {
            frames.push((op, json(&body)));
        }
        frames
    }

    fn fake(frames: &[(u32, Value)]) -> (Pipe, Arc<Mutex<Vec<u8>>>) {
        slow(frames, Duration::ZERO, Duration::from_secs(5))
    }

    fn slow(frames: &[(u32, Value)], delay: Duration, timeout: Duration) -> (Pipe, Arc<Mutex<Vec<u8>>>) {
        let bytes = frames
            .iter()
            .flat_map(|(op, v)| frame::encode(*op, v.to_string().as_bytes()))
            .collect();
        let output = Arc::new(Mutex::new(Vec::new()));
        let f = Fake {
            input: Cursor::new(bytes),
            output: Arc::clone(&output),
            delay,
        };
        (Pipe::spawn(f, timeout, Busy::default()).unwrap(), output)
    }

    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            std::thread::sleep(self.delay);
            self.input.read(buf)
        }
    }

    impl Write for Fake {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.output.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn conn(pipe: Pipe) -> Conn {
        Conn {
            pipe,
            style: Style::Watching,
            nonce: 0,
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

    #[test]
    fn handshake_waits_for_ready() {
        let (mut p, out) = fake(&[
            (frame::PING, json!({})),
            (frame::FRAME, json!({ "cmd": "DISPATCH", "evt": "READY" })),
        ]);
        hello(&mut p, "42").unwrap();
        let w = written(&out);
        assert_eq!(w[0], (frame::HANDSHAKE, json!({ "v": 1, "client_id": "42" })));
        assert_eq!(w[1].0, frame::PONG);
    }

    #[test]
    fn handshake_fails_on_close() {
        let (mut p, _) = fake(&[(frame::CLOSE, json!({ "code": 4000 }))]);
        assert!(hello(&mut p, "42").is_err());
        assert!(hello(&mut fake(&[]).0, "42").is_err());
    }

    #[test]
    fn send_reads_the_matching_answer() {
        let (mut p, out) = fake(&[
            (frame::FRAME, json!({ "nonce": "other", "evt": "ERROR" })),
            (frame::PING, json!({})),
            (
                frame::FRAME,
                json!({ "cmd": "SET_ACTIVITY", "nonce": "n1", "evt": null }),
            ),
        ]);
        assert_eq!(send(&mut p, 1, "n1", None).unwrap(), Reply::Accepted);
        let w = written(&out);
        assert_eq!(w[0].1["cmd"], "SET_ACTIVITY");
        assert_eq!(w[1].0, frame::PONG);
    }

    #[test]
    fn send_sees_a_rejection_and_a_close() {
        let (mut p, _) = fake(&[(
            frame::FRAME,
            json!({ "nonce": "n1", "evt": "ERROR", "data": { "code": 4000 } }),
        )]);
        assert_eq!(send(&mut p, 1, "n1", None).unwrap(), Reply::Rejected);
        let (mut g, _) = fake(&[(frame::CLOSE, json!({}))]);
        assert!(send(&mut g, 1, "n1", None).is_err());
    }

    #[test]
    fn rejections_step_down_to_playing_and_stay() {
        let (p, out) = fake(&[
            (frame::FRAME, json!({ "nonce": "cyex-1", "evt": "ERROR" })),
            (frame::FRAME, json!({ "nonce": "cyex-2", "evt": "ERROR" })),
            (frame::FRAME, json!({ "nonce": "cyex-3", "evt": null })),
            (frame::FRAME, json!({ "nonce": "cyex-4", "evt": null })),
        ]);
        let mut c = conn(p);
        deliver(&mut c, Some(&Shown::Generic), 5).unwrap();
        assert_eq!(c.style, Style::Playing);
        let sent = written(&out);
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[0].1["args"]["activity"]["status_display_type"], 2);
        assert_eq!(sent[1].1["args"]["activity"]["type"], 3);
        assert!(sent[1].1["args"]["activity"].get("status_display_type").is_none());
        assert_eq!(sent[2].1["args"]["activity"]["type"], 0);
        assert_eq!(sent[2].1["args"]["activity"]["timestamps"]["start"], 5);
        deliver(&mut c, Some(&Shown::Generic), 5).unwrap();
        assert_eq!(written(&out)[3].1["args"]["activity"]["type"], 0);
    }

    #[test]
    fn rejected_every_way_gives_up_for_this_one() {
        let (p, out) = fake(&[
            (frame::FRAME, json!({ "nonce": "cyex-1", "evt": "ERROR" })),
            (frame::FRAME, json!({ "nonce": "cyex-2", "evt": "ERROR" })),
            (frame::FRAME, json!({ "nonce": "cyex-3", "evt": "ERROR" })),
        ]);
        let mut c = conn(p);
        deliver(&mut c, Some(&Shown::Generic), 5).unwrap();
        assert_eq!(written(&out).len(), 3);
    }

    #[test]
    fn a_clear_is_sent_once_even_when_rejected() {
        let (p, out) = fake(&[(frame::FRAME, json!({ "nonce": "cyex-1", "evt": "ERROR" }))]);
        let mut c = conn(p);
        deliver(&mut c, None, 5).unwrap();
        assert_eq!(c.style, Style::Watching);
        let sent = written(&out);
        assert_eq!(sent.len(), 1);
        assert!(sent[0].1["args"]["activity"].is_null());
    }

    #[test]
    fn a_silent_discord_times_out_and_the_pipe_stays_broken() {
        let (p, _) = slow(
            &[(frame::FRAME, json!({ "nonce": "cyex-1", "evt": null }))],
            Duration::from_millis(300),
            Duration::from_millis(30),
        );
        let mut c = conn(p);
        let e = deliver(&mut c, Some(&Shown::Generic), 5).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::TimedOut);
        std::thread::sleep(Duration::from_millis(400));
        assert!(deliver(&mut c, Some(&Shown::Generic), 5).is_err());
    }

    #[test]
    fn the_pipe_thread_ends_when_dropped() {
        let (p, out) = fake(&[]);
        assert_eq!(Arc::strong_count(&out), 2);
        drop(p);
        let t0 = Instant::now();
        while Arc::strong_count(&out) > 1 {
            assert!(t0.elapsed() < Duration::from_secs(5), "pipe thread still running");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn start_times_keep_through_short_clears_and_generic_keeps_its_own() {
        let t0 = Instant::now();
        let mut s = Start::default();
        s.note(Some(&chan("a")), t0, 100);
        s.note(None, t0 + Duration::from_secs(10), 110);
        s.note(Some(&chan("a")), t0 + Duration::from_secs(70), 170);
        assert_eq!(s.at_ms, 100);
        s.note(None, t0 + Duration::from_secs(80), 180);
        s.note(
            Some(&chan("a")),
            t0 + Duration::from_secs(80) + KEEP_START + Duration::from_secs(1),
            500,
        );
        assert_eq!(s.at_ms, 500);
        s.note(Some(&chan("b")), t0 + Duration::from_secs(900), 900);
        assert_eq!(s.at_ms, 900);
        s.note(Some(&Shown::Generic), t0 + Duration::from_secs(901), 901);
        assert_eq!(s.at_ms, 901);
        s.note(Some(&Shown::Generic), t0 + Duration::from_secs(950), 950);
        assert_eq!(s.at_ms, 901);
    }

    // ---- a fake Discord client: speaks the handshake, answers every command, records frames ----

    #[derive(Default)]
    struct ServerLog {
        frames: Vec<(u32, Value)>,
        /// Connections closed by the app (dropping the pipe).
        closed: usize,
        opened: usize,
    }

    struct ServerConn {
        log: Arc<Mutex<ServerLog>>,
        inbox: Vec<u8>,
        outbox: Cursor<Vec<u8>>,
    }

    impl Write for ServerConn {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.inbox.extend_from_slice(buf);
            let mut c = Cursor::new(std::mem::take(&mut self.inbox));
            let mut answers = Vec::new();
            loop {
                let at = c.position();
                match frame::read_frame(&mut c) {
                    Ok((op, body)) => {
                        let v = json(&body);
                        match op {
                            frame::HANDSHAKE => answers.extend(frame::encode(
                                frame::FRAME,
                                json!({ "cmd": "DISPATCH", "evt": "READY" })
                                    .to_string()
                                    .as_bytes(),
                            )),
                            frame::FRAME => answers.extend(frame::encode(
                                frame::FRAME,
                                json!({ "cmd": v["cmd"], "nonce": v["nonce"], "evt": null })
                                    .to_string()
                                    .as_bytes(),
                            )),
                            _ => {}
                        }
                        self.log.lock().unwrap().frames.push((op, v));
                    }
                    Err(_) => {
                        let rest = c.into_inner();
                        self.inbox = rest[usize::try_from(at).unwrap_or(0)..].to_vec();
                        break;
                    }
                }
            }
            let pos = self.outbox.position();
            let mut out = self.outbox.get_ref()[usize::try_from(pos).unwrap_or(0)..].to_vec();
            out.extend(answers);
            self.outbox = Cursor::new(out);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for ServerConn {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.outbox.read(buf)
        }
    }

    impl Drop for ServerConn {
        fn drop(&mut self) {
            self.log.lock().unwrap().closed += 1;
        }
    }

    struct FakeDiscord {
        log: Arc<Mutex<ServerLog>>,
        /// Discord isn't running: nothing opens.
        down: bool,
    }

    impl Endpoints for FakeDiscord {
        fn paths(&self) -> Vec<PathBuf> {
            vec![PathBuf::from("fake-0"), PathBuf::from("fake-1")]
        }
        fn open(&self, path: &Path) -> io::Result<Box<dyn Stream>> {
            if self.down || path != Path::new("fake-1") {
                return Err(io::ErrorKind::NotFound.into());
            }
            self.log.lock().unwrap().opened += 1;
            Ok(Box::new(ServerConn {
                log: Arc::clone(&self.log),
                inbox: Vec::new(),
                outbox: Cursor::new(Vec::new()),
            }))
        }
    }

    fn wait_for(log: &Mutex<ServerLog>, what: impl Fn(&ServerLog) -> bool) {
        let t0 = Instant::now();
        while !what(&log.lock().unwrap()) {
            assert!(t0.elapsed() < Duration::from_secs(5), "fake Discord never saw it");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn worker_against_a_fake_discord_shows_then_clears_by_closing() {
        let log = Arc::new(Mutex::new(ServerLog::default()));
        let ends = FakeDiscord {
            log: Arc::clone(&log),
            down: false,
        };
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || run_with(&rx, "1234567890", &ends, Duration::from_secs(2)));
        tx.send(Msg::Show(Some(chan("7")))).unwrap();
        wait_for(&log, |l| l.frames.iter().any(|(op, _)| *op == frame::FRAME));
        {
            let l = log.lock().unwrap();
            assert_eq!(l.opened, 1);
            assert_eq!(
                l.frames[0],
                (frame::HANDSHAKE, json!({ "v": 1, "client_id": "1234567890" }))
            );
            let a = &l.frames[1].1["args"]["activity"];
            assert_eq!(a["details"], "C7");
            assert_eq!(a["buttons"][0]["label"], "Get cyex deck");
        }
        // Inside the 15 s spacing a clear closes the pipe: Discord drops the activity at once.
        tx.send(Msg::Show(None)).unwrap();
        wait_for(&log, |l| l.closed == 1);
        assert_eq!(log.lock().unwrap().frames.len(), 2);
        drop(tx);
        worker.join().unwrap();
    }

    #[test]
    fn worker_with_no_discord_never_writes_and_reports_it() {
        let log = Arc::new(Mutex::new(ServerLog::default()));
        let ends = FakeDiscord {
            log: Arc::clone(&log),
            down: true,
        };
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || run_with(&rx, "1", &ends, Duration::from_secs(2)));
        tx.send(Msg::Show(Some(Shown::Generic))).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        drop(tx);
        // The sender gone ends the worker, even inside its 20 s retry wait.
        worker.join().unwrap();
        let l = log.lock().unwrap();
        assert_eq!((l.opened, l.frames.len()), (0, 0));
    }
}
