//! The application-wide recognition coordinator core: sessions over one shared model.
//!
//! Single-threaded by design: the app runs one worker thread that owns the `Engine`,
//! receives PCM frames over a bounded channel (`push`), calls `step` and forwards the
//! events. Nothing here knows about Tauri, the WebView or OS audio.
//!
//! - The model is loaded when the first session is added, never before (spec 10.1),
//!   and dropped `idle_unload` after the last session is removed.
//! - Each session has its own stream, queue, gate, stabiliser and generation.
//! - Frames of an older generation are refused; a newer generation resets only that
//!   session (seek, quality change, reconnect, channel change).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::agc::Agc;
use crate::backend::{BackendError, RecognitionBackend};
use crate::gate::{GateAction, GateConfig, SpeechGate};
use crate::queue::{BoundedQueue, Chunk};
use crate::scheduler::Scheduler;
use crate::session::{CaptionEvent, CueKind, Generation, SessionId};
use crate::stabiliser::{Shown, Stabiliser};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pipeline {
    /// Every sample goes to the recogniser; its endpoint rules make the finals.
    Raw,
    /// Digital-silence gate + VAD before the recogniser.
    Gated(GateConfig),
}

#[derive(Clone, Copy, Debug)]
pub struct EngineConfig {
    pub pipeline: Pipeline,
    /// Most streams decoded in one call; 1 turns batching off.
    pub max_batch: usize,
    /// Per-session queue limit in samples (5 s at 16 kHz by default).
    pub queue_cap: usize,
    /// Largest accepted frame in samples (1 s at 16 kHz).
    pub max_frame: usize,
    pub idle_unload: Duration,
    pub commit_after: u32,
    /// Level normaliser on the capture copy (see `agc.rs`).
    pub agc: bool,
    /// Silence (samples) fed before input-finished so the last word is decoded.
    pub tail_pad: usize,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            pipeline: Pipeline::Gated(GateConfig::DEFAULT),
            max_batch: 6,
            queue_cap: 80_000,
            max_frame: 16_000,
            idle_unload: Duration::from_secs(30),
            commit_after: 2,
            agc: true,
            tail_pad: 10_560,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("no such caption session")]
    UnknownSession,
    #[error("caption session already exists")]
    Duplicate,
    #[error("stale generation")]
    Stale,
    #[error("frame too large")]
    FrameTooLarge,
    #[error(transparent)]
    Backend(#[from] BackendError),
}

struct Session<S> {
    generation: Generation,
    /// Spoken language pinned on this session's streams (multilingual models), if any.
    lang: Option<String>,
    stream: S,
    hidden: bool,
    revealed: bool,
    queue: BoundedQueue,
    gate: Option<SpeechGate>,
    agc: Option<Agc>,
    stab: Stabiliser,
    cue: u64,
    cue_start: Option<f64>,
    /// Media time just after the newest sample fed to the recogniser.
    fed_end: f64,
    /// `finish` was called: flush at the next step.
    finish: bool,
    /// The gate ended speech or `finish` ran: final after this step's decoding.
    ending: bool,
    /// The ending came from `finish` (end of input), not from the gate: nothing of
    /// this input may shape the next one (level, VAD state).
    input_done: bool,
}

/// Counters for benchmarks and diagnostics. Never holds speech or text.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub loads: u32,
    pub unloads: u32,
    pub decode_calls: u64,
    pub decoded_streams: u64,
    pub stale_frames: u64,
    pub dropped_samples: u64,
    pub silent_chunks: u64,
    pub vad_chunks: u64,
}

pub type Loader<B> = Box<dyn FnMut() -> Result<B, BackendError>>;

pub struct Engine<B: RecognitionBackend> {
    cfg: EngineConfig,
    loader: Loader<B>,
    // Field order matters: sessions (streams) drop before the backend.
    sessions: BTreeMap<SessionId, Session<B::Stream>>,
    backend: Option<B>,
    sched: Scheduler,
    idle_since: Option<Instant>,
    pub stats: Stats,
}

impl<B: RecognitionBackend> Engine<B> {
    pub fn new(cfg: EngineConfig, loader: Loader<B>) -> Self {
        Self {
            sched: Scheduler::new(cfg.max_batch),
            cfg,
            loader,
            sessions: BTreeMap::new(),
            backend: None,
            idle_since: None,
            stats: Stats::default(),
        }
    }

