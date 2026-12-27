//! Captions pass 4: one backend type over the three families a pack can use (`packs::Setup`),
//! and the engine set-up of each pack. The worker runs one `Engine<AnyBackend>` per pack.

use std::path::Path;
use std::time::Duration;

use crate::adapters::offline::{OfflineBackend, OfflineKind, OfflineModel, OfflineStream};
use crate::adapters::online::{OnlineBackend, OnlineKind, OnlineStream};
use crate::backend::{BackendError, RecognitionBackend, SpeechDetector};
use crate::engine::{EngineConfig, Pipeline};
use crate::gate::GateConfig;
use crate::packs::{self, Pack, Setup};
use crate::sherpa::{ModelConfig, ModelKind, Runtime, SherpaBackend, SherpaStream, VadConfig};

pub enum AnyBackend {
    Core(SherpaBackend),
    Online(OnlineBackend),
    Offline(OfflineBackend),
}

pub enum AnyStream {
    Core(SherpaStream),
    Online(OnlineStream),
    Offline(OfflineStream),
}

/// Engine settings for a pack: gated (600/1200 ms, Silero 0.35) or raw as measured in pass 3;
/// batching off (Q09); the router unloads packs, not the engine's idle timer.
pub fn config(p: &Pack) -> EngineConfig {
    EngineConfig {
        pipeline: if p.gated { Pipeline::Gated(GateConfig::DEFAULT) } else { Pipeline::Raw },
        max_batch: 1,
        idle_unload: Duration::from_secs(24 * 3_600),
        ..EngineConfig::default()
    }
}

/// Loads a pack's model (files must already be verified).
pub fn load(root: &Path, p: &Pack) -> Result<AnyBackend, BackendError> {
    let rt_dir = root.join(packs::RUNTIME_DIR);
    let used = packs::installed(root, p);
    let dir = root.join(used.dir);
    let cpu_config = used.cpu_config.map(|f| dir.join(f));
    let vad = VadConfig {
        model: root.join(packs::VAD),
        threshold: 0.35,
        min_silence: 0.25,
        min_speech: 0.1,
        cpu_config: cpu_config.clone(),
    };
    let (encoder, decoder, joiner, tokens) = (dir.join(p.encoder), dir.join(p.decoder), dir.join(p.joiner), dir.join(p.tokens));
    Ok(match p.setup {
        Setup::Transducer => {
            let mut m = ModelConfig::new(ModelKind::Transducer { encoder, decoder, joiner }, tokens);
            m.cpu_config = cpu_config;
            AnyBackend::Core(SherpaBackend::new(Runtime::load(&rt_dir)?, &m, Some(vad))?)
        }
        Setup::PerStreamLanguage => {
            let kind = OnlineKind::Transducer { encoder, decoder, joiner, tokens };
            AnyBackend::Online(OnlineBackend::new(&rt_dir, &kind, 1, (2.4, 0.8, 20.0), &[], Some(vad))?)
        }
        Setup::Segments { min_chars, model_type, .. } => {
            let m = OfflineModel {
                kind: OfflineKind::Transducer { encoder, decoder, joiner },
                tokens,
                threads: 1,
                language: String::new(),
                itn: true,
                speech_events_only: false,
                min_chars,
                model_type: model_type.to_owned(),
                cpu_config,
            };
            let seg = p.setup.segments().unwrap_or_default();
            AnyBackend::Offline(OfflineBackend::new(&rt_dir, &m, Some(vad), seg)?)
        }
        // The router gives these to `live`.
        Setup::Live => return Err(BackendError::Model(format!("{} has an engine of its own", p.id))),
    })
}

macro_rules! each {
    ($self:expr, $b:ident => $e:expr) => {
        match $self {
            AnyBackend::Core($b) => $e,
            AnyBackend::Online($b) => $e,
            AnyBackend::Offline($b) => $e,
        }
    };
}

macro_rules! pair {
    ($self:expr, $st:expr, $b:ident, $s:ident => $e:expr, $none:expr) => {
        match ($self, $st) {
            (AnyBackend::Core($b), AnyStream::Core($s)) => $e,
            (AnyBackend::Online($b), AnyStream::Online($s)) => $e,
            (AnyBackend::Offline($b), AnyStream::Offline($s)) => $e,
            _ => $none,
        }
    };
}

impl RecognitionBackend for AnyBackend {
    type Stream = AnyStream;

    fn sample_rate(&self) -> u32 {
        each!(self, b => b.sample_rate())
    }

    fn new_stream(&self) -> Result<AnyStream, BackendError> {
        self.new_stream_for(None)
    }

    fn new_stream_for(&self, lang: Option<&str>) -> Result<AnyStream, BackendError> {
        Ok(match self {
            AnyBackend::Core(b) => AnyStream::Core(b.new_stream_for(lang)?),
            AnyBackend::Online(b) => AnyStream::Online(b.new_stream_for(lang)?),
            AnyBackend::Offline(b) => AnyStream::Offline(b.new_stream_for(lang)?),
        })
    }

    fn accept(&self, st: &mut AnyStream, samples: &[f32]) {
        pair!(self, st, b, s => b.accept(s, samples), ())
    }

    fn input_finished(&self, st: &mut AnyStream) {
        pair!(self, st, b, s => b.input_finished(s), ())
    }

    fn ready_hidden(&self, st: &AnyStream) -> bool {
        pair!(self, st, b, s => b.ready_hidden(s), false)
    }

    fn is_ready(&self, st: &AnyStream) -> bool {
        pair!(self, st, b, s => b.is_ready(s), false)
    }

    fn decode(&self, streams: &mut [&mut AnyStream]) {
        // Batch 1 in every pack (Q09): one call per stream keeps this simple and exact.
        for st in streams.iter_mut() {
            pair!(self, &mut **st, b, s => b.decode(&mut [s]), ())
        }
    }

    fn text(&self, st: &AnyStream) -> String {
        pair!(self, st, b, s => b.text(s), String::new())
    }

    fn is_endpoint(&self, st: &AnyStream) -> bool {
        pair!(self, st, b, s => b.is_endpoint(s), false)
    }

    fn reset(&self, st: &mut AnyStream) {
        pair!(self, st, b, s => b.reset(s), ())
    }

    fn speech_detector(&self) -> Result<Box<dyn SpeechDetector>, BackendError> {
        each!(self, b => b.speech_detector())
    }
}
