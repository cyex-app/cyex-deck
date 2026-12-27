//! The caption recognition worker (stage 2): one process for every caption session of the
//! app, so the model's memory goes back to the system when it exits and a crash in the
//! runtime can't take the app down (spec 6, 24; pass-1 finding: memory isn't released
//! in-process).
//!
//! The app starts it with piped stdin/stdout when the first tile turns CC on, and ends it
//! by closing stdin after the idle timeout (or kills it). Frames: `cyex_captions::wire`.
//! Nothing is loaded until the first `Open`. It never logs audio or text.

#![windows_subsystem = "windows"]

mod aac;
mod desk;
mod models;
mod resample;
mod spoken;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashSet;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

use cyex_captions::any::{self, AnyBackend};
use cyex_captions::backend::BackendError;
use cyex_captions::engine::Loader;
use cyex_captions::packs::{self, Pack};
use cyex_captions::live::LiveModel;
use cyex_captions::router::{Factory, LiveFactory, RouteError, Router};
use cyex_captions::wire::{self, FromWorker, OpenError, ToWorker, Translation};
use cyex_captions::{CaptionEvent, EngineError, Generation, SessionId};
use aac::Lanes;
use desk::Desk;
use models::Models;

/// Messages read ahead of the engine. A full queue stops the reader, so the pipe fills and
/// the app's own bounded writer starts dropping audio: memory stays bounded on both sides.
const INBOX: usize = 64;

fn main() {
    let Some(root) = assets_arg() else {
        std::process::exit(2);
    };
    let (tx, rx) = mpsc::sync_channel::<ToWorker>(INBOX);
    std::thread::Builder::new()
        .name("caption-in".into())
        .spawn(move || read_loop(&tx))
        .map_err(|_| std::process::exit(3))
        .ok();

    let (out, from_engine) = mpsc::channel::<Out>();
    let models = root.clone();
    let writer = std::thread::Builder::new()
        .name("caption-out".into())
        .spawn(move || write_loop(Desk::new(move || Models::new(models)), &from_engine));
    if writer.is_err() {
        std::process::exit(3);
    }
    let verified = Verified::default();
    let mut engine = Router::new(factory(root.clone(), verified.clone()), live_factory(root, verified));
    let mut lanes = Lanes::default();
    loop {
        let wait = if engine.session_count() > 0 { Duration::from_millis(20) } else { Duration::from_secs(1) };
        match rx.recv_timeout(wait) {
            Ok(m) => {
                handle(&mut engine, &mut lanes, m, &out);
                // Everything already queued, then one step for all of it.
                while let Ok(m) = rx.try_recv() {
                    handle(&mut engine, &mut lanes, m, &out);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            // stdin closed: the app is done with us (or gone).
            Err(RecvTimeoutError::Disconnected) => break,
        }
        // The output thread ends only when the app stopped reading.
        if !engine.step(Instant::now()).into_iter().all(|e| out.send(Out::Line(e)).is_ok()) {
            break;
        }
    }
}

/// From the engine to the output thread, in order.
enum Out {
    Opened { session: SessionId, generation: Generation, result: Result<(), OpenError>, lang: String, translate: bool },
    Line(CaptionEvent),
    Closed(SessionId),
}

/// While a line waits for its translation.
const TICK: Duration = Duration::from_millis(5);

/// Everything the app reads is written here, so a finished line never waits for the next stretch
/// of recognition. Lines for a session in English go through the desk.
fn write_loop(mut desk: Desk, from: &mpsc::Receiver<Out>) {
    let mut out = BufWriter::new(std::io::stdout().lock());
    let mut frames = Vec::with_capacity(4096);
    let mut replies = vec![FromWorker::ready()];
    loop {
        for m in &mut replies {
            if let FromWorker::Event(e) = m
                && let Cow::Owned(text) = models::sentence_case(&e.text)
            {
                e.text = text;
            }
        }
        if !replies.is_empty() && !send(&mut out, &mut frames, &replies) {
            return;
        }
        replies.clear();
        let wait = if desk.busy() { TICK } else { Duration::from_secs(1) };
        let mut next = match from.recv_timeout(wait) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        while let Some(m) = next {
            pass(&mut desk, m, &mut replies);
            next = from.try_recv().ok();
        }
        desk.step(Instant::now(), &mut replies);
    }
}

fn pass(desk: &mut Desk, m: Out, replies: &mut Vec<FromWorker>) {
    match m {
        Out::Line(e) => desk.take(e, Instant::now(), replies),
        Out::Closed(session) => desk.close(session),
        Out::Opened { session, generation, result, lang, translate } => {
            replies.push(FromWorker::Opened { session, result });
            desk.close(session);
            // English speech is English already.
            if !translate || result.is_err() || lang == "en" {
                return;
            }
            match models::from(&lang) {
                Some(from) => desk.open(session, generation, from, replies),
                None => replies.push(FromWorker::Translation { session, state: Translation::Failed }),
            }
        }
    }
}

fn assets_arg() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--assets" {
            return args.next().map(PathBuf::from);
        }
    }
    None
}