    pub fn is_loaded(&self) -> bool {
        self.backend.is_some()
    }

    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }

    pub fn backend(&self) -> Option<&B> {
        self.backend.as_ref()
    }

    fn ensure_backend(&mut self) -> Result<&B, EngineError> {
        if self.backend.is_none() {
            self.backend = Some((self.loader)()?);
            self.stats.loads += 1;
        }
        Ok(self.backend.as_ref().expect("just loaded"))
    }

    fn new_session(&mut self, generation: Generation, lang: Option<String>) -> Result<Session<B::Stream>, EngineError> {
        let (cap, pipeline, commit, agc) = (
            self.cfg.queue_cap,
            self.cfg.pipeline,
            self.cfg.commit_after,
            self.cfg.agc,
        );
        let b = self.ensure_backend()?;
        let stream = b.new_stream_for(lang.as_deref())?;
        let gate = match pipeline {
            Pipeline::Raw => None,
            Pipeline::Gated(g) => Some(SpeechGate::new(g, b.speech_detector()?)),
        };
        Ok(Session {
            generation,
            lang,
            stream,
            hidden: false,
            revealed: false,
            queue: BoundedQueue::new(cap),
            gate,
            agc: agc.then(Agc::default),
            stab: Stabiliser::new(commit, 360),
            cue: 0,
            cue_start: None,
            fed_end: 0.0,
            finish: false,
            ending: false,
            input_done: false,
        })
    }

    /// A tile became eligible (CC on and audio playing or visible). Loads the model on
    /// the first one.
    pub fn add_session(&mut self, id: SessionId, generation: Generation) -> Result<(), EngineError> {
        self.add_session_in(id, generation, None)
    }

    /// As `add_session`, with the spoken language pinned on every stream of the session
    /// (models that take it per stream; others ignore it).
    pub fn add_session_in(&mut self, id: SessionId, generation: Generation, lang: Option<&str>) -> Result<(), EngineError> {
        if self.sessions.contains_key(&id) {
            return Err(EngineError::Duplicate);
        }
        let s = self.new_session(generation, lang.map(str::to_owned))?;
        self.sessions.insert(id, s);
        self.idle_since = None;
        Ok(())
    }

    /// CC off, tile closed, or playback stopped in a background tab.
    pub fn remove_session(&mut self, id: SessionId) {
        if let Some(s) = self.sessions.remove(&id) {
            self.stats.dropped_samples += s.queue.dropped_samples;
        }
        self.sched.forget(id);
    }

    /// Queues one frame of 16 kHz mono f32 audio. Cheap: no inference here.
    pub fn push(
        &mut self,
        id: SessionId,
        generation: Generation,
        media_time: f64,
        samples: &[f32],
    ) -> Result<(), EngineError> {
        if samples.len() > self.cfg.max_frame {
            return Err(EngineError::FrameTooLarge);
        }
        let current = self
            .sessions
            .get(&id)
            .ok_or(EngineError::UnknownSession)?
            .generation;
        if generation < current {
            self.stats.stale_frames += 1;
            return Err(EngineError::Stale);
        }
        if generation > current {
            // New playback timeline for this tile only: nothing of the old one survives
            // (but its language: that is the tile's choice, not the timeline's).
            let lang = self.sessions.get(&id).and_then(|s| s.lang.clone());
            let mut fresh = self.new_session(generation, lang)?;
            fresh.hidden = self.sessions[&id].hidden;
            if let Some(old) = self.sessions.insert(id, fresh) {
                self.stats.dropped_samples += old.queue.dropped_samples;
            }
            self.sched.forget(id);
        }
        let s = self.sessions.get_mut(&id).ok_or(EngineError::UnknownSession)?;
        s.queue.push(Chunk {
            samples: samples.to_vec(),
            media_time,
        });
        Ok(())
    }

    /// PCM16 convenience for the IPC path.
    pub fn push_i16(
        &mut self,
        id: SessionId,
        generation: Generation,
        media_time: f64,
        samples: &[i16],
    ) -> Result<(), EngineError> {
        let f: Vec<f32> = samples.iter().map(|&s| f32::from(s) / 32_768.0).collect();
        self.push(id, generation, media_time, &f)
    }

    /// End of input for this session (end of a file in the bench, stream ended in the
    /// app): the next `step` flushes and emits the final.
    pub fn finish(&mut self, id: SessionId) -> Result<(), EngineError> {
        self.sessions
            .get_mut(&id)
            .ok_or(EngineError::UnknownSession)?
            .finish = true;
        Ok(())
    }

    pub(crate) fn set_hidden(&mut self, id: SessionId, hidden: bool) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.revealed = s.hidden && !hidden;
            s.hidden = hidden;
        }
    }

    /// Runs all queued work: gate, feed, batched decoding, stabilisation. Also unloads
    /// the model once it has been idle long enough.
    pub fn step(&mut self, now: Instant) -> Vec<CaptionEvent> {
        let mut events = Vec::new();
        if self.sessions.is_empty() {
            self.maybe_unload(now);
            return events;
        }
        let Some(b) = self.backend.as_ref() else {
            return events;
        };
        let sr = f64::from(b.sample_rate());
        let silence_max = match self.cfg.pipeline {
            Pipeline::Gated(g) => g.silence_max_abs,
            Pipeline::Raw => GateConfig::DEFAULT.silence_max_abs,
        };
        let mut fed_any: Vec<SessionId> = Vec::new();
        let tail_pad = vec![0.0f32; self.cfg.tail_pad];

        // 1. Gate and feed.
        for (id, s) in self.sessions.iter_mut() {
            // Showing a tile can make a partial due even before another sound message.
            let mut fed = std::mem::take(&mut s.revealed) && b.is_ready(&s.stream);
            while !s.ending {
                let Some(c) = s.queue.pop() else { break };
                let end = c.media_time + c.samples.len() as f64 / sr;
                let mut samples = c.samples;
                if let Some(a) = s.agc.as_mut() {
                    a.process(&mut samples, silence_max);
                }
                let feed = match s.gate.as_mut() {
                    None => Some(samples),
                    Some(g) => match g.process(&samples) {
                        GateAction::Skip => None,
                        GateAction::Feed(v) => Some(v),
                        GateAction::End => {
                            s.ending = true;
                            None
                        }
                    },
                };
                if let Some(v) = feed {
                    if s.cue_start.is_none() {
                        s.cue_start = Some(end - v.len() as f64 / sr);
                    }
                    b.accept(&mut s.stream, &v);
                    fed = true;
                }
                s.fed_end = end;
            }
            if s.finish && s.queue.is_empty() {
                s.finish = false;
                s.input_done = true;
                s.ending = true;
            }
            if s.ending {
                // The recogniser holds back its right-context frames until more audio
                // comes: pad with silence so the last word is decoded, then finish.
                b.accept(&mut s.stream, &tail_pad);
                b.input_finished(&mut s.stream);
            }
            if fed || s.ending {
                fed_any.push(*id);
            }
        }

        // 2. Decode everything that is ready, oldest-waiting first, in batches.
        loop {
            let ready: Vec<SessionId> = self
                .sessions
                .iter()
                .filter(|(_, s)| if s.hidden { b.ready_hidden(&s.stream) } else { b.is_ready(&s.stream) })
                .map(|(id, _)| *id)
                .collect();
            if ready.is_empty() {
                break;
            }
            self.sched.mark_ready(ready);
            loop {
                let batch = self.sched.next_batch();
                if batch.is_empty() {
                    break;
                }
                let mut streams: Vec<&mut B::Stream> = self
                    .sessions
                    .iter_mut()
                    .filter(|(id, _)| batch.contains(id))
                    .map(|(_, s)| &mut s.stream)
                    .collect();
                self.stats.decode_calls += 1;
                self.stats.decoded_streams += streams.len() as u64;
                b.decode(&mut streams);
            }
        }

        // 3. Results.
        for id in fed_any {
            let Some(s) = self.sessions.get_mut(&id) else {
                continue;
            };
            let text = b.text(&s.stream);
            let endpoint = !s.ending && b.is_endpoint(&s.stream);
            let shown = if s.ending || endpoint {
                s.stab.finalize(&text)
            } else {
                s.stab.partial(&text)
            };
            let closes = s.ending || endpoint || matches!(shown, Shown::Final { .. });
            let (kind, text, revision) = match shown {
                Shown::Same => (None, String::new(), 0),
                Shown::Partial { text, revision } => (Some(CueKind::Partial), text, revision),
                Shown::Final { text, revision } => (Some(CueKind::Final), text, revision),
            };
            if let Some(kind) = kind {
                events.push(CaptionEvent {
                    session: id,
                    generation: s.generation,
                    cue: s.cue,
                    revision,
                    kind,
                    start: s.cue_start.unwrap_or(s.fed_end),
                    end: s.fed_end,
                    text,
                });
            }
            if closes {
                if s.ending {
                    // After input_finished a stream takes no more audio: replace it.
                    match b.new_stream_for(s.lang.as_deref()) {
                        Ok(fresh) => s.stream = fresh,
                        Err(_) => b.reset(&mut s.stream),
                    }
                    s.ending = false;
                    if s.input_done {
                        s.input_done = false;
                        if let Some(a) = s.agc.as_mut() {
                            a.reset();
                        }
                        if let Some(g) = s.gate.as_mut() {
                            g.reset();
                        }
                    }
                } else {
                    b.reset(&mut s.stream);
                }
                s.stab.reset();
                s.cue += 1;
                s.cue_start = None;
            }
        }
        let (mut silent, mut vad) = (0, 0);
        for s in self.sessions.values() {
            if let Some(g) = &s.gate {
                silent += g.silent_chunks;
                vad += g.vad_chunks;
            }
        }
        self.stats.silent_chunks = silent;
        self.stats.vad_chunks = vad;
        events
    }

    /// Samples currently queued and dropped per session (bench and diagnostics).
    pub fn backlog(&self, id: SessionId) -> Option<(usize, u64)> {
        self.sessions
            .get(&id)
            .map(|s| (s.queue.len(), s.queue.dropped_samples))
    }

    fn maybe_unload(&mut self, now: Instant) {
        if self.backend.is_none() {
            self.idle_since = None;
            return;
        }
        let since = *self.idle_since.get_or_insert(now);
        if now.duration_since(since) >= self.cfg.idle_unload {
            self.backend = None;
            self.idle_since = None;
            self.stats.unloads += 1;
        }
    }

    /// Drops the model now (all sessions must be gone). For shutdown and the bench.
    pub fn unload_now(&mut self) {
        self.sessions.clear();
        if self.backend.take().is_some() {
            self.stats.unloads += 1;
        }
        self.idle_since = None;
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
