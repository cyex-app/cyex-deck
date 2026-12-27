//! sherpa-onnx backend: streaming transducer / CTC models and the Silero VAD, through
//! the C API loaded at run time (`ffi`). Windows x64 uses the prebuilt
//! `sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib` DLLs; Linux needs the
//! matching `libsherpa-onnx-c-api.so` + `libonnxruntime.so` of the same version.
#![allow(unsafe_code)]

pub mod ffi;

use std::ffi::{CStr, CString, c_char};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Arc;

use crate::backend::{BackendError, RecognitionBackend, SpeechDetector};

/// Which model family a folder holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelKind {
    Transducer {
        encoder: PathBuf,
        decoder: PathBuf,
        joiner: PathBuf,
    },
    Zipformer2Ctc {
        model: PathBuf,
    },
    NemoCtc {
        model: PathBuf,
    },
}

#[derive(Clone, Debug)]
pub struct ModelConfig {
    pub kind: ModelKind,
    pub tokens: PathBuf,
    /// ONNX Runtime intra-op threads for this recognizer. 1 by default (spec 10.6).
    pub threads: i32,
    pub endpoint: bool,
    /// Trailing silence (s) that ends an utterance with no text yet / with text.
    pub rule1_silence: f32,
    pub rule2_silence: f32,
    /// Longest utterance (s) before a forced final.
    pub rule3_length: f32,
    pub modeling_unit: Option<String>,
    pub bpe_vocab: Option<PathBuf>,
    /// ONNX Runtime options for the CPU provider (`provider`).
    pub cpu_config: Option<PathBuf>,
}

impl ModelConfig {
    pub fn new(kind: ModelKind, tokens: PathBuf) -> Self {
        Self {
            kind,
            tokens,
            threads: 1,
            endpoint: true,
            rule1_silence: 2.4,
            rule2_silence: 0.8,
            rule3_length: 20.0,
            modeling_unit: None,
            bpe_vocab: None,
            cpu_config: None,
        }
    }

    /// Finds the model files in a sherpa-onnx model folder. Prefers int8 files when
    /// `int8` is set and they exist.
    pub fn from_dir(dir: &Path, int8: bool) -> Result<Self, BackendError> {
        let files: Vec<String> = std::fs::read_dir(dir)
            .map_err(|e| BackendError::Model(format!("{}: {e}", dir.display())))?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".onnx"))
            .collect();
        let pick = |part: &str| -> Option<PathBuf> {
            let mut c: Vec<&String> = files.iter().filter(|n| n.starts_with(part)).collect();
            c.sort();
            let want_int8 = c.iter().find(|n| n.contains(".int8."));
            let plain = c.iter().find(|n| !n.contains(".int8."));
            let chosen = if int8 {
                want_int8.or(plain)
            } else {
                plain.or(want_int8)
            };
            chosen.map(|n| dir.join(n))
        };
        let tokens = dir.join("tokens.txt");
        if !tokens.is_file() {
            return Err(BackendError::Model(format!("{}: no tokens.txt", dir.display())));
        }
        let kind = match (pick("encoder"), pick("decoder"), pick("joiner")) {
            (Some(encoder), Some(decoder), Some(joiner)) => ModelKind::Transducer {
                encoder,
                decoder,
                joiner,
            },
            _ => match pick("model") {
                Some(model) => ModelKind::Zipformer2Ctc { model },
                None => {
                    return Err(BackendError::Model(format!(
                        "{}: no encoder/decoder/joiner or model.onnx",
                        dir.display()
                    )));
                }
            },
        };
        Ok(Self::new(kind, tokens))
    }

    /// Every file the recognizer reads (for hashing and the manifest).
    pub fn files(&self) -> Vec<PathBuf> {
        let mut v = match &self.kind {
            ModelKind::Transducer {
                encoder,
                decoder,
                joiner,
            } => {
                vec![encoder.clone(), decoder.clone(), joiner.clone()]
            }
            ModelKind::Zipformer2Ctc { model } | ModelKind::NemoCtc { model } => {
                vec![model.clone()]
            }
        };
        v.push(self.tokens.clone());
        v
    }
}

