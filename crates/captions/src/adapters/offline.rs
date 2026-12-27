//! Non-streaming sherpa-onnx models (SenseVoice, offline zipformer transducer, Whisper as
//! the reference) on speech segments, through the offline C API of the pinned sherpa-onnx
//! 2.0.4. Struct layouts mirror `c-api.h` of that version exactly (the core runtime refuses
//! any other version string before this file's symbols are used).
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char};
use std::path::{Path, PathBuf};
use std::ptr;

use libloading::Library;

use super::segment::{SegConfig, Segment};
use crate::backend::{BackendError, RecognitionBackend, SpeechDetector};
use crate::sherpa::{Runtime, SileroVad, VadConfig};

type P = *const c_char;

#[repr(C)]
struct Feat {
    sample_rate: i32,
    feature_dim: i32,
}
#[repr(C)]
struct Three {
    a: P,
    b: P,
    c: P,
}
#[repr(C)]
struct Whisper {
    encoder: P,
    decoder: P,
    language: P,
    task: P,
    tail_paddings: i32,
    enable_token_timestamps: i32,
    enable_segment_timestamps: i32,
}
#[repr(C)]
struct SenseVoice {
    model: P,
    language: P,
    use_itn: i32,
}
#[repr(C)]
struct Moonshine {
    preprocessor: P,
    encoder: P,
    uncached_decoder: P,
    cached_decoder: P,
    merged_decoder: P,
}
#[repr(C)]
struct Canary {
    encoder: P,
    decoder: P,
    src_lang: P,
    tgt_lang: P,
    use_pnc: i32,
}
#[repr(C)]
struct FunAsrNano {
    encoder_adaptor: P,
    llm: P,
    embedding: P,
    tokenizer: P,
    system_prompt: P,
    user_prompt: P,
    max_new_tokens: i32,
    temperature: f32,
    top_p: f32,
    seed: i32,
    language: P,
    itn: i32,
    hotwords: P,
}
#[repr(C)]
struct Qwen3 {
    conv_frontend: P,
    encoder: P,
    decoder: P,
    tokenizer: P,
    max_total_len: i32,
    max_new_tokens: i32,
    temperature: f32,
    top_p: f32,
    seed: i32,
    hotwords: P,
}
#[repr(C)]
struct Cohere {
    encoder: P,
    decoder: P,
    language: P,
    use_punct: i32,
    use_itn: i32,
}

/// `SherpaOnnxOfflineModelConfig` (2.0.4), field for field.
#[repr(C)]
struct ModelCfg {
    transducer: Three,
    paraformer: P,
    nemo_ctc: P,
    whisper: Whisper,
    tdnn: P,
    tokens: P,
    num_threads: i32,
    debug: i32,
    provider: P,
    model_type: P,
    modeling_unit: P,
    bpe_vocab: P,
    telespeech_ctc: P,
    sense_voice: SenseVoice,
    moonshine: Moonshine,
    fire_red_asr: [P; 2],
    dolphin: P,
    zipformer_ctc: P,
    canary: Canary,
    wenet_ctc: P,
    omnilingual: P,
    medasr: P,
    funasr_nano: FunAsrNano,
    fire_red_asr_ctc: P,
    qwen3_asr: Qwen3,
    cohere_transcribe: Cohere,
    w2v_bert_ctc: P,
    kaldi: P,
}

#[repr(C)]
struct Lm {
    model: P,
    scale: f32,
}
#[repr(C)]
struct CtcFst {
    graph: P,
    max_active: i32,
}

/// `SherpaOnnxOfflineRecognizerConfig` (2.0.4).
#[repr(C)]
struct RecCfg {
    feat: Feat,
    model: ModelCfg,
    lm: Lm,
    decoding_method: P,
    max_active_paths: i32,
    hotwords_file: P,
    hotwords_score: f32,
    rule_fsts: P,
    rule_fars: P,
    blank_penalty: f32,
    hr: Three,
    ctc_fst: CtcFst,
}

