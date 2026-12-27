//! Captions pass 2: the app-wide caption coordinator (spec 6, 12, 21, 24).
//!
//! Windows open a session per tile with CC on (`caption_open`), stream its audio as raw
//! frames (`caption_audio`, `frame.rs`) and get caption events and status back on the
//! channel they opened with. Recognition runs in one worker process (`worker.rs`,
//! `crates/caption-worker`) for every session of the app.
//!
//! Nothing here runs or loads until the first `caption_open`: no state is built at start
//! (the registry is created on first use), no thread, no process (spec 3.7).

mod fetch;
mod frame;
mod jobs;
mod offer;
mod registry;
mod store;
mod texts;
mod worker;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, mpsc};

use cyex_captions::packs::{self, Pack, Spoken, Tier};
use cyex_captions::CueKind;
use cyex_captions::plan;
use cyex_captions::wire::Translation;
use cyex_settings::Partition;
use cyex_settings::schema::{CaptionModel, General, Tabs};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

use crate::settings::Settings;
pub use jobs::{Snapshot, snapshot as downloads};
pub use offer::{Models, Offer, Wish, cancel, download, models, offer, remove};
use registry::{Refused, Registry, Shown};
use store::Model;

/// Set by the first `caption_open`: until then settings changes skip captions entirely.
static USED: AtomicBool = AtomicBool::new(false);
/// For the worker's threads, which have none: set with it.
static APP: OnceLock<AppHandle> = OnceLock::new();

/// The recogniser beside the app is another version's (an update that stopped half-way). Captions
/// are gone until the app starts again.
static FOREIGN: AtomicBool = AtomicBool::new(false);

/// Ends every session and takes CC away in all windows.
fn foreign() {
    eprintln!("captions: the recogniser isn't this version's, captions stay off");
    FOREIGN.store(true, Ordering::Relaxed);
    let ids = {
        let mut s = lock();
        let ids = s.reg.ids();
        for id in &ids {
            if let Some(e) = s.reg.get_mut(*id) {
                e.failed = true;
            }
        }
        ids
    };
    for id in ids {
        send_status(id, &Status::Unavailable { reason: "failed" });
    }
    if let Some(app) = APP.get() {
        jobs::changed(app);
    }
}

pub enum Msg {
    Wake,
    Audio { session: u32, generation: u32, media_time: f64, pcm: Vec<i16> },
    Aac { session: u32, generation: u32, media_time: f64, adts: Vec<u8> },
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
    Listening {
        source: &'static str,
        spoken: &'static str,
        shown: &'static str,
        /// Pass 6, only when English is asked for: `loading`, `on` or `failed`. Pass 7:
        /// `missing` until the translation is downloaded.
        #[serde(skip_serializing_if = "Option::is_none")]
        translation: Option<&'static str>,
    },
    Unavailable { reason: &'static str },
}

impl Status {
    /// `missing`: English is asked for and not downloaded.
    fn listening(spoken: &'static str, missing: bool) -> Self {
        Self::Listening { source: "onDevice", spoken, shown: spoken, translation: missing.then_some("missing") }
    }

