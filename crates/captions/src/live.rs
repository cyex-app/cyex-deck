//! V119-23 The engine for packs that hear, cut and write by themselves (`Setup::Live`, TinyASR in
//! `crates/tinyasr`): it has its own speech detector and ends its own sentences, so nothing of
//! `engine.rs` (gate, segments, stabiliser) sits in front of it. Same calls as `Engine`, so the
//! router doesn't care which one a session is on.
//!
//! One model per pack, shared by its sessions; a session costs a few MB. Single-threaded, like
//! `Engine`: the worker's one thread pushes and steps.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use tinyasr::{Event, Models, Options, Session as Hearing, Word};

use crate::agc::Agc;
use crate::backend::BackendError;
use crate::engine::EngineError;
use crate::gate::GateConfig;
use crate::queue::{BoundedQueue, Chunk};
use crate::session::{CaptionEvent, CueKind, Generation, SessionId};
use crate::stabiliser::collapse_loops;

const RATE: f64 = 16_000.0;
/// New sound between two looks at the open sentence: 0,64 s.
const STEP: i64 = 10_240;
/// Korean’s model is a bigger one: 1,28 s.
const STEP_KO: i64 = 20_480;
/// As in `EngineConfig`: 5 s waiting, 1 s a frame.
const QUEUE: usize = 80_000;
const MAX_FRAME: usize = 16_000;

/// A loaded pack.
pub struct LiveModel(Arc<Models>);

impl LiveModel {
    pub fn load(model: &Path, vad: &Path) -> Result<Self, BackendError> {
        Models::load_file(model, vad).map(|m| Self(Arc::new(m))).map_err(|e| BackendError::Model(e.into()))
    }
}

/// A session of the library with the model it borrows. The fields drop in this order.
struct Ear {
    hearing: Hearing<'static>,
    _model: Arc<Models>,
}

impl Ear {
    #[allow(unsafe_code)]
    fn new(model: &LiveModel, lang: &str) -> Result<Self, BackendError> {
        let held = model.0.clone();
        // SAFETY: the reference points into the `Arc`'s allocation, which never moves and lives as
        // long as `_model`. `hearing`, its only user, is dropped before it and never handed out.
        let models: &'static Models = unsafe { &*Arc::as_ptr(&held) };
        // The setting for weak devices: half the CPU for about one word in a hundred.
        let options = Options { low_cpu: true, ..Options::default() };
        let mut hearing = Hearing::new(models, lang, options).map_err(BackendError::Model)?;
        hearing.without_stream(if lang == "ko" { STEP_KO } else { STEP });
        Ok(Self { hearing, _model: held })
    }
}

struct Session {
    generation: Generation,
    lang: String,
    ear: Ear,
    queue: BoundedQueue,
    agc: Agc,
    hidden: bool,
    /// Samples given to `ear`: its clock.
    fed: u64,
    /// Media time minus that clock, as of the newest frame.
    offset: f64,
    cue: u64,
    revision: u32,
    /// What stands on screen for this cue.
    shown: String,
    /// The newest words that aren't final, not sent yet: a hidden tile keeps them for later.
    waiting: Option<(String, f64, f64)>,
}

impl Session {
    fn new(model: &LiveModel, generation: Generation, lang: String) -> Result<Self, BackendError> {
        Ok(Self {
            generation,
            ear: Ear::new(model, &lang)?,
            lang,
            queue: BoundedQueue::new(QUEUE),
            agc: Agc::default(),
            hidden: false,
            fed: 0,
            offset: 0.0,
            cue: 0,
            revision: 0,
            shown: String::new(),
            waiting: None,
        })
    }

    fn event(&mut self, id: SessionId, kind: CueKind, text: String, start: f64, end: f64) -> CaptionEvent {
        self.revision += 1;
        let e = CaptionEvent {
            session: id,
            generation: self.generation,
            cue: self.cue,
            revision: self.revision,
            kind,
            start: start + self.offset,
            end: end + self.offset,
            text,
        };
        if kind == CueKind::Final {
            self.cue += 1;
            self.revision = 0;
            self.shown.clear();
        } else {
            self.shown.clone_from(&e.text);
        }
        e
    }