/// Leading fields of `SherpaOnnxOfflineRecognizerResult` (2.0.4), up to `event`.
#[repr(C)]
struct OfflineResult {
    text: P,
    timestamps: *mut f32,
    count: i32,
    tokens: P,
    tokens_arr: *const P,
    json: P,
    lang: P,
    emotion: P,
    event: P,
}

enum Rec {}
enum Str {}

type FnCreate = unsafe extern "C" fn(*const RecCfg) -> *const Rec;
type FnDestroy = unsafe extern "C" fn(*const Rec);
type FnCreateStream = unsafe extern "C" fn(*const Rec) -> *const Str;
type FnDestroyStream = unsafe extern "C" fn(*const Str);
type FnAccept = unsafe extern "C" fn(*const Str, i32, *const f32, i32);
type FnDecode = unsafe extern "C" fn(*const Rec, *const Str);
type FnResult = unsafe extern "C" fn(*const Str) -> *const OfflineResult;
type FnDestroyResult = unsafe extern "C" fn(*const OfflineResult);

struct Api {
    create: FnCreate,
    destroy: FnDestroy,
    create_stream: FnCreateStream,
    destroy_stream: FnDestroyStream,
    accept: FnAccept,
    decode: FnDecode,
    result: FnResult,
    destroy_result: FnDestroyResult,
    _lib: Library,
}

#[cfg(windows)]
const CAPI: &str = "sherpa-onnx-c-api.dll";
#[cfg(target_os = "linux")]
const CAPI: &str = "libsherpa-onnx-c-api.so";
#[cfg(target_os = "macos")]
const CAPI: &str = "libsherpa-onnx-c-api.dylib";

macro_rules! sym {
    ($lib:expr, $name:literal) => {{
        // SAFETY: the symbol type matches the pinned 2.0.4 header (type aliases above).
        let s = unsafe { $lib.get(concat!($name, "\0").as_bytes()) }
            .map_err(|e| BackendError::Runtime(format!("{}: {e}", $name)))?;
        *s
    }};
}

impl Api {
    fn load(dir: &Path) -> Result<Self, BackendError> {
        // The core `Runtime` has already loaded onnxruntime and checked the version; this
        // only takes another reference to the same C API module.
        // SAFETY: the pinned, hash-verified library; nothing else runs here.
        let lib = unsafe { Library::new(dir.join(CAPI)) }
            .map_err(|e| BackendError::Runtime(format!("{CAPI}: {e}")))?;
        Ok(Self {
            create: sym!(lib, "SherpaOnnxCreateOfflineRecognizer"),
            destroy: sym!(lib, "SherpaOnnxDestroyOfflineRecognizer"),
            create_stream: sym!(lib, "SherpaOnnxCreateOfflineStream"),
            destroy_stream: sym!(lib, "SherpaOnnxDestroyOfflineStream"),
            accept: sym!(lib, "SherpaOnnxAcceptWaveformOffline"),
            decode: sym!(lib, "SherpaOnnxDecodeOfflineStream"),
            result: sym!(lib, "SherpaOnnxGetOfflineStreamResult"),
            destroy_result: sym!(lib, "SherpaOnnxDestroyOfflineRecognizerResult"),
            _lib: lib,
        })
    }
}

/// Which non-streaming family a folder holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OfflineKind {
    SenseVoice { model: PathBuf },
    Transducer { encoder: PathBuf, decoder: PathBuf, joiner: PathBuf },
    Whisper { encoder: PathBuf, decoder: PathBuf },
}

#[derive(Clone, Debug)]
pub struct OfflineModel {
    pub kind: OfflineKind,
    pub tokens: PathBuf,
    pub threads: i32,
    /// Language hint ("ko", "en", ...); SenseVoice and Whisper only.
    pub language: String,
    /// SenseVoice inverse text normalisation (digits, punctuation).
    pub itn: bool,
    /// SenseVoice tags every segment with an audio event (Speech, BGM, Laughter, ...): keep
    /// text only from segments tagged Speech (or untagged models).
    pub speech_events_only: bool,
    /// Text with fewer letters/digits than this is dropped (one-syllable fillers that
    /// non-streaming models produce on noise); 0 = off.
    pub min_chars: usize,
    /// Explicit sherpa-onnx model type (e.g. `nemo_transducer`); empty = detect from metadata.
    pub model_type: String,
    /// ONNX Runtime options for the CPU provider, as for the VAD (`VadConfig::cpu_config`).
    pub cpu_config: Option<PathBuf>,
}

