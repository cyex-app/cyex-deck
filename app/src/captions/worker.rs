//! The worker side of the coordinator: one thread ("captions") that starts the recognition
//! worker process, keeps its sessions in step with the registry, passes audio on, restarts it
//! after a crash with backoff, and ends it after `IDLE` without sessions. A second thread
//! ("captions-in") reads the worker's replies and sends them to the windows.
//!
//! Neither thread exists while no tile has CC on (spec 3.7); both end with the worker.

use std::collections::{BTreeMap, VecDeque};
use std::io::{BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cyex_captions::wire::{self, FromWorker, OpenError, ToWorker, Translation};
use cyex_captions::{Generation, SessionId};

use super::registry::Shown;
use super::store::{self, Model};
use super::{Msg, Status, lock, refused, send_event, send_status};

/// Worker kept this long after the last session ends, then it exits and its memory is back.
/// A quick off and on keeps it; a cold start costs under a second (tests/captions/pass6).
pub const IDLE: Duration = Duration::from_secs(3);
/// Audio frames waiting for the worker (about 7 s of one stream). Full: new frames drop.
pub const QUEUE: usize = 48;
/// More crashes than this within `CRASH_WINDOW` and it stays down until CC is off everywhere.
const MAX_CRASHES: usize = 5;
const CRASH_WINDOW: Duration = Duration::from_secs(120);
/// So many for a worker that ended before its first word: it won't start here.
const MAX_DUDS: usize = 2;
/// V118-58 The worker or its runtime can't start on this PC; the models are fine.
const CANT_START: &str = "cantStart";

/// The Visual C++ runtime came with this copy of the app.
pub fn brings_runtime() -> bool {
    exe().is_some_and(|p| p.with_file_name(cyex_captions::VC_RUNTIME_DIR).is_dir())
}

/// The worker runs, its libraries don't load. Without our own copy of Microsoft's runtime that is what
/// is missing, and the user can install it; else the app's files are broken.
fn no_runtime(windows: bool, brought: bool) -> &'static str {
    if windows && !brought { "needsRuntime" } else { CANT_START }
}

/// After `crashes` in the window: whether it stays down, and what the tiles say then.
fn gives_up(crashes: usize, spoke: bool) -> (bool, &'static str) {
    if spoke { (crashes >= MAX_CRASHES, "failed") } else { (crashes >= MAX_DUDS, CANT_START) }
}
const TICK: Duration = Duration::from_millis(250);

pub const EXE: &str = if cfg!(windows) { "cyex-caption-worker.exe" } else { "cyex-caption-worker" };

/// The worker exe, beside the app's.
pub fn exe() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|p| p.with_file_name(EXE))
}

/// Backoff before restart number `n` (1-based): 1, 2, 4, 8 s.
pub fn backoff(n: usize) -> Duration {
    Duration::from_secs(1 << n.saturating_sub(1).min(4))
}

/// V119-05 A worker that hangs stops reading, and the write to it would wait for good: after this
/// many looks at the same write it's ended, which counts as a crash. Looks, not time: the PC may
/// have slept. A model that loads from a slow disk takes far less.
const STUCK_LOOKS: u32 = 60;
const LOOK: Duration = Duration::from_secs(1);

type Shared = Arc<Mutex<Child>>;

fn own(child: &Shared) -> MutexGuard<'_, Child> {
    child.lock().unwrap_or_else(|p| p.into_inner())
}

/// V119-05 Ends `child` once one write (`writes` is odd during it) took `looks` looks. Ends itself
/// with the worker's `Running`.
fn guard(child: &Shared, writes: &Arc<AtomicU64>, look: Duration, looks: u32) -> std::io::Result<()> {
    let (child, writes) = (Arc::downgrade(child), Arc::clone(writes));
    let run = move || {
        let (mut last, mut same) = (0, 0);
        loop {
            std::thread::sleep(look);
            let Some(child) = child.upgrade() else { return };
            let now = writes.load(Ordering::Relaxed);
            same = if now % 2 == 1 && now == last { same + 1 } else { 0 };
            last = now;
            if same >= looks {
                let _ = own(&child).kill();
                return;
            }
        }
    };
    std::thread::Builder::new().name("captions-guard".into()).spawn(run).map(|_| ())
}

