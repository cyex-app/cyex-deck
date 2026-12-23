//! Streaming sherpa-onnx models the core backend does not configure, through the same pinned
//! online C API:
//! - Vosk/Kaldi nnet3 model folders (`am/`, `conf/`, `graph/`, `ivector/`);
//! - transducer folders that need **per-stream options**, e.g. the multilingual Nemotron 3.5
//!   model, whose language is pinned per stream with the generic option `language`.
#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Arc;

use libloading::Library;

use crate::backend::{BackendError, RecognitionBackend, SpeechDetector};
use crate::sherpa::ffi;
use crate::sherpa::{Runtime, SileroVad, VadConfig};

/// True when `dir` looks like an exported Vosk/Kaldi model folder.
pub fn is_kaldi_dir(dir: &Path) -> bool {
    dir.join("am").is_dir() && dir.join("graph").is_dir() && dir.join("conf").is_dir()
}

/// Parses `key=value` stream options (empty list = none).
pub fn parse_stream_options(items: &[String]) -> Result<Vec<(String, String)>, String> {
    items
        .iter()
        .filter(|s| !s.trim().is_empty())
        .map(|s| match s.split_once('=') {
            Some((k, v)) if !k.trim().is_empty() => Ok((k.trim().to_owned(), v.trim().to_owned())),
            _ => Err(format!("stream option {s:?}: expected key=value")),
        })
        .collect()
}

/// What the folder holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnlineKind {
    Kaldi(PathBuf),
    Transducer {
        encoder: PathBuf,
        decoder: PathBuf,
        joiner: PathBuf,
        tokens: PathBuf,
    },
}

impl OnlineKind {
    /// Kaldi folder, else a transducer folder (int8 files preferred when `int8`).
    pub fn from_dir(dir: &Path, int8: bool) -> Result<Self, BackendError> {
        if is_kaldi_dir(dir) {
            return Ok(OnlineKind::Kaldi(dir.to_path_buf()));
        }
        let mut files: Vec<String> = std::fs::read_dir(dir)
            .map_err(|e| BackendError::Model(format!("{}: {e}", dir.display())))?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".onnx"))
            .collect();
        files.sort();
        let pick = |part: &str| -> Option<PathBuf> {
            let c: Vec<&String> = files.iter().filter(|n| n.starts_with(part)).collect();
            let i8 = c.iter().find(|n| n.contains(".int8."));
            let plain = c.iter().find(|n| !n.contains(".int8."));
            (if int8 { i8.or(plain) } else { plain.or(i8) }).map(|n| dir.join(n))
        };
        match (pick("encoder"), pick("decoder"), pick("joiner")) {
            (Some(encoder), Some(decoder), Some(joiner)) => Ok(OnlineKind::Transducer {
                encoder,
                decoder,
                joiner,
                tokens: dir.join("tokens.txt"),
            }),
            _ => Err(BackendError::Model(format!(
                "{}: neither a Kaldi folder nor encoder/decoder/joiner",
                dir.display()
            ))),
        }
    }
}

type FnSetOption = unsafe extern "C" fn(*const ffi::Stream, *const c_char, *const c_char);

#[cfg(windows)]
const CAPI: &str = "sherpa-onnx-c-api.dll";
#[cfg(target_os = "linux")]
const CAPI: &str = "libsherpa-onnx-c-api.so";
#[cfg(target_os = "macos")]
const CAPI: &str = "libsherpa-onnx-c-api.dylib";

pub struct OnlineBackend {
    // Order: recognizer first, then the option symbol's library, then the API, then the runtime.
    rec: *const ffi::Recognizer,
    set_option: FnSetOption,
    _opt_lib: Library,
    options: Vec<(CString, CString)>,
    api: Arc<ffi::Api>,
    rt: Runtime,
    vad: Option<VadConfig>,
}

// SAFETY: as `SherpaBackend`.
unsafe impl Send for OnlineBackend {}

pub struct OnlineStream {
    api: Arc<ffi::Api>,
    s: *const ffi::Stream,
    /// Applied when made and after every reset (the C side forgets them on reset).
    options: Vec<(CString, CString)>,
}

// SAFETY: as `SherpaStream`.
unsafe impl Send for OnlineStream {}

impl Drop for OnlineStream {
    fn drop(&mut self) {
        // SAFETY: created by create_stream, destroyed once.
        unsafe { (self.api.destroy_stream)(self.s) }
    }
}

fn cstr(p: &Path) -> Result<CString, BackendError> {
    CString::new(p.to_string_lossy().as_bytes()).map_err(|_| BackendError::Model(format!("bad path {}", p.display())))
}