/// Settings of the Silero VAD used by stage 2 of the gate.
#[derive(Clone, Debug)]
pub struct VadConfig {
    pub model: PathBuf,
    pub threshold: f32,
    pub min_silence: f32,
    pub min_speech: f32,
    /// ONNX Runtime options for the CPU provider (`provider`).
    pub cpu_config: Option<PathBuf>,
}

fn cstr(p: &Path) -> Result<CString, BackendError> {
    CString::new(p.to_string_lossy().as_bytes())
        .map_err(|_| BackendError::Model(format!("bad path {}", p.display())))
}

/// sherpa-onnx's provider string: the CPU, with a file of session options (`cpu:<file>`) if given.
/// The runtime ends the process when it can't read that file, so it must be there (pinned).
pub(crate) fn provider(cpu_config: Option<&Path>) -> Result<CString, BackendError> {
    let Some(f) = cpu_config else { return Ok(cs("cpu")) };
    if !f.is_file() {
        return Err(BackendError::Model(format!("{}: missing", f.display())));
    }
    let mut s = b"cpu:".to_vec();
    s.extend_from_slice(cstr(f)?.as_bytes());
    CString::new(s).map_err(|_| BackendError::Model(format!("bad path {}", f.display())))
}

fn cs(s: &str) -> CString {
    CString::new(s).unwrap_or_default()
}

/// The loaded runtime (DLLs). Shared by the recognizer and every VAD.
#[derive(Clone)]
pub struct Runtime(Arc<ffi::Api>);

impl Runtime {
    pub fn load(dir: &Path) -> Result<Self, BackendError> {
        ffi::Api::load(dir)
            .map(|a| Self(Arc::new(a)))
            .map_err(BackendError::Runtime)
    }

    pub fn version(&self) -> &str {
        &self.0.version
    }
}

/// One loaded model. Dropping it frees the weights.
pub struct SherpaBackend {
    rt: Runtime,
    rec: *const ffi::Recognizer,
    vad: Option<VadConfig>,
}

// SAFETY: the recognizer is immutable after creation and only ever used from the
// thread that owns the backend (the engine is single-threaded); moving it between
// threads is fine.
unsafe impl Send for SherpaBackend {}