    fn translating(spoken: &'static str, state: Translation) -> Self {
        let (shown, translation) = match state {
            Translation::Loading => (spoken, "loading"),
            Translation::Ready => ("en", "on"),
            Translation::Failed => (spoken, "failed"),
        };
        Self::Listening { source: "onDevice", spoken, shown, translation: Some(translation) }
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
    /// This worker process has said its first word.
    spoke: bool,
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

/// An event from the worker: sent to its window now, or held while its tile is hidden.
fn send_event(e: Shown) {
    let id = e.event.session.0 as u32;
    let held = {
        let mut s = lock();
        match s.reg.get_mut(id) {
            // An older generation than the audio already sent is stale (spec 21).
            Some(en) if e.event.generation.0 >= en.generation => en.offer(e),
            _ => None,
        }
    };
    if let Some(e) = held {
        deliver_event(id, &e);
    }
}

fn deliver_event(id: u32, shown: &Shown) {
    let e = &shown.event;
    let (sink, tile, cue, spoken) = {
        let mut s = lock();
        let Some(en) = s.reg.get_mut(id) else { return };
        (en.sink.clone(), en.tile.clone(), en.cue(e.cue), en.spoken)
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
        spoken,
        shown: if shown.english { "en" } else { spoken },
        source: "onDevice",
    };
    deliver(id, Some(sink), CaptionMsg::Event { event });
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    on_device: bool,
    /// Languages this build captions: installed, or there to download.
    languages: Vec<&'static str>,
    /// There is a high-accuracy model (the setting is offered only then).
    accurate: bool,
    /// Bytes to download before it can be used, 0 once it is there.
    accurate_bytes: u64,
    /// Languages that can be shown in English.
    translate: Vec<&'static str>,
}

/// What this build can caption: the worker exe has to be there and, per language, every pinned
/// file of a pack or a host to get it from. Looks for files only (no hashing, no request).
pub fn available() -> Available {
    let here = !FOREIGN.load(Ordering::Relaxed) && worker::exe().is_some_and(|p| p.is_file());
    let Some(root) = here.then(store::root).flatten() else {
        return Available::default();
    };
    let test = store::test_build();
    let host = jobs::can(&root);
    let can = |p: &Pack| store::has_pack(&root.path, p) || (host && plan::offered(test).any(|o| o.id == p.id));
    let languages = packs::languages(can);
    // Without the fast instructions a line takes too long to be worth showing.
    let english = |l: &&str| store::translation(&root.path, l).is_some() || (host && plan::translation(l, test).is_some());
    let translate = if cyex_translate::supported() { languages.iter().copied().filter(|l| english(l)).collect() } else { Vec::new() };
    let accurate = packs::has_tier(Tier::Accurate, can);
    let big = accurate.then(|| plan::plan("en", Tier::Accurate, false, test)).flatten();
    Available {
        on_device: !languages.is_empty(),
        accurate,
        accurate_bytes: big.map_or(0, |p| jobs::left(&root.path, &p.missing(&root.path))),
        languages,
        translate,
    }
}

/// Whether this build can caption at all (`Platform::captions`): no CC, menu entry or setting else.
pub fn possible() -> bool {
    available().on_device
}

fn tier(app: &AppHandle) -> Tier {
    match app.state::<Settings>().read::<General>(Partition::General).captions.model {
        CaptionModel::Accurate => Tier::Accurate,
        CaptionModel::Standard => Tier::Light,
    }
}

/// The developer override (`CYEX_CAPTIONS_PACK`): unlisted packs such as Kroko, test builds only.
fn dev_pack() -> Option<String> {
    #[cfg(feature = "mocks")]
    return std::env::var(packs::DEV_OVERRIDE).ok().filter(|v| !v.is_empty());
    #[cfg(not(feature = "mocks"))]
    None
}

/// The installed pack for a language.
fn pack_for(root: &Path, spoken: &str, tier: Tier) -> Option<&'static Pack> {
    packs::resolve(spoken, tier, dev_pack().as_deref(), |p| store::has_pack(root, p))
}

/// What a tile is captioned in. Spec 13: explicit choice, else the broadcast language from the
/// tab live check, else English.
fn spoken(app: &AppHandle, tile: &str, choice: &str, offered: &[&'static str]) -> Result<(Spoken, Option<String>), String> {
    if tile.is_empty() || tile.len() > MAX_TILE_ID {
        return Err("Bad tile.".into());
    }
    if choice.is_empty() || choice.len() > 8 || !choice.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') {
        return Err("Bad language.".into());
    }
    let tabs = app.state::<Settings>().read::<Tabs>(Partition::Tabs);
    let Some(channel) = tabs.tiles().find(|t| t.id == tile).map(|t| t.channel.id.clone()) else {
        return Err("No such tile.".into());
    };
    let hint = crate::tabs::live::language(app, &channel);
    Ok((packs::spoken(choice, hint.as_deref(), offered), hint))
}

const MAX_TILE_ID: usize = 64;

/// CC on for `tile` in `window`, captioned in `choice` (`auto` or a language tag). Returns the
/// session id (0: none, the reason is on the channel). `english`: lines in English where that
/// works, the original otherwise.
pub fn open(app: &AppHandle, window: &str, tile: &str, choice: &str, english: bool, sink: Sink) -> Result<u32, String> {
    let avail = available();
    let (lang, hint) = spoken(app, tile, choice, &avail.languages)?;
    let no = |reason| {
        let _ = sink.send(CaptionMsg::Status { status: Status::Unavailable { reason } });
        Ok(0)
    };
    let Some(root) = store::root().filter(|_| avail.on_device) else { return no("noModel") };
    let Spoken::Lang(spoken) = lang else { return no("unsupportedLanguage") };
    let Some(pack) = pack_for(&root.path, spoken, tier(app)).map(|p| p.id) else { return no("needsDownload") };
    let _ = APP.set(app.clone());
    USED.store(true, Ordering::Relaxed);
    let _ = sink.send(CaptionMsg::Status { status: Status::Starting });
    let mut s = lock();
    let (id, _replaced) = s.reg.open(tile, window, sink);
    if let Some(e) = s.reg.get_mut(id) {
        e.spoken = spoken;
        e.pack = pack;
        e.hint = hint;
        e.english = english && avail.translate.contains(&spoken);
        e.translate = e.english && store::translation(&root.path, spoken).is_some();
    }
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

/// Settings changed: a new quality tier moves every session to its pack (the worker swaps
/// them; the old pack goes once unused). Nothing at all while captions were never used.
pub fn on_settings(app: &AppHandle) {
    if USED.load(Ordering::Relaxed) {
        reroute(app);
    }
}

/// A download is done: running sessions take the better model or the translation. The windows
/// open the ones that had none.
fn installed(app: &AppHandle) {
    on_settings(app);
}

/// Every session on the pack and translation it should have now. One without a pack any more
/// ends with `needsDownload`.
fn reroute(app: &AppHandle) {
    let (tier, root) = (tier(app), store::root());
    let mut news: Vec<(u32, Status)> = Vec::new();
    {
        let mut s = lock();
        for id in s.reg.ids() {
            let Some(e) = s.reg.get_mut(id) else { continue };
            if e.failed || e.spoken.is_empty() {
                continue;
            }
            let pack = root.as_ref().and_then(|r| pack_for(&r.path, e.spoken, tier));
            let translate = e.english && root.as_ref().is_some_and(|r| store::translation(&r.path, e.spoken).is_some());
            match pack {
                None => {
                    e.failed = true;
                    news.push((id, Status::Unavailable { reason: "needsDownload" }));
                }
                Some(p) if p.id != e.pack => {
                    (e.pack, e.translate) = (p.id, translate);
                    news.push((id, Status::Starting));
                }
                // The worker opens it again; the lines go on.
                Some(_) => e.translate = translate,
            }
        }
        if let Some(tx) = &s.manager {
            let _ = tx.try_send(Msg::Wake);
        }
    }
    for (id, status) in news {
        send_status(id, &status);
    }
}

/// The worker refused a model: its files are checked, the wrong ones go, and the tile offers the
/// download again. Off the caller's thread, the hashing takes a second.
fn refused(id: u32, model: Option<Model>, status: Status) {
    let check = move || {
        let weeded = store::root().zip(model).is_some_and(|(root, m)| root.own && (m.weed(&root) || !m.whole(&root.path)));
        if !weeded {
            return send_status(id, &status);
        }
        if let Status::Unavailable { .. } = status {
            send_status(id, &Status::Unavailable { reason: "needsDownload" });
        }
        if let Some(app) = APP.get() {
            reroute(app);
            jobs::changed(app);
        }
    };
    let _ = std::thread::Builder::new().name("captions-check".into()).spawn(check);
}

/// The tile went out of sight (held tab, 0 px, minimised window) or came back. Hidden:
/// events are held, newest only; shown: the newest is sent at once (spec 21).
pub fn visible(window: &str, session: u32, shown: bool) {
    let held = {
        let mut s = lock();
        match s.reg.get_mut(session) {
            Some(e) if e.window == window => {
                let held = e.set_hidden(!shown);
                if let Some(tx) = &s.manager {
                    let _ = tx.try_send(Msg::Wake);
                }
                held
            }
            _ => None,
        }
    };
    if let Some(e) = held {
        deliver_event(session, &e);
    }
}

/// A window's page is gone without a word: closed, or about to load again. Cheap without captions.
pub fn window_gone(window: &str) {
    if !USED.load(Ordering::Relaxed) {
        return;
    }
    let mut s = lock();
    if s.reg.remove_window(window)
        && let Some(tx) = &s.manager
    {
        let _ = tx.try_send(Msg::Wake);
    }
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
    if body.starts_with(b"CCB1") {
        let frames = frame::unbatch(body).map_err(|e| format!("Bad batch: {e:?}"))?;
        // A tile can close while the IPC call is in flight. Still dispatch its siblings.
        let mut result = Ok(());
        for frame in frames {
            result = result.and(audio_frame(window, frame));
        }
        return result;
    }
    audio_frame(window, body)
}

fn audio_frame(window: &str, body: &[u8]) -> Result<(), String> {
    let (h, sound) = frame::parse(body).map_err(|e| format!("Bad frame: {e:?}"))?;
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
    let frame::Header { session, generation, media_time, .. } = h;
    let m = match sound {
        frame::Sound::Pcm(b) => Msg::Audio { session, generation, media_time, pcm: frame::samples(b) },
        frame::Sound::Aac(b) => Msg::Aac { session, generation, media_time, adts: b.to_vec() },
    };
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
    sessions: Vec<DebugSession>,
    manager: bool,
    worker_pid: Option<u32>,
    restarts: u32,
    given_up: bool,
    counters: registry::Counters,
}

#[cfg(feature = "mocks")]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugSession {
    id: u32,
    tile: String,
    window: String,
    generation: u32,
    spoken: &'static str,
    pack: &'static str,
    hint: Option<String>,
    hidden: bool,
    failed: bool,
}

#[cfg(feature = "mocks")]
pub fn debug() -> Debug {
    let s = lock();
    let sessions = s
        .reg
        .ids()
        .into_iter()
        .filter_map(|id| {
            s.reg.get(id).map(|e| DebugSession {
                id,
                tile: e.tile.clone(),
                window: e.window.clone(),
                generation: e.generation,
                spoken: e.spoken,
                pack: e.pack,
                hint: e.hint.clone(),
                hidden: e.hidden,
                failed: e.failed,
            })
        })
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
