//! The caption recognition worker (stage 2): one process for every caption session of the
//! app, so the model's memory goes back to the system when it exits and a crash in the
//! runtime can't take the app down (spec 6, 24; pass-1 finding: memory isn't released
//! in-process).
//!
//! The app starts it with piped stdin/stdout when the first tile turns CC on, and ends it
//! by closing stdin after the idle timeout (or kills it). Frames: `cyex_captions::wire`.
//! Nothing is loaded until the first `Open`. It never logs audio or text.

#![windows_subsystem = "windows"]

use std::cell::RefCell;
use std::collections::HashSet;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

use cyex_captions::any::{self, AnyBackend};
use cyex_captions::backend::BackendError;
use cyex_captions::engine::Loader;
use cyex_captions::packs::{self, Pack};
use cyex_captions::router::{Factory, RouteError, Router};
use cyex_captions::wire::{self, FromWorker, OpenError, ToWorker};
use cyex_captions::EngineError;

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

    let mut out = BufWriter::new(std::io::stdout().lock());
    let mut frames = Vec::with_capacity(4096);
    send(&mut out, &mut frames, &[FromWorker::Ready]);

    let mut engine = Router::new(factory(root));
    let mut replies = Vec::new();
    loop {
        let wait = if engine.session_count() > 0 { Duration::from_millis(20) } else { Duration::from_secs(1) };
        match rx.recv_timeout(wait) {
            Ok(m) => {
                handle(&mut engine, m, &mut replies);
                // Everything already queued, then one step for all of it.
                while let Ok(m) = rx.try_recv() {
                    handle(&mut engine, m, &mut replies);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            // stdin closed: the app is done with us (or gone).
            Err(RecvTimeoutError::Disconnected) => break,
        }
        replies.extend(engine.step(Instant::now()).into_iter().map(FromWorker::Event));
        if !replies.is_empty() && !send(&mut out, &mut frames, &replies) {
            break;
        }
        replies.clear();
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
fn factory(root: PathBuf) -> Factory<AnyBackend> {
    let verified: Rc<RefCell<HashSet<&'static str>>> = Rc::default();
    Box::new(move |pack: &'static Pack| {
        let (root, verified) = (root.clone(), verified.clone());
        let loader: Loader<AnyBackend> = Box::new(move || -> Result<AnyBackend, BackendError> {
            if !verified.borrow().contains(pack.id) {
                packs::verify(&root, pack).map_err(BackendError::Model)?;
                verified.borrow_mut().insert(pack.id);
            }
            any::load(&root, pack)
        });
        (any::config(pack), loader)
    })
}

fn handle(engine: &mut Router<AnyBackend>, m: ToWorker, replies: &mut Vec<FromWorker>) {
    match m {
        ToWorker::Open { session, generation, pack, lang } => {
            let result = match packs::by_id(&pack) {
                None => Err(OpenError::NoModel),
                Some(p) => match engine.open(session, generation, p, Some(lang.as_str()).filter(|l| !l.is_empty())) {
                    Ok(()) => Ok(()),
                    Err(RouteError::TooMany) => Err(OpenError::TooMany),
                    Err(RouteError::Engine(EngineError::Backend(_))) => Err(OpenError::NoModel),
                    Err(RouteError::Engine(_)) => Err(OpenError::Failed),
                },
            };
            replies.push(FromWorker::Opened { session, result });
        }
        ToWorker::Audio { session, generation, media_time, samples } => {
            // Unknown or stale: the session was closed or moved on; nothing to do.
            let _ = engine.push_i16(session, generation, media_time, &samples);
        }
        ToWorker::Close { session } => engine.close(session),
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