    fn hear(&mut self, id: SessionId, heard: Vec<Event>, out: &mut Vec<CaptionEvent>) {
        for e in heard {
            match e {
                Event::Commit(words) => {
                    if let Some((text, start, end)) = line(&words) {
                        self.waiting = None;
                        out.push(self.event(id, CueKind::Final, text, start, end));
                    }
                }
                // Words it takes back stay on screen until others come: an empty line would flicker.
                Event::Partial { open, tail } => {
                    if let Some(l) = line(&[open, tail].concat()) {
                        self.waiting = Some(l);
                    }
                }
                Event::Replace(_) | Event::Eou { .. } => {}
            }
        }
    }

    fn step(&mut self, id: SessionId, out: &mut Vec<CaptionEvent>) {
        while let Some(mut c) = self.queue.pop() {
            self.agc.process(&mut c.samples, GateConfig::DEFAULT.silence_max_abs);
            self.offset = c.media_time - self.fed as f64 / RATE;
            self.fed += c.samples.len() as u64;
            let heard = self.ear.hearing.push(&c.samples);
            self.hear(id, heard, out);
        }
        if self.hidden {
            return;
        }
        if let Some((text, start, end)) = self.waiting.take()
            && text != self.shown
        {
            out.push(self.event(id, CueKind::Partial, text, start, end));
        }
    }
}

/// Words as one line, with the times of its first and last.
fn line(words: &[Word]) -> Option<(String, f64, f64)> {
    let mut parts: Vec<String> = Vec::with_capacity(words.len());
    for w in words {
        let text = w.text.trim();
        match parts.last_mut() {
            Some(last) if w.join => last.push_str(text),
            _ if text.is_empty() => {}
            _ => parts.push(text.to_owned()),
        }
    }
    let text = collapse_loops(&parts).join(" ");
    let (first, last) = (words.first()?, words.last()?);
    (!text.is_empty()).then(|| (text, f64::from(first.start), f64::from(last.end)))
}

pub type LiveLoader = Box<dyn FnMut() -> Result<LiveModel, BackendError>>;

pub struct LiveEngine {
    loader: LiveLoader,
    model: Option<LiveModel>,
    sessions: BTreeMap<SessionId, Session>,
}

impl LiveEngine {
    pub fn new(loader: LiveLoader) -> Self {
        Self { loader, model: None, sessions: BTreeMap::new() }
    }

    pub fn is_loaded(&self) -> bool {
        self.model.is_some()
    }

    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }

    pub fn add_session_in(&mut self, id: SessionId, generation: Generation, lang: Option<&str>) -> Result<(), EngineError> {
        if self.sessions.contains_key(&id) {
            return Err(EngineError::Duplicate);
        }
        if self.model.is_none() {
            self.model = Some((self.loader)()?);
        }
        let model = self.model.as_ref().expect("just loaded");
        let lang = lang.unwrap_or_default().to_owned();
        self.sessions.insert(id, Session::new(model, generation, lang)?);
        Ok(())
    }

    pub fn remove_session(&mut self, id: SessionId) {
        self.sessions.remove(&id);
    }

    pub fn set_hidden(&mut self, id: SessionId, hidden: bool) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.hidden = hidden;
            s.ear.hearing.set_unseen(hidden);
        }
    }

    pub fn push_i16(&mut self, id: SessionId, generation: Generation, media_time: f64, samples: &[i16]) -> Result<(), EngineError> {
        if samples.len() > MAX_FRAME {
            return Err(EngineError::FrameTooLarge);
        }
        let s = self.sessions.get_mut(&id).ok_or(EngineError::UnknownSession)?;
        if generation < s.generation {
            return Err(EngineError::Stale);
        }
        if generation > s.generation {
            // A seek or another quality: nothing of what was heard before belongs to this.
            let model = self.model.as_ref().ok_or(EngineError::UnknownSession)?;
            let hidden = s.hidden;
            *s = Session::new(model, generation, std::mem::take(&mut s.lang))?;
            s.hidden = hidden;
            s.ear.hearing.set_unseen(hidden);
        }
        let samples = samples.iter().map(|&s| f32::from(s) / 32_768.0).collect();
        s.queue.push(Chunk { samples, media_time });
        Ok(())
    }

    pub fn step(&mut self) -> Vec<CaptionEvent> {
        let mut out = Vec::new();
        for (id, s) in &mut self.sessions {
            s.step(*id, &mut out);
        }
        out
    }
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
