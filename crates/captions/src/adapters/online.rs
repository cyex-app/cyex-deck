//! Streaming sherpa-onnx models the core backend does not configure: Vosk/Kaldi nnet3 model
//! folders (`am/`, `conf/`, `graph/`, `ivector/`), through the same pinned online C API.
#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char};
use std::path::Path;
use std::ptr;
use std::sync::Arc;

use crate::backend::{BackendError, RecognitionBackend, SpeechDetector};
use crate::sherpa::ffi;
use crate::sherpa::{Runtime, SileroVad, VadConfig};

/// True when `dir` looks like an exported Vosk/Kaldi model folder.
pub fn is_kaldi_dir(dir: &Path) -> bool {
    dir.join("am").is_dir() && dir.join("graph").is_dir() && dir.join("conf").is_dir()
}

pub struct KaldiBackend {
    rec: *const ffi::Recognizer,
    api: Arc<ffi::Api>,
    rt: Runtime,
    vad: Option<VadConfig>,
}

// SAFETY: as `SherpaBackend`.
unsafe impl Send for KaldiBackend {}

pub struct KaldiStream {
    api: Arc<ffi::Api>,
    s: *const ffi::Stream,
}

// SAFETY: as `SherpaStream`.
unsafe impl Send for KaldiStream {}

impl Drop for KaldiStream {
    fn drop(&mut self) {
        // SAFETY: created by create_stream, destroyed once.
        unsafe { (self.api.destroy_stream)(self.s) }
    }
}

impl KaldiBackend {
    /// `rule*` are the endpoint rules (trailing silence without / with text, longest utterance).
    pub fn new(
        runtime_dir: &Path,
        model_dir: &Path,
        threads: i32,
        rules: (f32, f32, f32),
        vad: Option<VadConfig>,
    ) -> Result<Self, BackendError> {
        if !is_kaldi_dir(model_dir) {
            return Err(BackendError::Model(format!("{}: not a Kaldi model folder", model_dir.display())));
        }
        let rt = Runtime::load(runtime_dir)?;
        let api = Arc::new(ffi::Api::load(runtime_dir).map_err(BackendError::Runtime)?);
        let null = ptr::null::<c_char>();
        let dir = CString::new(model_dir.to_string_lossy().as_bytes())
            .map_err(|_| BackendError::Model("bad path".into()))?;
        let provider = CString::new("cpu").unwrap_or_default();
        let method = CString::new("greedy_search").unwrap_or_default();
        let empty = CString::default();
        let cfg = ffi::OnlineRecognizerCfg {
            feat: ffi::FeatureCfg {
                sample_rate: 16_000,
                feature_dim: 80,
            },
            model: ffi::OnlineModelCfg {
                transducer: ffi::TransducerCfg {
                    encoder: null,
                    decoder: null,
                    joiner: null,
                },
                paraformer: ffi::TwoPaths {
                    encoder: null,
                    decoder: null,
                },
                zipformer2_ctc: ffi::OnePath { model: null },
                tokens: empty.as_ptr(),
                num_threads: threads.max(1),
                provider: provider.as_ptr(),
                debug: 0,
                model_type: empty.as_ptr(),
                modeling_unit: null,
                bpe_vocab: null,
                tokens_buf: null,
                tokens_buf_size: 0,
                nemo_ctc: ffi::OnePath { model: null },
                t_one_ctc: ffi::OnePath { model: null },
                kaldi: ffi::OnePath { model: dir.as_ptr() },
            },
            decoding_method: method.as_ptr(),
            max_active_paths: 4,
            enable_endpoint: 1,
            rule1_min_trailing_silence: rules.0,
            rule2_min_trailing_silence: rules.1,
            rule3_min_utterance_length: rules.2,
            hotwords_file: null,
            hotwords_score: 0.0,
            ctc_fst: ffi::CtcFstCfg {
                graph: null,
                max_active: 0,
            },
            rule_fsts: null,
            rule_fars: null,
            blank_penalty: 0.0,
            hotwords_buf: null,
            hotwords_buf_size: 0,
            hr: ffi::HomophoneCfg {
                dict_dir: null,
                lexicon: null,
                rule_fsts: null,
            },
        };
        // SAFETY: `cfg` and its strings live until the call returns.
        let rec = unsafe { (api.create_rec)(&cfg) };
        if rec.is_null() {
            return Err(BackendError::Model("sherpa-onnx refused the Kaldi model config".into()));
        }
        Ok(Self { rec, api, rt, vad })
    }
}

