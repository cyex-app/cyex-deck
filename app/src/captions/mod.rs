//! Captions pass 2: the app-wide caption coordinator (spec 6, 12, 21, 24).
//!
//! Windows open a session per tile with CC on (`caption_open`), stream its audio as raw
//! frames (`caption_audio`, `frame.rs`) and get caption events and status back on the
//! channel they opened with. Recognition runs in one worker process (`worker.rs`,
//! `crates/caption-worker`) for every session of the app.
//!
//! Nothing here runs or loads until the first `caption_open`: no state is built at start
//! (the registry is created on first use), no thread, no process (spec 3.7).

mod frame;
mod registry;
mod worker;

use std::sync::{LazyLock, Mutex, MutexGuard, mpsc};

use cyex_captions::{CaptionEvent, CueKind};
use cyex_settings::Partition;
use cyex_settings::schema::Tabs;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

use crate::settings::Settings;
use registry::{Refused, Registry};

/// The one language of the prototype.
const SPOKEN: &str = "en";

pub enum Msg {
    Wake,
    Audio { session: u32, generation: u32, media_time: f64, pcm: Vec<i16> },
}

/// What a window gets on its channel. Shapes are the UI contract's (`contract.ts`).
#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CaptionMsg {
    Event { event: UiEvent },
    Status { status: Status },
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiEvent {
    tile: String,
    generation: u32,
    cue: u64,
    revision: u32,
    kind: &'static str,
    start: f64,
    end: f64,
    text: String,
    spoken: &'static str,
    shown: &'static str,
    source: &'static str,
}

