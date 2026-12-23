//! Backend adapters added in captions pass 2 as benchmark candidates (see
//! `tests/captions/pass2-models-plan.md`). Each one implements `RecognitionBackend`, so the
//! engine, gate and stabiliser are unchanged.
//!
//! - `shaper`: wraps any backend; feeds a short silence primer and fades in the first
//!   samples of every fresh or reset stream (sentence-beginning experiments).
//! - `segment` + `offline`: a non-streaming sherpa-onnx model (SenseVoice, offline
//!   zipformer, Whisper as the reference) run on the gate's speech segments.
//! - `online`: a streaming sherpa-onnx model family the core backend does not configure
//!   (Vosk/Kaldi model folders).

pub mod offline;
pub mod online;
pub mod segment;
pub mod shaper;