impl OfflineModel {
    /// Detects the family from the file names in a sherpa-onnx model folder.
    pub fn from_dir(dir: &Path, int8: bool, language: &str) -> Result<Self, BackendError> {
        let mut files: Vec<String> = std::fs::read_dir(dir)
            .map_err(|e| BackendError::Model(format!("{}: {e}", dir.display())))?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        let pick = |part: &str| -> Option<PathBuf> {
            let c: Vec<&String> = files
                .iter()
                .filter(|n| n.contains(part) && n.ends_with(".onnx"))
                .collect();
            let i8 = c.iter().find(|n| n.contains(".int8."));
            let plain = c.iter().find(|n| !n.contains(".int8."));
            (if int8 { i8.or(plain) } else { plain.or(i8) }).map(|n| dir.join(n))
        };
        let tokens = files
            .iter()
            .find(|n| n.ends_with("tokens.txt"))
            .map(|n| dir.join(n))
            .ok_or_else(|| BackendError::Model(format!("{}: no tokens", dir.display())))?;
        let kind = match (pick("encoder"), pick("decoder"), pick("joiner")) {
            (Some(encoder), Some(decoder), Some(joiner)) => OfflineKind::Transducer {
                encoder,
                decoder,
                joiner,
            },
            (Some(encoder), Some(decoder), None) => OfflineKind::Whisper { encoder, decoder },
            _ => match pick("model") {
                Some(model) => OfflineKind::SenseVoice { model },
                None => return Err(BackendError::Model(format!("{}: unknown layout", dir.display()))),
            },
        };
        Ok(Self {
            kind,
            tokens,
            threads: 1,
            language: language.to_owned(),
            itn: true,
            speech_events_only: false,
            min_chars: 0,
            model_type: String::new(),
            cpu_config: None,
        })
    }

    pub fn files(&self) -> Vec<PathBuf> {
        let mut v = match &self.kind {
            OfflineKind::SenseVoice { model } => vec![model.clone()],
            OfflineKind::Transducer {
                encoder,
                decoder,
                joiner,
            } => vec![encoder.clone(), decoder.clone(), joiner.clone()],
            OfflineKind::Whisper { encoder, decoder } => vec![encoder.clone(), decoder.clone()],
        };
        v.push(self.tokens.clone());
        v
    }
}

/// Whether text from a segment with this event label is kept. Labels look like `<|Speech|>`
/// or `Speech` depending on the export; an empty label (model without events) is kept.
pub fn keep_event(speech_only: bool, event: &str) -> bool {
    let e = event.trim().trim_start_matches("<|").trim_end_matches("|>");
    !speech_only || e.is_empty() || e.eq_ignore_ascii_case("speech")
}

/// True when `text` has at least `min` letters or digits (0 = always).
pub fn long_enough(text: &str, min: usize) -> bool {
    min == 0 || text.chars().filter(|c| c.is_alphanumeric()).count() >= min
}

fn cstr(p: &Path) -> Result<CString, BackendError> {
    CString::new(p.to_string_lossy().as_bytes()).map_err(|_| BackendError::Model(format!("bad path {}", p.display())))
}

/// One loaded non-streaming model plus the core runtime (for the VAD).
pub struct OfflineBackend {
    // Order: recognizer first, then the API module, then the runtime.
    rec: *const Rec,
    api: Api,
    rt: Runtime,
    vad: Option<VadConfig>,
    seg: SegConfig,
    speech_events_only: bool,
    min_chars: usize,
    /// Decode calls and audio seconds decoded (re-decodes included), for the bench.
    pub work: RefCell<(u64, f64)>,
    /// Decoded segments per event label: (kept, dropped by the event filter). Bounded:
    /// one entry per label the model knows.
    pub event_counts: RefCell<std::collections::BTreeMap<String, (u64, u64)>>,
}