#[derive(Clone, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    Starting,
    Listening { source: &'static str, spoken: &'static str, shown: &'static str },
    Unavailable { reason: &'static str },
}

impl Status {
    fn listening() -> Self {
        Self::Listening { source: "onDevice", spoken: SPOKEN, shown: SPOKEN }
    }
}

type Sink = Channel<CaptionMsg>;

#[derive(Default)]
pub struct Shared {
    reg: Registry<Sink>,
    manager: Option<mpsc::SyncSender<Msg>>,
    worker_pid: Option<u32>,
    /// Bumped per worker process: replies of an older one are dropped.
    epoch: u32,
    restarts: u32,
    given_up: bool,
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(Mutex::default);

fn lock() -> MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Sends outside the lock; a window that's gone ends its session.
fn deliver(id: u32, sink: Option<Sink>, msg: CaptionMsg) {
    let Some(sink) = sink else { return };
    if sink.send(msg).is_err() {
        let mut s = lock();
        s.reg.remove(id);
        if let Some(tx) = &s.manager {
            let _ = tx.try_send(Msg::Wake);
        }
    }
}

fn send_status(id: u32, status: &Status) {
    let sink = lock().reg.get(id).map(|e| e.sink.clone());
    deliver(id, sink, CaptionMsg::Status { status: status.clone() });
}

fn send_event(e: &CaptionEvent) {
    let id = e.session.0 as u32;
    let (sink, tile, cue) = {
        let mut s = lock();
        match s.reg.get_mut(id) {
            // An older generation than the audio already sent is stale (spec 21).
            Some(en) if e.generation.0 >= en.generation => (Some(en.sink.clone()), en.tile.clone(), en.cue(e.cue)),
            _ => return,
        }
    };
    let event = UiEvent {
        tile,
        generation: e.generation.0,
        cue,
        revision: e.revision,
        kind: match e.kind {
            CueKind::Partial => "partial",
            CueKind::Final => "final",
        },
        start: e.start,
        end: e.end,
        text: e.text.clone(),
        spoken: SPOKEN,
        shown: SPOKEN,
        source: "onDevice",
    };
    deliver(id, sink, CaptionMsg::Event { event });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    on_device: bool,
    languages: Vec<&'static str>,
}

/// Whether this build can make captions: the worker exe and every pinned file are there.
/// Looks for files only (no hashing, no loading).
pub fn available() -> Available {
    let ok = worker::exe().is_some_and(|p| p.is_file())
        && worker::assets().is_some_and(|d| cyex_captions::assets::present(&d, cyex_captions::assets::EN));
    Available { on_device: ok, languages: if ok { vec![SPOKEN] } else { Vec::new() } }
}

const MAX_TILE_ID: usize = 64;

/// CC on for `tile` in `window`. Returns the session id (0: none, the reason is on the channel).
pub fn open(app: &AppHandle, window: &str, tile: &str, sink: Sink) -> Result<u32, String> {
    if tile.is_empty() || tile.len() > MAX_TILE_ID {
        return Err("Bad tile.".into());
    }
    let tabs = app.state::<Settings>().read::<Tabs>(Partition::Tabs);
    if !tabs.tiles().any(|t| t.id == tile) {
        return Err("No such tile.".into());
    }
    if !available().on_device {
        let _ = sink.send(CaptionMsg::Status { status: Status::Unavailable { reason: "noModel" } });
        return Ok(0);
    }
    let _ = sink.send(CaptionMsg::Status { status: Status::Starting });
    let mut s = lock();
    let (id, _replaced) = s.reg.open(tile, window, sink);
    let tx = match &s.manager {
        Some(tx) => tx.clone(),
        None => {
            let (tx, rx) = mpsc::sync_channel(worker::QUEUE);
            let own = tx.clone();
            let started = std::thread::Builder::new()
                .name("captions".into())
                .spawn(move || worker::manage(&rx, &own));
            if started.is_err() {
                s.reg.remove(id);
                return Err("Captions couldn't start.".into());
            }
            s.manager = Some(tx.clone());
            tx
        }
    };
    drop(s);
    let _ = tx.try_send(Msg::Wake);
    Ok(id)
}

/// CC off (or the player went away).
pub fn close(window: &str, session: u32) {
    let mut s = lock();
    if s.reg.close(session, window).is_ok()
        && let Some(tx) = &s.manager
    {
        let _ = tx.try_send(Msg::Wake);
    }
}

/// One frame of a tap. Never blocks: a full queue drops the frame (counted).
pub fn audio(window: &str, body: &[u8]) -> Result<(), String> {
    let (h, pcm) = frame::parse(body).map_err(|e| format!("Bad frame: {e:?}"))?;
    let tx = {
        let mut s = lock();
        match s.reg.accept(window, &h) {
            Ok(()) => {}
            // Stale frames are normal after a seek: no error for the page.
            Err(Refused::Stale) => return Ok(()),
            Err(e) => return Err(format!("Not your session: {e:?}")),
        }
        if s.reg.get(h.session).is_some_and(|e| e.failed) {
            return Ok(());
        }
        s.manager.clone()
    };
    let Some(tx) = tx else { return Ok(()) };
    let m = Msg::Audio { session: h.session, generation: h.generation, media_time: h.media_time, pcm: frame::samples(pcm) };
    if !worker::offer(&tx, m) {
        lock().reg.counters.dropped += 1;
    }
    Ok(())
}

/// Test builds: counts for the lifecycle tests. Never text or audio.
#[cfg(feature = "mocks")]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Debug {
    sessions: Vec<(u32, String, String, u32)>,
    manager: bool,
    worker_pid: Option<u32>,
    restarts: u32,
    given_up: bool,
    counters: registry::Counters,
}

#[cfg(feature = "mocks")]
pub fn debug() -> Debug {
    let s = lock();
    let sessions = s
        .reg
        .ids()
        .into_iter()
        .filter_map(|id| s.reg.get(id).map(|e| (id, e.tile.clone(), e.window.clone(), e.generation)))
        .collect();
    Debug {
        sessions,
        manager: s.manager.is_some(),
        worker_pid: s.worker_pid,
        restarts: s.restarts,
        given_up: s.given_up,
        counters: s.reg.counters,
    }
}