/// Engine set-up per pack (`any::config`: gated or raw, batch 1), loaded on its first session
/// after checking its files against their pinned hashes (once per pack and process).
fn factory(root: PathBuf, verified: Verified) -> Factory<AnyBackend> {
    Box::new(move |pack: &'static Pack| {
        let (root, verified) = (root.clone(), verified.clone());
        let loader: Loader<AnyBackend> = Box::new(move || -> Result<AnyBackend, BackendError> {
            check(&root, pack, &verified)?;
            any::load(&root, pack)
        });
        (any::config(pack), loader)
    })
}

/// Packs whose files were hashed in this process.
type Verified = Rc<RefCell<HashSet<&'static str>>>;

fn check(root: &Path, pack: &'static Pack, verified: &Verified) -> Result<(), BackendError> {
    if !verified.borrow().contains(pack.id) {
        packs::verify(root, pack).map_err(BackendError::Model)?;
        verified.borrow_mut().insert(pack.id);
    }
    Ok(())
}

/// V119-23 The same for packs with an engine of their own.
fn live_factory(root: PathBuf, verified: Verified) -> LiveFactory {
    Box::new(move |pack: &'static Pack| {
        let (root, verified) = (root.clone(), verified.clone());
        Box::new(move || {
            check(&root, pack, &verified)?;
            let dir = root.join(pack.dir);
            LiveModel::load(&dir.join(pack.encoder), &dir.join(packs::TINY_VAD))
        })
    })
}

fn handle(engine: &mut Router<AnyBackend>, lanes: &mut Lanes, m: ToWorker, out: &mpsc::Sender<Out>) {
    match m {
        ToWorker::Open { session, generation, pack, lang, translate } => {
            let result = match packs::by_id(&pack) {
                None => Err(OpenError::NoModel),
                Some(p) => match engine.open(session, generation, p, Some(lang.as_str()).filter(|l| !l.is_empty())) {
                    Ok(()) => Ok(()),
                    Err(RouteError::TooMany) => Err(OpenError::TooMany),
                    Err(RouteError::Engine(EngineError::Backend(BackendError::Runtime(_)))) => Err(OpenError::Runtime),
                    Err(RouteError::Engine(EngineError::Backend(_))) => Err(OpenError::NoModel),
                    Err(RouteError::Engine(_)) => Err(OpenError::Failed),
                },
            };
            let _ = out.send(Out::Opened { session, generation, result, lang, translate });
        }
        ToWorker::Visibility { session, hidden } => engine.set_hidden(session, hidden),
        ToWorker::Audio { session, generation, media_time, samples } => {
            // Unknown or stale: the session was closed or moved on; nothing to do.
            let _ = engine.push_i16(session, generation, media_time, &samples);
        }
        ToWorker::Aac { session, generation, media_time, adts } => {
            lanes.decode(session, generation, media_time, &adts, |start, samples| {
                let _ = engine.push_i16(session, generation, start, samples);
            });
        }
        ToWorker::Close { session } => {
            lanes.close(session);
            engine.close(session);
            let _ = out.send(Out::Closed(session));
        }
    }
}

/// Reads frames until stdin ends, then exits the process right away, whatever the engine is
/// doing: the app closed the pipe or is gone (killed or crashed), so we go with it. Garbage
/// means the app side is broken: exit too.
fn read_loop(tx: &SyncSender<ToWorker>) {
    let stdin = std::io::stdin();
    let mut r = stdin.lock();
    let mut buf = Vec::new();
    while let Ok(true) = wire::read_frame(&mut r, &mut buf) {
        let Ok(m) = ToWorker::decode(&buf) else { std::process::exit(4) };
        if tx.send(m).is_err() {
            break;
        }
    }
    std::process::exit(0);
}

fn send(out: &mut impl Write, frames: &mut Vec<u8>, msgs: &[FromWorker]) -> bool {
    frames.clear();
    for m in msgs {
        // An oversize event can't happen (text is clipped); skip it rather than die.
        let _ = m.encode(frames);
    }
    wire::write_all(out, frames).is_ok()
}