impl SherpaBackend {
    pub fn new(rt: Runtime, m: &ModelConfig, vad: Option<VadConfig>) -> Result<Self, BackendError> {
        let null = ptr::null::<c_char>();
        let (enc, dec, join, ctc, nemo);
        let empty = cs("");
        match &m.kind {
            ModelKind::Transducer {
                encoder,
                decoder,
                joiner,
            } => {
                enc = cstr(encoder)?;
                dec = cstr(decoder)?;
                join = cstr(joiner)?;
                ctc = cs("");
                nemo = cs("");
            }
            ModelKind::Zipformer2Ctc { model } => {
                enc = cs("");
                dec = cs("");
                join = cs("");
                ctc = cstr(model)?;
                nemo = cs("");
            }
            ModelKind::NemoCtc { model } => {
                enc = cs("");
                dec = cs("");
                join = cs("");
                ctc = cs("");
                nemo = cstr(model)?;
            }
        }
        let tokens = cstr(&m.tokens)?;
        let provider = provider(m.cpu_config.as_deref())?;
        let method = cs("greedy_search");
        let unit = cs(m.modeling_unit.as_deref().unwrap_or(""));
        let bpe = match &m.bpe_vocab {
            Some(p) => cstr(p)?,
            None => cs(""),
        };
        let p = |c: &CString| if c.as_bytes().is_empty() { null } else { c.as_ptr() };
        let cfg = ffi::OnlineRecognizerCfg {
            feat: ffi::FeatureCfg {
                sample_rate: 16_000,
                feature_dim: 80,
            },
            model: ffi::OnlineModelCfg {
                transducer: ffi::TransducerCfg {
                    encoder: p(&enc),
                    decoder: p(&dec),
                    joiner: p(&join),
                },
                paraformer: ffi::TwoPaths {
                    encoder: null,
                    decoder: null,
                },
                zipformer2_ctc: ffi::OnePath { model: p(&ctc) },
                tokens: tokens.as_ptr(),
                num_threads: m.threads.max(1),
                provider: provider.as_ptr(),
                debug: 0,
                model_type: empty.as_ptr(),
                modeling_unit: p(&unit),
                bpe_vocab: p(&bpe),
                tokens_buf: null,
                tokens_buf_size: 0,
                nemo_ctc: ffi::OnePath { model: p(&nemo) },
                t_one_ctc: ffi::OnePath { model: null },
                kaldi: ffi::OnePath { model: null },
            },
            decoding_method: method.as_ptr(),
            max_active_paths: 4,
            enable_endpoint: i32::from(m.endpoint),
            rule1_min_trailing_silence: m.rule1_silence,
            rule2_min_trailing_silence: m.rule2_silence,
            rule3_min_utterance_length: m.rule3_length,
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
        // SAFETY: `cfg` and every string it points to live until the call returns;
        // the C side copies what it keeps.
        let rec = unsafe { (rt.0.create_rec)(&cfg) };
        if rec.is_null() {
            return Err(BackendError::Model("sherpa-onnx refused the model config".into()));
        }
        Ok(Self { rt, rec, vad })
    }

    pub fn runtime(&self) -> &Runtime {
        &self.rt
    }
}

impl Drop for SherpaBackend {
    fn drop(&mut self) {
        // SAFETY: created by create_rec, destroyed once. Streams hold their own
        // pointer to the recognizer, so the engine drops all streams first.
        unsafe { (self.rt.0.destroy_rec)(self.rec) }
    }
}

pub struct SherpaStream {
    api: Arc<ffi::Api>,
    s: *const ffi::Stream,
}

// SAFETY: see `SherpaBackend`.
unsafe impl Send for SherpaStream {}

impl Drop for SherpaStream {
    fn drop(&mut self) {
        // SAFETY: created by create_stream, destroyed once.
        unsafe { (self.api.destroy_stream)(self.s) }
    }
}

impl RecognitionBackend for SherpaBackend {
    type Stream = SherpaStream;

    fn sample_rate(&self) -> u32 {
        16_000
    }

    fn new_stream(&self) -> Result<SherpaStream, BackendError> {
        // SAFETY: valid recognizer.
        let s = unsafe { (self.rt.0.create_stream)(self.rec) };
        if s.is_null() {
            return Err(BackendError::Stream);
        }
        Ok(SherpaStream {
            api: self.rt.0.clone(),
            s,
        })
    }

    fn accept(&self, st: &mut SherpaStream, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let n = i32::try_from(samples.len()).unwrap_or(i32::MAX);
        // SAFETY: the slice is valid for `n` floats; the C side copies them.
        unsafe { (self.rt.0.accept)(st.s, 16_000, samples.as_ptr(), n) }
    }

    fn input_finished(&self, st: &mut SherpaStream) {
        // SAFETY: valid stream.
        unsafe { (self.rt.0.input_finished)(st.s) }
    }

    fn is_ready(&self, st: &SherpaStream) -> bool {
        // SAFETY: valid recognizer and stream.
        unsafe { (self.rt.0.is_ready)(self.rec, st.s) != 0 }
    }

    fn decode(&self, streams: &mut [&mut SherpaStream]) {
        match streams.len() {
            0 => {}
            // SAFETY: valid recognizer and stream.
            1 => unsafe { (self.rt.0.decode)(self.rec, streams[0].s) },
            n => {
                let ptrs: Vec<*const ffi::Stream> = streams.iter().map(|s| s.s).collect();
                // SAFETY: `ptrs` holds `n` valid, distinct streams of this recognizer.
                unsafe { (self.rt.0.decode_many)(self.rec, ptrs.as_ptr(), n as i32) }
            }
        }
    }

