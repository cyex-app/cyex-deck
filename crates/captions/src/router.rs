//! Captions pass 4: sessions over several model packs. One `Engine` per pack in use (each
//! with its own pipeline), each session routed to the pack of its language and tier.
//!
//! - A pack loads with the first session that needs it (the engine's lazy load).
//! - A pack no session uses is dropped at once when another pack is in use (a language or
//!   tier swap gives its memory back right away). When nothing is in use the last pack stays
//!   loaded: the worker process itself ends after the app's idle timeout.
//! - At most `MAX_LOADED` packs at once: a session that would need one more is refused with
//!   `TooMany`, nothing loaded.

use std::collections::BTreeMap;
use std::time::Instant;

use crate::backend::RecognitionBackend;
use crate::engine::{Engine, EngineConfig, EngineError, Loader};
use crate::live::{LiveEngine, LiveLoader};
use crate::packs::{MAX_LOADED, Pack, Setup};
use crate::session::{CaptionEvent, Generation, SessionId};

#[derive(Debug, thiserror::Error)]
pub enum RouteError {
    #[error("too many caption models at once")]
    TooMany,
    #[error(transparent)]
    Engine(#[from] EngineError),
}

/// Builds the engine pieces for a pack: its config and its (lazy) loader.
pub type Factory<B> = Box<dyn FnMut(&'static Pack) -> (EngineConfig, Loader<B>)>;

/// The (lazy) loader of a pack that needs nothing in front of it (`Setup::Live`).
pub type LiveFactory = Box<dyn FnMut(&'static Pack) -> LiveLoader>;

/// A pack in use: recognition we feed and cut, or one that does it all itself.
enum Slot<B: RecognitionBackend> {
    Fed(Box<Engine<B>>),
    Live(LiveEngine),
}

macro_rules! on {
    ($slot:expr, $e:ident => $x:expr) => {
        match $slot {
            Slot::Fed($e) => $x,
            Slot::Live($e) => $x,
        }
    };
}

pub struct Router<B: RecognitionBackend> {
    factory: Factory<B>,
    live: LiveFactory,
    engines: BTreeMap<&'static str, Slot<B>>,
    /// Session -> (pack id, language).
    sessions: BTreeMap<SessionId, (&'static str, Option<String>)>,
    /// Pack loads so far (diagnostics and tests).
    pub loads: u32,
}

impl<B: RecognitionBackend> Router<B> {
    pub fn new(factory: Factory<B>, live: LiveFactory) -> Self {
        Self {
            factory,
            live,
            engines: BTreeMap::new(),
            sessions: BTreeMap::new(),
            loads: 0,
        }
    }

    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }

    /// Ids of the packs loaded now.
    pub fn loaded(&self) -> Vec<&'static str> {
        self.engines.iter().filter(|(_, s)| on!(s, e => e.is_loaded())).map(|(id, _)| *id).collect()
    }

    fn in_use(&self, pack: &str) -> bool {
        self.sessions.values().any(|(p, _)| *p == pack)
    }

    /// Drops packs nobody uses, if another pack is in use (or `force`).
    fn drop_idle(&mut self, force: bool) {
        let used: Vec<&'static str> = self.engines.keys().copied().filter(|p| self.in_use(p)).collect();
        if used.is_empty() && !force {
            return;
        }
        self.engines.retain(|p, _| used.contains(p));
    }

    /// Opens (or moves) a session on `pack` with `lang` pinned on its streams.
    pub fn open(&mut self, id: SessionId, generation: Generation, pack: &'static Pack, lang: Option<&str>) -> Result<(), RouteError> {
        if let Some((p, l)) = self.sessions.get(&id) {
            if *p == pack.id && l.as_deref() == lang {
                return Ok(());
            }
            self.close(id);
        }
        if !self.engines.contains_key(pack.id) {
            // Free what no one uses before counting.
            self.drop_idle(true);
            if self.engines.len() >= MAX_LOADED {
                return Err(RouteError::TooMany);
            }
            let slot = if pack.setup == Setup::Live {
                Slot::Live(LiveEngine::new((self.live)(pack)))
            } else {
                let (cfg, loader) = (self.factory)(pack);
                Slot::Fed(Box::new(Engine::new(cfg, loader)))
            };
            self.engines.insert(pack.id, slot);
        }
        let slot = self.engines.get_mut(pack.id).expect("just made");
        let was = on!(slot, e => e.is_loaded());
        match on!(slot, e => e.add_session_in(id, generation, lang)) {
            Ok(()) | Err(EngineError::Duplicate) => {}
            Err(err) => {
                if on!(slot, e => e.session_count()) == 0 {
                    self.engines.remove(pack.id);
                }
                return Err(err.into());
            }
        }
        if !was {
            self.loads += 1;
        }
        self.sessions.insert(id, (pack.id, lang.map(str::to_owned)));
        self.drop_idle(false);
        Ok(())
    }

    pub fn close(&mut self, id: SessionId) {
        if let Some((p, _)) = self.sessions.remove(&id)
            && let Some(slot) = self.engines.get_mut(p)
        {
            on!(slot, e => e.remove_session(id));
        }
        self.drop_idle(false);
    }

    pub fn set_hidden(&mut self, id: SessionId, hidden: bool) {
        if let Some((pack, _)) = self.sessions.get(&id)
            && let Some(slot) = self.engines.get_mut(pack)
        {
            on!(slot, e => e.set_hidden(id, hidden));
        }
    }

    pub fn push_i16(&mut self, id: SessionId, generation: Generation, media_time: f64, samples: &[i16]) -> Result<(), EngineError> {
        let (p, _) = self.sessions.get(&id).ok_or(EngineError::UnknownSession)?;
        let slot = self.engines.get_mut(p).ok_or(EngineError::UnknownSession)?;
        on!(slot, e => e.push_i16(id, generation, media_time, samples))
    }

    pub fn step(&mut self, now: Instant) -> Vec<CaptionEvent> {
        let mut out = Vec::new();
        for slot in self.engines.values_mut() {
            out.extend(match slot {
                Slot::Fed(e) => e.step(now),
                Slot::Live(e) => e.step(),
            });
        }
        out
    }
}

#[cfg(test)]
#[path = "router_tests.rs"]
mod tests;