impl OnlineBackend {
    /// `rules`: endpoint rules (trailing silence without / with text, longest utterance).
    /// `options`: applied to every new stream and after every reset (e.g. `language=es`).
    pub fn new(
        runtime_dir: &Path,
        kind: &OnlineKind,
        threads: i32,
        rules: (f32, f32, f32),
        options: &[(String, String)],
        vad: Option<VadConfig>,
    ) -> Result<Self, BackendError> {
        let rt = Runtime::load(runtime_dir)?;
        let api = Arc::new(ffi::Api::load(runtime_dir).map_err(BackendError::Runtime)?);
        // SAFETY: the pinned, hash-verified library (already loaded by `Runtime`).
        let opt_lib = unsafe { Library::new(runtime_dir.join(CAPI)) }
            .map_err(|e| BackendError::Runtime(format!("{CAPI}: {e}")))?;
        // SAFETY: signature of `SherpaOnnxOnlineStreamSetOption` in the pinned 2.0.4 header.
        let set_option: FnSetOption = *unsafe { opt_lib.get::<FnSetOption>(b"SherpaOnnxOnlineStreamSetOption\0") }
            .map_err(|e| BackendError::Runtime(format!("SherpaOnnxOnlineStreamSetOption: {e}")))?;
        let null = ptr::null::<c_char>();
        let empty = CString::default();
        let provider = CString::new("cpu").unwrap_or_default();
        let method = CString::new("greedy_search").unwrap_or_default();
        let (dir, enc, dec, join, tokens) = match kind {
            OnlineKind::Kaldi(d) => (cstr(d)?, empty.clone(), empty.clone(), empty.clone(), empty.clone()),
            OnlineKind::Transducer {
                encoder,
                decoder,
                joiner,
                tokens,
            } => (empty.clone(), cstr(encoder)?, cstr(decoder)?, cstr(joiner)?, cstr(tokens)?),
        };
        let p = |s: &CString| if s.as_bytes().is_empty() { null } else { s.as_ptr() };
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
                zipformer2_ctc: ffi::OnePath { model: null },
                tokens: if tokens.as_bytes().is_empty() { empty.as_ptr() } else { tokens.as_ptr() },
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
                kaldi: ffi::OnePath { model: p(&dir) },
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
            return Err(BackendError::Model("sherpa-onnx refused the online model config".into()));
        }
        let options = options
            .iter()
            .map(|(k, v)| {
                Ok((
                    CString::new(k.as_str()).map_err(|_| BackendError::Model("bad option".into()))?,
                    CString::new(v.as_str()).map_err(|_| BackendError::Model("bad option".into()))?,
                ))
            })
            .collect::<Result<Vec<_>, BackendError>>()?;
        Ok(Self {
            rec,
            set_option,
            _opt_lib: opt_lib,
            options,
            api,
            rt,
            vad,
        })
    }

    fn apply_options(&self, st: &OnlineStream) {
        for (k, v) in &st.options {
            // SAFETY: valid stream; the C side copies key and value.
            unsafe { (self.set_option)(st.s, k.as_ptr(), v.as_ptr()) }
        }
    }

    /// The backend's options with `language` set to `lang` (added when the backend had none).
    fn options_for(&self, lang: Option<&str>) -> Vec<(CString, CString)> {
        let mut v = self.options.clone();
        if let Some(l) = lang.and_then(|l| CString::new(l).ok()) {
            match v.iter_mut().find(|(k, _)| k.as_bytes() == b"language") {
                Some(e) => e.1 = l,
                None => v.push((CString::new("language").unwrap_or_default(), l)),
            }
        }
        v
    }
}

impl Drop for OnlineBackend {
    fn drop(&mut self) {
        // SAFETY: created once, destroyed once; streams are dropped first by the engine.
        unsafe { (self.api.destroy_rec)(self.rec) }
    }
}

impl RecognitionBackend for OnlineBackend {
    type Stream = OnlineStream;

    fn sample_rate(&self) -> u32 {
        16_000
    }

    fn new_stream(&self) -> Result<OnlineStream, BackendError> {
        self.new_stream_for(None)
    }

    fn new_stream_for(&self, lang: Option<&str>) -> Result<OnlineStream, BackendError> {
        // SAFETY: valid recognizer.
        let s = unsafe { (self.api.create_stream)(self.rec) };
        if s.is_null() {
            return Err(BackendError::Stream);
        }
        let st = OnlineStream {
            api: self.api.clone(),
            s,
            options: self.options_for(lang),
        };
        self.apply_options(&st);
        Ok(st)
    }

    fn accept(&self, st: &mut OnlineStream, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let n = i32::try_from(samples.len()).unwrap_or(i32::MAX);
        // SAFETY: valid stream and slice; the C side copies.
        unsafe { (self.api.accept)(st.s, 16_000, samples.as_ptr(), n) }
    }

    fn input_finished(&self, st: &mut OnlineStream) {
        // SAFETY: valid stream.
        unsafe { (self.api.input_finished)(st.s) }
    }

    fn is_ready(&self, st: &OnlineStream) -> bool {
        // SAFETY: valid recognizer and stream.
        unsafe { (self.api.is_ready)(self.rec, st.s) != 0 }
    }

    fn decode(&self, streams: &mut [&mut OnlineStream]) {
        for s in streams.iter() {
            // SAFETY: valid recognizer and stream.
            unsafe { (self.api.decode)(self.rec, s.s) }
        }
    }

    fn text(&self, st: &OnlineStream) -> String {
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

    fn is_endpoint(&self, st: &OnlineStream) -> bool {
        // SAFETY: valid recognizer and stream.
        unsafe { (self.api.is_endpoint)(self.rec, st.s) != 0 }
    }

    fn reset(&self, st: &mut OnlineStream) {
        // SAFETY: valid recognizer and stream.
        unsafe { (self.api.reset)(self.rec, st.s) }
        self.apply_options(st);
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

    /// O1: stream options parse as key=value; an empty list means no options; junk is refused.
    #[test]
    fn o1_stream_options() {
        assert_eq!(parse_stream_options(&[]).unwrap(), vec![]);
        assert_eq!(
            parse_stream_options(&["language=es".into(), " a = b ".into()]).unwrap(),
            vec![("language".into(), "es".into()), ("a".into(), "b".into())]
        );
        assert!(parse_stream_options(&["language".into()]).is_err());
        assert!(parse_stream_options(&["=x".into()]).is_err());
    }

    /// Transducer folders are found with int8 preferred when asked.
    #[test]
    fn transducer_folder_detection() {
        let base = std::env::temp_dir().join(format!("cyex-online-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        for f in ["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"] {
            std::fs::write(base.join(f), b"x").unwrap();
        }
        match OnlineKind::from_dir(&base, true).unwrap() {
            OnlineKind::Transducer { encoder, .. } => assert!(encoder.ends_with("encoder.int8.onnx")),
            k => panic!("{k:?}"),
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