    fn text(&self, st: &SherpaStream) -> String {
        // SAFETY: the result is read, copied and destroyed here.
        unsafe {
            let r = (self.rt.0.get_result)(self.rec, st.s);
            if r.is_null() {
                return String::new();
            }
            let t = if (*r).text.is_null() {
                String::new()
            } else {
                CStr::from_ptr((*r).text).to_string_lossy().into_owned()
            };
            (self.rt.0.destroy_result)(r);
            t
        }
    }

    fn is_endpoint(&self, st: &SherpaStream) -> bool {
        // SAFETY: valid recognizer and stream.
        unsafe { (self.rt.0.is_endpoint)(self.rec, st.s) != 0 }
    }

    fn reset(&self, st: &mut SherpaStream) {
        // SAFETY: valid recognizer and stream.
        unsafe { (self.rt.0.reset)(self.rec, st.s) }
    }

    fn speech_detector(&self) -> Result<Box<dyn SpeechDetector>, BackendError> {
        let Some(v) = &self.vad else {
            return Err(BackendError::Model("no VAD model configured".into()));
        };
        Ok(Box::new(SileroVad::new(&self.rt, v)?))
    }
}

/// Silero VAD (stage 2). Its segment queue is drained on every call so it never grows.
pub struct SileroVad {
    api: Arc<ffi::Api>,
    v: *const ffi::Vad,
}

// SAFETY: see `SherpaBackend`.
unsafe impl Send for SileroVad {}

const DETECTOR_SECONDS: f32 = 2.0;

#[test]
fn detector_history_fits_per_stream_budget() {
    let bytes = (DETECTOR_SECONDS * 16_000.0) as usize * std::mem::size_of::<f32>();
    assert!((16_000 * 4..=128_000).contains(&bytes));
}

impl SileroVad {
    pub fn new(rt: &Runtime, c: &VadConfig) -> Result<Self, BackendError> {
        let model = cstr(&c.model)?;
        let provider = provider(c.cpu_config.as_deref())?;
        let null = ptr::null::<c_char>();
        let cfg = ffi::VadCfg {
            silero: ffi::VadNetCfg {
                model: model.as_ptr(),
                threshold: c.threshold,
                min_silence_duration: c.min_silence,
                min_speech_duration: c.min_speech,
                window_size: 512,
                max_speech_duration: 20.0,
            },
            sample_rate: 16_000,
            num_threads: 1,
            provider: provider.as_ptr(),
            debug: 0,
            ten: ffi::VadNetCfg {
                model: null,
                threshold: 0.5,
                min_silence_duration: 0.5,
                min_speech_duration: 0.25,
                window_size: 256,
                max_speech_duration: 20.0,
            },
        };
        // SAFETY: as for the recognizer. Only the detection flag is consumed.
        let v = unsafe { (rt.0.create_vad)(&cfg, DETECTOR_SECONDS) };
        if v.is_null() {
            return Err(BackendError::Model("sherpa-onnx refused the VAD config".into()));
        }
        Ok(Self { api: rt.0.clone(), v })
    }
}

impl SpeechDetector for SileroVad {
    fn accept(&mut self, samples: &[f32]) -> bool {
        let n = i32::try_from(samples.len()).unwrap_or(i32::MAX);
        // SAFETY: valid detector and slice.
        unsafe {
            (self.api.vad_accept)(self.v, samples.as_ptr(), n);
            while (self.api.vad_empty)(self.v) == 0 {
                (self.api.vad_pop)(self.v);
            }
            (self.api.vad_detected)(self.v) != 0
        }
    }

    fn reset(&mut self) {
        // SAFETY: valid detector.
        unsafe { (self.api.vad_reset)(self.v) }
    }
}

impl Drop for SileroVad {
    fn drop(&mut self) {
        // SAFETY: created once, destroyed once.
        unsafe { (self.api.destroy_vad)(self.v) }
    }
}
