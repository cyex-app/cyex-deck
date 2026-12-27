//! Cyex caption engine core (spec "CYEX DECK - CAPTION ENGINE v1.0", stage 2 backend).
//!
//! Portable Rust: no Tauri, WebView or OS audio APIs. The app's capture side pushes
//! 16 kHz mono PCM per session; the engine gates, schedules, decodes in batches over
//! one shared model and emits stabilised caption events. Backends sit behind
//! `RecognitionBackend`; sherpa-onnx is the first one.

pub mod adapters;
pub mod agc;
pub mod any;
pub mod assets;
pub mod backend;
pub mod engine;
pub mod gate;
pub mod lean;
pub mod live;
pub mod packs;
pub mod plan;
pub mod queue;
pub mod router;
pub mod scheduler;
pub mod session;
pub mod sherpa;
pub mod stabiliser;
pub mod wire;

pub use backend::{BackendError, RecognitionBackend, SpeechDetector};
pub use engine::{Engine, EngineConfig, EngineError, Pipeline, Stats};
pub use gate::GateConfig;
pub use session::{CaptionEvent, CueKind, Generation, SessionId};

/// V118-58 The folder beside the exes where the Windows installer puts Microsoft's Visual C++ runtime
/// (app/installer/vc-runtime.ps1). Missing in other copies and with `release.ps1 -NoVcRuntime`.
pub const VC_RUNTIME_DIR: &str = "vc-runtime";
