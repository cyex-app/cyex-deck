//! One backend type for the bench over every candidate family (pass 2): the core sherpa
//! streaming backend, non-streaming models on VAD segments, Vosk/Kaldi streaming.

use cyex_captions::any;
use cyex_captions::adapters::offline::{OfflineBackend, OfflineStream};
use cyex_captions::adapters::online::{OnlineBackend, OnlineStream};
use cyex_captions::sherpa::{SherpaBackend, SherpaStream};
use cyex_captions::{BackendError, RecognitionBackend, SpeechDetector};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Core streaming backend (transducer / CTC folders).
    Sherpa,
    /// Non-streaming model on the gate's segments.
    Offline,
    /// Generic online backend: Vosk/Kaldi folder, or a transducer that needs per-stream options.
    Kaldi,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "sherpa" => Some(Kind::Sherpa),
            "sherpa-offline" | "offline" => Some(Kind::Offline),
            "sherpa-kaldi" | "kaldi" | "sherpa-online" | "online" => Some(Kind::Kaldi),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Sherpa => "sherpa",
            Kind::Offline => "sherpa-offline",
            Kind::Kaldi => "sherpa-kaldi",
        }
    }
}

pub enum Inner {
    Sherpa(SherpaBackend),
    Offline(OfflineBackend),
    Kaldi(OnlineBackend),
    /// A pack of the app, loaded as its worker does (`--pack ID`).
    Pack(any::AnyBackend),
}

/// A candidate backend. `always_speech` replaces the VAD with a detector that always says
/// speech, so the gate only skips digital silence (stage 1) and the hangover still ends
/// utterances (pass-2 option `--vad none`).
pub struct AnyBackend {
    pub inner: Inner,
    pub always_speech: bool,
}

struct AlwaysSpeech;

impl SpeechDetector for AlwaysSpeech {
    fn accept(&mut self, _: &[f32]) -> bool {
        true
    }
    fn reset(&mut self) {}
}

pub enum AnyStream {
    Sherpa(SherpaStream),
    Offline(OfflineStream),
    Kaldi(OnlineStream),
    Pack(any::AnyStream),
}

impl AnyBackend {
    /// (decode calls, audio seconds decoded) of the segment path; None for streaming.
    pub fn segment_work(&self) -> Option<(u64, f64)> {
        match &self.inner {
            Inner::Offline(b) | Inner::Pack(any::AnyBackend::Offline(b)) => Some(*b.work.borrow()),
            _ => None,
        }
    }
}

macro_rules! each {
    ($self:expr, $st:expr, $b:ident, $s:ident => $e:expr, $default:expr) => {
        match (&$self.inner, $st) {
            (Inner::Sherpa($b), AnyStream::Sherpa($s)) => $e,
            (Inner::Offline($b), AnyStream::Offline($s)) => $e,
            (Inner::Kaldi($b), AnyStream::Kaldi($s)) => $e,
            (Inner::Pack($b), AnyStream::Pack($s)) => $e,
            _ => $default,
        }
    };
}

impl AnyBackend {
    /// Segment path: decoded segments per event label, "label: kept/dropped" (None for streaming).
    pub fn event_counts(&self) -> Option<String> {
        match &self.inner {
            Inner::Offline(b) | Inner::Pack(any::AnyBackend::Offline(b)) => Some(
                b.event_counts
                    .borrow()
                    .iter()
                    .map(|(k, (a, d))| format!("{}: {a}/{d}", if k.is_empty() { "-" } else { k }))
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            _ => None,
        }
    }
}

impl RecognitionBackend for AnyBackend {
    type Stream = AnyStream;

    fn sample_rate(&self) -> u32 {
        16_000
    }

    fn new_stream(&self) -> Result<AnyStream, BackendError> {
        Ok(match &self.inner {
            Inner::Sherpa(b) => AnyStream::Sherpa(b.new_stream()?),
            Inner::Offline(b) => AnyStream::Offline(b.new_stream()?),
            Inner::Kaldi(b) => AnyStream::Kaldi(b.new_stream()?),
            Inner::Pack(b) => AnyStream::Pack(b.new_stream()?),
        })
    }

    fn accept(&self, st: &mut AnyStream, samples: &[f32]) {
        each!(self, st, b, s => b.accept(s, samples), ())
    }

    fn input_finished(&self, st: &mut AnyStream) {
        each!(self, st, b, s => b.input_finished(s), ())
    }

    fn is_ready(&self, st: &AnyStream) -> bool {
        each!(self, st, b, s => b.is_ready(s), false)
    }

    fn decode(&self, streams: &mut [&mut AnyStream]) {
        match &self.inner {
            Inner::Sherpa(b) => {
                let mut v: Vec<&mut SherpaStream> = streams
                    .iter_mut()
                    .filter_map(|s| match &mut **s {
                        AnyStream::Sherpa(x) => Some(x),
                        _ => None,
                    })
                    .collect();
                b.decode(&mut v);
            }
            Inner::Offline(b) => {
                let mut v: Vec<&mut OfflineStream> = streams
                    .iter_mut()
                    .filter_map(|s| match &mut **s {
                        AnyStream::Offline(x) => Some(x),
                        _ => None,
                    })
                    .collect();
                b.decode(&mut v);
            }
            Inner::Kaldi(b) => {
                let mut v: Vec<&mut OnlineStream> = streams
                    .iter_mut()
                    .filter_map(|s| match &mut **s {
                        AnyStream::Kaldi(x) => Some(x),
                        _ => None,
                    })
                    .collect();
                b.decode(&mut v);
            }
            Inner::Pack(b) => {
                let mut v: Vec<&mut any::AnyStream> = streams
                    .iter_mut()
                    .filter_map(|s| match &mut **s {
                        AnyStream::Pack(x) => Some(x),
                        _ => None,
                    })
                    .collect();
                b.decode(&mut v);
            }
        }
    }

    fn text(&self, st: &AnyStream) -> String {
        each!(self, st, b, s => b.text(s), String::new())
    }

    fn is_endpoint(&self, st: &AnyStream) -> bool {
        each!(self, st, b, s => b.is_endpoint(s), false)
    }

    fn reset(&self, st: &mut AnyStream) {
        each!(self, st, b, s => b.reset(s), ())
    }

    fn speech_detector(&self) -> Result<Box<dyn SpeechDetector>, BackendError> {
        if self.always_speech {
            return Ok(Box::new(AlwaysSpeech));
        }
        match &self.inner {
            Inner::Sherpa(b) => b.speech_detector(),
            Inner::Offline(b) => b.speech_detector(),
            Inner::Kaldi(b) => b.speech_detector(),
            Inner::Pack(b) => b.speech_detector(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B1 (part): backend kind names round-trip and unknown names are refused.
    #[test]
    fn b1_kind_parse() {
        for k in [Kind::Sherpa, Kind::Offline, Kind::Kaldi] {
            assert_eq!(Kind::parse(k.name()), Some(k));
        }
        assert_eq!(Kind::parse("whisper.cpp"), None);
    }
}