// SAFETY: as `SherpaBackend`: immutable after creation, used from one thread at a time.
unsafe impl Send for OfflineBackend {}

pub struct OfflineStream {
    seg: Segment,
}

impl OfflineBackend {
    pub fn new(
        runtime_dir: &Path,
        m: &OfflineModel,
        vad: Option<VadConfig>,
        seg: SegConfig,
    ) -> Result<Self, BackendError> {
        let rt = Runtime::load(runtime_dir)?;
        let api = Api::load(runtime_dir)?;
        let none = CString::default;
        let (a, b, c) = match &m.kind {
            OfflineKind::SenseVoice { model } => (cstr(model)?, none(), none()),
            OfflineKind::Transducer {
                encoder,
                decoder,
                joiner,
            } => (cstr(encoder)?, cstr(decoder)?, cstr(joiner)?),
            OfflineKind::Whisper { encoder, decoder } => (cstr(encoder)?, cstr(decoder)?, none()),
        };
        let tokens = cstr(&m.tokens)?;
        let lang = CString::new(m.language.as_str()).unwrap_or_default();
        let provider = crate::sherpa::provider(m.cpu_config.as_deref())?;
        let model_type = CString::new(m.model_type.as_str()).unwrap_or_default();
        let method = CString::new("greedy_search").unwrap_or_default();
        let task = CString::new("transcribe").unwrap_or_default();
        let p = |s: &CString| if s.as_bytes().is_empty() { ptr::null() } else { s.as_ptr() };
        // SAFETY: every field is a pointer, integer or float: all-zero is the documented
        // "unset" state of this struct (the header says to zero-initialise it).
        let mut cfg: RecCfg = unsafe { std::mem::zeroed() };
        cfg.feat = Feat {
            sample_rate: 16_000,
            feature_dim: 80,
        };
        cfg.model.tokens = tokens.as_ptr();
        cfg.model.num_threads = m.threads.max(1);
        cfg.model.provider = provider.as_ptr();
        cfg.model.model_type = p(&model_type);
        cfg.decoding_method = method.as_ptr();
        cfg.max_active_paths = 4;
        match &m.kind {
            // Pass 5: a single-file NeMo CTC model (e.g. FastConformer ES CTC) is named by type.
            OfflineKind::SenseVoice { .. } if m.model_type == "nemo_ctc" => cfg.model.nemo_ctc = p(&a),
            OfflineKind::SenseVoice { .. } => {
                cfg.model.sense_voice = SenseVoice {
                    model: p(&a),
                    language: p(&lang),
                    use_itn: i32::from(m.itn),
                };
            }
            OfflineKind::Transducer { .. } => {
                cfg.model.transducer = Three {
                    a: p(&a),
                    b: p(&b),
                    c: p(&c),
                };
            }
            OfflineKind::Whisper { .. } => {
                cfg.model.whisper = Whisper {
                    encoder: p(&a),
                    decoder: p(&b),
                    language: p(&lang),
                    task: task.as_ptr(),
                    tail_paddings: -1,
                    enable_token_timestamps: 0,
                    enable_segment_timestamps: 0,
                };
            }
        }
        // SAFETY: `cfg` and its strings live until the call returns; the C side copies.
        let rec = unsafe { (api.create)(&cfg) };
        if rec.is_null() {
            return Err(BackendError::Model("sherpa-onnx refused the offline model config".into()));
        }
        Ok(Self {
            rec,
            api,
            rt,
            vad,
            seg,
            speech_events_only: m.speech_events_only,
            min_chars: m.min_chars,
            work: RefCell::new((0, 0.0)),
            event_counts: RefCell::new(std::collections::BTreeMap::new()),
        })
    }