impl Drop for KaldiBackend {
    fn drop(&mut self) {
        // SAFETY: created once, destroyed once; streams are dropped first by the engine.
        unsafe { (self.api.destroy_rec)(self.rec) }
    }
}

impl RecognitionBackend for KaldiBackend {
    type Stream = KaldiStream;

    fn sample_rate(&self) -> u32 {
        16_000
    }

    fn new_stream(&self) -> Result<KaldiStream, BackendError> {
        // SAFETY: valid recognizer.
        let s = unsafe { (self.api.create_stream)(self.rec) };
        if s.is_null() {
            return Err(BackendError::Stream);
        }
        Ok(KaldiStream {
            api: self.api.clone(),
            s,
        })
    }

    fn accept(&self, st: &mut KaldiStream, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let n = i32::try_from(samples.len()).unwrap_or(i32::MAX);
        // SAFETY: valid stream and slice; the C side copies.
        unsafe { (self.api.accept)(st.s, 16_000, samples.as_ptr(), n) }
    }

    fn input_finished(&self, st: &mut KaldiStream) {
        // SAFETY: valid stream.
        unsafe { (self.api.input_finished)(st.s) }
    }

    fn is_ready(&self, st: &KaldiStream) -> bool {
        // SAFETY: valid recognizer and stream.
        unsafe { (self.api.is_ready)(self.rec, st.s) != 0 }
    }

    fn decode(&self, streams: &mut [&mut KaldiStream]) {
        for s in streams.iter() {
            // SAFETY: valid recognizer and stream.
            unsafe { (self.api.decode)(self.rec, s.s) }
        }
    }

    fn text(&self, st: &KaldiStream) -> String {
        // SAFETY: the result is read, copied and destroyed here.
        unsafe {
            let r = (self.api.get_result)(self.rec, st.s);
            if r.is_null() {
                return String::new();
            }
            let t = if (*r).text.is_null() {
                String::new()
            } else {
                CStr::from_ptr((*r).text).to_string_lossy().into_owned()
            };
            (self.api.destroy_result)(r);
            t
        }
    }

    fn is_endpoint(&self, st: &KaldiStream) -> bool {
        // SAFETY: valid recognizer and stream.
        unsafe { (self.api.is_endpoint)(self.rec, st.s) != 0 }
    }

    fn reset(&self, st: &mut KaldiStream) {
        // SAFETY: valid recognizer and stream.
        unsafe { (self.api.reset)(self.rec, st.s) }
    }

    fn speech_detector(&self) -> Result<Box<dyn SpeechDetector>, BackendError> {
        let Some(v) = &self.vad else {
            return Err(BackendError::Model("no VAD model configured".into()));
        };
        Ok(Box::new(SileroVad::new(&self.rt, v)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K1/K2: a Kaldi folder is recognised by am/, conf/ and graph/; anything else is not.
    #[test]
    fn k1_k2_kaldi_folder_detection() {
        let base = std::env::temp_dir().join(format!("cyex-kaldi-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("am")).unwrap();
        std::fs::create_dir_all(base.join("graph")).unwrap();
        assert!(!is_kaldi_dir(&base), "conf/ missing");
        std::fs::create_dir_all(base.join("conf")).unwrap();
        assert!(is_kaldi_dir(&base));
        let _ = std::fs::remove_dir_all(&base);
    }
}