struct Running {
    child: Shared,
    /// V119-05 Counted up before and after every write.
    writes: Arc<AtomicU64>,
    stdin: BufWriter<ChildStdin>,
    /// Sessions the worker has open: the pack it was opened with, and whether translated.
    open: BTreeMap<u32, (&'static str, bool, bool)>,
    broken: bool,
}

impl Running {
    fn write(&mut self, m: &ToWorker, buf: &mut Vec<u8>) {
        if self.broken {
            return;
        }
        buf.clear();
        if m.encode(buf).is_err() {
            self.broken = true;
            return;
        }
        self.writes.fetch_add(1, Ordering::Relaxed);
        self.broken = self.stdin.write_all(buf).is_err();
        self.writes.fetch_add(1, Ordering::Relaxed);
    }

    fn flush(&mut self) {
        if self.broken {
            return;
        }
        self.writes.fetch_add(1, Ordering::Relaxed);
        self.broken = self.stdin.flush().is_err();
        self.writes.fetch_add(1, Ordering::Relaxed);
    }

    fn end(self) {
        // Closing stdin makes it exit at once; kill in case it hangs.
        drop(self.stdin);
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if matches!(own(&self.child).try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let mut child = own(&self.child);
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn spawn(tx: &SyncSender<Msg>) -> Option<Running> {
    let (exe, assets) = (exe()?, store::root()?.path);
    let mut cmd = Command::new(exe);
    crate::sys::arenas::leave_alone(&mut cmd);
    cmd.arg("--assets").arg(assets).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().ok()?;
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    let epoch = {
        let mut s = lock();
        s.worker_pid = Some(child.id());
        s.epoch += 1;
        s.spoke = false;
        s.epoch
    };
    let wake = tx.clone();
    let reader = std::thread::Builder::new().name("captions-in".into()).spawn(move || read(stdout, &wake, epoch));
    if reader.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let (child, writes) = (Arc::new(Mutex::new(child)), Arc::default());
    // Without the guard the worker still works, as before.
    let _ = guard(&child, &writes, LOOK, STUCK_LOOKS);
    Some(Running { child, writes, stdin: BufWriter::new(stdin), open: BTreeMap::new(), broken: false })
}

/// Replies from the worker, until its stdout ends. Never blocks on the manager. Anything
/// still coming from a worker that has been replaced (`epoch`) is dropped.
fn read(stdout: ChildStdout, wake: &SyncSender<Msg>, epoch: u32) {
    let mut r = BufReader::new(stdout);
    let mut buf = Vec::new();
    let mut ours = false;
    while let Ok(true) = wire::read_frame(&mut r, &mut buf) {
        let m = FromWorker::decode(&buf);
        if lock().epoch != epoch {
            break;
        }
        if !ours {
            ours = m.as_ref().is_ok_and(FromWorker::is_ours);
            if !ours {
                super::foreign();
                break;
            }
            lock().spoke = true;
        }
        let Ok(m) = m else { break };
        match m {
            FromWorker::Ready { .. } => {}
            FromWorker::Opened { session, result } => {
                let id = session.0 as u32;
                let of = |e: &super::registry::Entry<_>| (e.spoken, e.pack, e.english && !e.translate);
                let (spoken, pack, missing) = lock().reg.get(id).map_or(("", "", false), of);
                let status = match result {
                    Ok(()) => Status::listening(spoken, missing),
                    Err(OpenError::NoModel) => Status::Unavailable { reason: "noModel" },
                    Err(OpenError::Failed) => Status::Unavailable { reason: "failed" },
                    Err(OpenError::Runtime) => Status::Unavailable { reason: no_runtime(cfg!(windows), brings_runtime()) },
                    // More languages at once than the worker loads: this one can't run now.
                    Err(OpenError::TooMany) => Status::Unavailable { reason: "unsupportedLanguage" },
                };
                if result.is_err()
                    && let Some(e) = lock().reg.get_mut(id)
                {
                    e.failed = true;
                }
                if result == Err(OpenError::NoModel) {
                    refused(id, Model::by_id(pack), status);
                } else {
                    send_status(id, &status);
                }
            }
            FromWorker::Event(event) => send_event(Shown { event, english: false }),
            FromWorker::Translated(event) => send_event(Shown { event, english: true }),
            FromWorker::Translation { session, state } => {
                let id = session.0 as u32;
                let spoken = lock().reg.get(id).map_or("", |e| e.spoken);
                let status = Status::translating(spoken, state);
                if state == Translation::Failed {
                    let model = cyex_translate::into_english(spoken).map(Model::Translation);
                    refused(id, model, status);
                } else {
                    send_status(id, &status);
                }
            }
        }
    }
    // Ended or garbage: the manager checks the process right away.
    let _ = wake.try_send(Msg::Wake);
}

/// The manager thread. Returns when the worker has been idle for `IDLE`.
pub fn manage(rx: &Receiver<Msg>, tx: &SyncSender<Msg>) {
    let mut run: Option<Running> = None;
    let mut crashes: VecDeque<Instant> = VecDeque::new();
    let mut next_start: Option<Instant> = None;
    let mut idle_since: Option<Instant> = None;
    let mut buf = Vec::with_capacity(8 * 1024);
    loop {
        let msg = match rx.recv_timeout(TICK) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let now = Instant::now();

        // A worker that exited or stopped reading counts as a crash.
        if let Some(r) = run.as_mut()
            && (r.broken || !matches!(own(&r.child).try_wait(), Ok(None)))
        {
            let r = run.take().expect("checked");
            let mut sessions: Vec<u32> = r.open.keys().copied().collect();
            r.end();
            lock().worker_pid = None;
            crashes.push_back(now);
            while crashes.front().is_some_and(|t| now.duration_since(*t) > CRASH_WINDOW) {
                crashes.pop_front();
            }
            let (given_up, reason);
            {
                let mut s = lock();
                (given_up, reason) = gives_up(crashes.len(), s.spoke);
                s.epoch += 1;
                s.restarts += 1;
                s.given_up = given_up;
                for id in s.reg.ids() {
                    if let Some(e) = s.reg.get_mut(id) {
                        e.restarted();
                    }
                }
                if given_up {
                    // One that was just switched on isn't open yet: it hears it too.
                    sessions = s.reg.wanted().into_iter().map(|w| w.id).collect();
                    for id in s.reg.ids() {
                        if let Some(e) = s.reg.get_mut(id) {
                            e.failed = true;
                        }
                    }
                }
            }
            let status = if given_up { Status::Unavailable { reason } } else { Status::Starting };
            for id in sessions {
                send_status(id, &status);
            }
            next_start = Some(now + backoff(crashes.len()));
        }

        let wanted = {
            let mut s = lock();
            let wanted = s.reg.wanted();
            if s.reg.is_empty() {
                // Nothing on: a later CC gets fresh tries.
                s.given_up = false;
                crashes.clear();
                next_start = None;
                let since = *idle_since.get_or_insert(now);
                if now.duration_since(since) >= IDLE {
                    // Under the lock: an open that comes next starts a new manager.
                    s.manager = None;
                    s.worker_pid = None;
                    drop(s);
                    if let Some(r) = run.take() {
                        r.end();
                    }
                    return;
                }
            } else {
                idle_since = None;
            }
            wanted
        };

        if run.is_none() && !wanted.is_empty() && next_start.is_none_or(|t| now >= t) {
            run = spawn(tx);
            if run.is_none() {
                // No exe, or something keeps it from starting: say so instead of retrying forever.
                let ids: Vec<u32> = wanted.iter().map(|w| w.id).collect();
                {
                    let mut s = lock();
                    for id in &ids {
                        if let Some(e) = s.reg.get_mut(*id) {
                            e.failed = true;
                        }
                    }
                }
                for id in ids {
                    send_status(id, &Status::Unavailable { reason: CANT_START });
                }
                continue;
            }
        }

        let Some(r) = run.as_mut() else { continue };
        // Keep the worker's sessions in step with the registry.
        // A session the worker doesn't have, or one moved to another pack (tier change) or with
        // its translation there or gone: the worker opens it that way (and drops what nothing
        // uses any more).
        for w in &wanted {
            let previous = r.open.get(&w.id).copied();
            let opening = previous.map(|(pack, translate, _)| (pack, translate)) != Some((w.pack, w.translate));
            if opening {
                let open = ToWorker::Open {
                    session: SessionId(u64::from(w.id)),
                    generation: Generation(w.generation),
                    pack: w.pack.to_owned(),
                    lang: w.lang.to_owned(),
                    translate: w.translate,
                };
                r.write(&open, &mut buf);
            }
            let was_hidden = !opening && previous.is_some_and(|(_, _, hidden)| hidden);
            if w.hidden != was_hidden {
                r.write(&ToWorker::Visibility { session: SessionId(u64::from(w.id)), hidden: w.hidden }, &mut buf);
            }
            if opening || w.hidden != was_hidden {
                r.open.insert(w.id, (w.pack, w.translate, w.hidden));
            }
        }
        let gone: Vec<u32> = r.open.keys().filter(|id| !wanted.iter().any(|w| w.id == **id)).copied().collect();
        for id in gone {
            r.write(&ToWorker::Close { session: SessionId(u64::from(id)) }, &mut buf);
            r.open.remove(&id);
        }
        let sound = match msg {
            Some(Msg::Audio { session, generation, media_time, pcm }) => {
                Some((session, ToWorker::Audio { session: SessionId(u64::from(session)), generation: Generation(generation), media_time, samples: pcm }))
            }
            Some(Msg::Aac { session, generation, media_time, adts }) => {
                Some((session, ToWorker::Aac { session: SessionId(u64::from(session)), generation: Generation(generation), media_time, adts }))
            }
            _ => None,
        };
        if let Some((session, m)) = sound
            && r.open.contains_key(&session)
        {
            r.write(&m, &mut buf);
        }
        r.flush();
    }
    if let Some(r) = run.take() {
        r.end();
    }
}

/// Queues one frame for the worker without ever blocking the caller.
pub fn offer(tx: &SyncSender<Msg>, m: Msg) -> bool {
    match tx.try_send(m) {
        Ok(()) => true,
        Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v118_58_the_missing_runtime_is_named_only_where_it_can_be_installed() {
        assert_eq!(no_runtime(true, false), "needsRuntime");
        assert_eq!(no_runtime(true, true), "cantStart");
        assert_eq!(no_runtime(false, false), "cantStart");
    }

    #[test]
    fn v118_58_a_worker_that_never_starts_is_given_up_early_and_named() {
        assert_eq!(gives_up(1, false), (false, "cantStart"));
        assert_eq!(gives_up(2, false), (true, "cantStart"));
        // One that worked keeps its five tries.
        assert_eq!(gives_up(4, true), (false, "failed"));
        assert_eq!(gives_up(5, true), (true, "failed"));
    }

    // I7 a full queue drops instead of blocking, and its size bounds the memory.
    #[test]
    fn a_full_queue_drops_without_blocking() {
        let (tx, rx) = std::sync::mpsc::sync_channel(QUEUE);
        let frame = || Msg::Audio { session: 1, generation: 1, media_time: 0.0, pcm: vec![0; 2_400] };
        for _ in 0..QUEUE {
            assert!(offer(&tx, frame()));
        }
        let t = Instant::now();
        assert!(!offer(&tx, frame()), "full: dropped");
        assert!(t.elapsed() < Duration::from_millis(50), "never waits");
        // 48 frames of 150 ms PCM16: well under 1 MB waiting at most.
        const { assert!(QUEUE * 2_400 * 2 < 1 << 20) };
        drop(rx);
        assert!(!offer(&tx, frame()), "manager gone: dropped");
    }

    /// A process that never reads its stdin, like a hung worker.
    fn deaf() -> Running {
        let mut cmd = if cfg!(windows) { Command::new("ping") } else { Command::new("sleep") };
        if cfg!(windows) { cmd.args(["-n", "60", "127.0.0.1"]) } else { cmd.arg("60") };
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("starts");
        let stdin = BufWriter::new(child.stdin.take().expect("piped"));
        Running { child: Arc::new(Mutex::new(child)), writes: Arc::default(), stdin, open: BTreeMap::new(), broken: false }
    }

    #[test]
    fn v119_05_a_worker_that_stops_reading_is_ended() {
        let mut r = deaf();
        guard(&r.child, &r.writes, Duration::from_millis(20), 10).expect("starts");
        let sound = ToWorker::Audio { session: SessionId(1), generation: Generation(1), media_time: 0.0, samples: vec![0; 2_400] };
        let (t, mut buf) = (Instant::now(), Vec::new());
        // The pipe takes the first ones; then a write waits until the guard ends the process.
        while !r.broken && t.elapsed() < Duration::from_secs(20) {
            r.write(&sound, &mut buf);
        }
        assert!(r.broken, "the write came back with an error");
        assert!(t.elapsed() < Duration::from_secs(20), "and in time");
        r.end();
    }

    #[test]
    fn v119_05_a_worker_with_nothing_to_read_stays() {
        let r = deaf();
        guard(&r.child, &r.writes, Duration::from_millis(5), 3).expect("starts");
        std::thread::sleep(Duration::from_millis(300));
        assert!(matches!(own(&r.child).try_wait(), Ok(None)), "still runs");
        let _ = own(&r.child).kill();
        r.end();
    }

    #[test]
    fn backoff_doubles_and_caps() {
        let s: Vec<u64> = (1..=7).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(s, vec![1, 2, 4, 8, 16, 16, 16]);
    }
}