    fn run(&self, audio: &[f32]) -> String {
        // Under 0.1 s, or nothing but digital silence (the engine's tail pad at end of
        // input), there is nothing to recognise: skip the call. Non-streaming models
        // invent text on pure padding.
        if audio.len() < 1_600 || crate::gate::is_digital_silence(audio, 2.0) {
            return String::new();
        }
        {
            let mut w = self.work.borrow_mut();
            w.0 += 1;
            w.1 += audio.len() as f64 / 16_000.0;
        }
        let n = i32::try_from(audio.len()).unwrap_or(i32::MAX);
        // SAFETY: valid recognizer; the stream and result are created, read, destroyed here.
        unsafe {
            let s = (self.api.create_stream)(self.rec);
            if s.is_null() {
                return String::new();
            }
            (self.api.accept)(s, 16_000, audio.as_ptr(), n);
            (self.api.decode)(self.rec, s);
            let r = (self.api.result)(s);
            let read = |p: P| {
                if p.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(p).to_string_lossy().into_owned()
                }
            };
            let (mut t, event) = if r.is_null() {
                (String::new(), String::new())
            } else {
                (read((*r).text), read((*r).event))
            };
            let keep = keep_event(self.speech_events_only, &event);
            {
                let mut ec = self.event_counts.borrow_mut();
                let e = ec.entry(event).or_insert((0, 0));
                if keep {
                    e.0 += 1;
                } else {
                    e.1 += 1;
                }
            }
            if !keep || !long_enough(&t, self.min_chars) {
                t.clear();
            }
            if !r.is_null() {
                (self.api.destroy_result)(r);
            }
            (self.api.destroy_stream)(s);
            t
        }
    }
}

impl Drop for OfflineBackend {
    fn drop(&mut self) {
        // SAFETY: created once by `create`, destroyed once; no stream outlives `run`.
        unsafe { (self.api.destroy)(self.rec) }
    }
}

impl RecognitionBackend for OfflineBackend {
    type Stream = OfflineStream;

    fn sample_rate(&self) -> u32 {
        16_000
    }

    fn new_stream(&self) -> Result<OfflineStream, BackendError> {
        Ok(OfflineStream {
            seg: Segment::default(),
        })
    }

    fn accept(&self, st: &mut OfflineStream, samples: &[f32]) {
        st.seg.accept(samples);
    }

    fn input_finished(&self, st: &mut OfflineStream) {
        st.seg.finish();
    }

    fn ready_hidden(&self, st: &OfflineStream) -> bool {
        st.seg.final_ready(&self.seg)
    }

    fn is_ready(&self, st: &OfflineStream) -> bool {
        st.seg.ready(&self.seg)
    }

    fn decode(&self, streams: &mut [&mut OfflineStream]) {
        for s in streams.iter_mut() {
            let t = self.run(s.seg.audio(&self.seg));
            s.seg.set_text(t.trim().to_owned(), &self.seg);
        }
    }

    fn text(&self, st: &OfflineStream) -> String {
        st.seg.text().to_owned()
    }

    fn is_endpoint(&self, st: &OfflineStream) -> bool {
        st.seg.endpoint()
    }

    fn reset(&self, st: &mut OfflineStream) {
        st.seg.reset();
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
    use super::{keep_event, long_enough};

    /// G7: the filler filter counts letters and digits only.
    #[test]
    fn g7_min_chars() {
        assert!(long_enough("\u{c544}.", 0));
        assert!(!long_enough("\u{c544}.", 2));
        assert!(!long_enough(" . ", 1));
        assert!(long_enough("\u{b124} \u{b124}.", 2));
        assert!(long_enough("12", 2));
    }

    /// G6: with the event filter on, only Speech (or no label) keeps its text.
    #[test]
    fn g6_event_filter() {
        assert!(keep_event(false, "<|BGM|>"));
        assert!(keep_event(true, "<|Speech|>"));
        assert!(keep_event(true, "Speech"));
        assert!(keep_event(true, ""));
        assert!(!keep_event(true, "<|BGM|>"));
        assert!(!keep_event(true, "Laughter"));
    }
}