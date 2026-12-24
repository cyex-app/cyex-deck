//! The sherpa-onnx C API (v2.0.4, `sherpa-onnx/c-api/c-api.h`), loaded at run time.
//!
//! Only the streaming recognizer and the VAD are mirrored. Struct layouts must match
//! the header of the pinned version exactly: `tests/captions/manifest.json` pins the
//! DLLs and the header hash, and `Runtime::load` refuses a different version string.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_char};
use std::path::Path;

use libloading::Library;

/// The version these layouts were written against.
pub const PINNED_VERSION: &str = "2.0.4";

#[repr(C)]
pub struct TransducerCfg {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub joiner: *const c_char,
}

#[repr(C)]
pub struct TwoPaths {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
}

#[repr(C)]
pub struct OnePath {
    pub model: *const c_char,
}

#[repr(C)]
pub struct OnlineModelCfg {
    pub transducer: TransducerCfg,
    pub paraformer: TwoPaths,
    pub zipformer2_ctc: OnePath,
    pub tokens: *const c_char,
    pub num_threads: i32,
    pub provider: *const c_char,
    pub debug: i32,
    pub model_type: *const c_char,
    pub modeling_unit: *const c_char,
    pub bpe_vocab: *const c_char,
    pub tokens_buf: *const c_char,
    pub tokens_buf_size: i32,
    pub nemo_ctc: OnePath,
    pub t_one_ctc: OnePath,
    /// `SherpaOnnxKaldiModelConfig { model_dir }`.
    pub kaldi: OnePath,
}

#[repr(C)]
pub struct FeatureCfg {
    pub sample_rate: i32,
    pub feature_dim: i32,
}

#[repr(C)]
pub struct CtcFstCfg {
    pub graph: *const c_char,
    pub max_active: i32,
}

#[repr(C)]
pub struct HomophoneCfg {
    pub dict_dir: *const c_char,
    pub lexicon: *const c_char,
    pub rule_fsts: *const c_char,
}

#[repr(C)]
pub struct OnlineRecognizerCfg {
    pub feat: FeatureCfg,
    pub model: OnlineModelCfg,
    pub decoding_method: *const c_char,
    pub max_active_paths: i32,
    pub enable_endpoint: i32,
    pub rule1_min_trailing_silence: f32,
    pub rule2_min_trailing_silence: f32,
    pub rule3_min_utterance_length: f32,
    pub hotwords_file: *const c_char,
    pub hotwords_score: f32,
    pub ctc_fst: CtcFstCfg,
    pub rule_fsts: *const c_char,
    pub rule_fars: *const c_char,
    pub blank_penalty: f32,
    pub hotwords_buf: *const c_char,
    pub hotwords_buf_size: i32,
    pub hr: HomophoneCfg,
}

#[repr(C)]
pub struct OnlineResult {
    pub text: *const c_char,
    pub tokens: *const c_char,
    pub tokens_arr: *const *const c_char,
    pub timestamps: *mut f32,
    pub count: i32,
    pub json: *const c_char,
}

#[repr(C)]
pub struct VadNetCfg {
    pub model: *const c_char,
    pub threshold: f32,
    pub min_silence_duration: f32,
    pub min_speech_duration: f32,
    pub window_size: i32,
    pub max_speech_duration: f32,
}

#[repr(C)]
pub struct VadCfg {
    pub silero: VadNetCfg,
    pub sample_rate: i32,
    pub num_threads: i32,
    pub provider: *const c_char,
    pub debug: i32,
    pub ten: VadNetCfg,
}

#[repr(C)]
pub struct SpeechSegment {
    pub start: i64,
    pub samples: *mut f32,
    pub n: i32,
}

/// Opaque handles.
pub enum Recognizer {}
pub enum Stream {}
pub enum Vad {}

type FnCreateRec = unsafe extern "C" fn(*const OnlineRecognizerCfg) -> *const Recognizer;
type FnDestroyRec = unsafe extern "C" fn(*const Recognizer);
type FnCreateStream = unsafe extern "C" fn(*const Recognizer) -> *const Stream;
type FnDestroyStream = unsafe extern "C" fn(*const Stream);
type FnAccept = unsafe extern "C" fn(*const Stream, i32, *const f32, i32);
type FnIsReady = unsafe extern "C" fn(*const Recognizer, *const Stream) -> i32;
type FnDecode = unsafe extern "C" fn(*const Recognizer, *const Stream);
type FnDecodeMany = unsafe extern "C" fn(*const Recognizer, *const *const Stream, i32);
type FnGetResult = unsafe extern "C" fn(*const Recognizer, *const Stream) -> *const OnlineResult;
type FnDestroyResult = unsafe extern "C" fn(*const OnlineResult);
type FnStreamOp = unsafe extern "C" fn(*const Recognizer, *const Stream);
type FnInputFinished = unsafe extern "C" fn(*const Stream);
type FnIsEndpoint = unsafe extern "C" fn(*const Recognizer, *const Stream) -> i32;
type FnVersion = unsafe extern "C" fn() -> *const c_char;
type FnCreateVad = unsafe extern "C" fn(*const VadCfg, f32) -> *const Vad;
type FnVadOp = unsafe extern "C" fn(*const Vad);
type FnVadAccept = unsafe extern "C" fn(*const Vad, *const f32, i32);
type FnVadQuery = unsafe extern "C" fn(*const Vad) -> i32;

/// Function table. The `Library` is kept next to it, so the pointers stay valid for
/// as long as the table lives (`Api` is only handed out behind an `Arc`).
pub struct Api {
    pub create_rec: FnCreateRec,
    pub destroy_rec: FnDestroyRec,
    pub create_stream: FnCreateStream,
    pub destroy_stream: FnDestroyStream,
    pub accept: FnAccept,
    pub is_ready: FnIsReady,
    pub decode: FnDecode,
    pub decode_many: FnDecodeMany,
    pub get_result: FnGetResult,
    pub destroy_result: FnDestroyResult,
    pub reset: FnStreamOp,
    pub input_finished: FnInputFinished,
    pub is_endpoint: FnIsEndpoint,
    pub create_vad: FnCreateVad,
    pub destroy_vad: FnVadOp,
    pub vad_accept: FnVadAccept,
    pub vad_detected: FnVadQuery,
    pub vad_empty: FnVadQuery,
    pub vad_pop: FnVadOp,
    pub vad_reset: FnVadOp,
    pub version: String,
    // Last, in this order: the C API is unloaded before the runtime it imports.
    _lib: Library,
    _ort: Library,
}

#[cfg(windows)]
const ORT: &str = "onnxruntime.dll";
#[cfg(windows)]
const CAPI: &str = "sherpa-onnx-c-api.dll";
#[cfg(target_os = "linux")]
const ORT: &str = "libonnxruntime.so";
#[cfg(target_os = "linux")]
const CAPI: &str = "libsherpa-onnx-c-api.so";
#[cfg(target_os = "macos")]
const ORT: &str = "libonnxruntime.dylib";
#[cfg(target_os = "macos")]
const CAPI: &str = "libsherpa-onnx-c-api.dylib";

fn open(path: &Path) -> Result<Library, String> {
    // SAFETY: loading a pinned, hash-verified library from the app's own folder. Its
    // initialisers are the vendor's; nothing else is run here.
    unsafe { Library::new(path) }.map_err(|e| format!("{}: {e}", path.display()))
}

/// The Visual C++ runtime the two libraries below import: Microsoft's own files, since not every PC has
/// them. In a folder of their own (`VC_RUNTIME_DIR`) and not right beside the worker: there the app
/// itself would find them too, and with it any driver or shell extension it loads, which may need a
/// newer one (V118-58). Each one imports only those before it.
#[cfg(windows)]
const VC: [&str; 4] = ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll", "msvcp140_1.dll"];

/// Loaded once by full path; the libraries' imports then resolve to these. A copy without the folder
/// (no installer) uses the system's.
#[cfg(windows)]
fn vc_runtime() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Some(dir) = std::env::current_exe().ok().map(|p| p.with_file_name(crate::VC_RUNTIME_DIR)).filter(|d| d.is_dir()) else {
            return;
        };
        for name in VC {
            match open(&dir.join(name)) {
                // For as long as the process lives.
                Ok(lib) => std::mem::forget(lib),
                Err(e) => return eprintln!("captions: {e}"),
            }
        }
    });
}

macro_rules! sym {
    ($lib:expr, $name:literal) => {{
        // SAFETY: the symbol type matches the pinned header (see the type aliases).
        let s =
            unsafe { $lib.get(concat!($name, "\0").as_bytes()) }.map_err(|e| format!("{}: {e}", $name))?;
        *s
    }};
}

impl Api {
    /// Loads the runtime from `dir`. onnxruntime is loaded first by full path, so the
    /// C API's import of it resolves to that copy and never to one on the search path.
    pub fn load(dir: &Path) -> Result<Api, String> {
        #[cfg(windows)]
        vc_runtime();
        let ort = open(&dir.join(ORT))?;
        let lib = open(&dir.join(CAPI))?;
        let version_fn: FnVersion = sym!(lib, "SherpaOnnxGetVersionStr");
        // SAFETY: returns a static NUL-terminated string.
        let version = unsafe { CStr::from_ptr(version_fn()) }
            .to_string_lossy()
            .into_owned();
        if version != PINNED_VERSION {
            return Err(format!("sherpa-onnx {version} found, {PINNED_VERSION} required"));
        }
        Ok(Api {
            create_rec: sym!(lib, "SherpaOnnxCreateOnlineRecognizer"),
            destroy_rec: sym!(lib, "SherpaOnnxDestroyOnlineRecognizer"),
            create_stream: sym!(lib, "SherpaOnnxCreateOnlineStream"),
            destroy_stream: sym!(lib, "SherpaOnnxDestroyOnlineStream"),
            accept: sym!(lib, "SherpaOnnxOnlineStreamAcceptWaveform"),
            is_ready: sym!(lib, "SherpaOnnxIsOnlineStreamReady"),
            decode: sym!(lib, "SherpaOnnxDecodeOnlineStream"),
            decode_many: sym!(lib, "SherpaOnnxDecodeMultipleOnlineStreams"),
            get_result: sym!(lib, "SherpaOnnxGetOnlineStreamResult"),
            destroy_result: sym!(lib, "SherpaOnnxDestroyOnlineRecognizerResult"),
            reset: sym!(lib, "SherpaOnnxOnlineStreamReset"),
            input_finished: sym!(lib, "SherpaOnnxOnlineStreamInputFinished"),
            is_endpoint: sym!(lib, "SherpaOnnxOnlineStreamIsEndpoint"),
            create_vad: sym!(lib, "SherpaOnnxCreateVoiceActivityDetector"),
            destroy_vad: sym!(lib, "SherpaOnnxDestroyVoiceActivityDetector"),
            vad_accept: sym!(lib, "SherpaOnnxVoiceActivityDetectorAcceptWaveform"),
            vad_detected: sym!(lib, "SherpaOnnxVoiceActivityDetectorDetected"),
            vad_empty: sym!(lib, "SherpaOnnxVoiceActivityDetectorEmpty"),
            vad_pop: sym!(lib, "SherpaOnnxVoiceActivityDetectorPop"),
            vad_reset: sym!(lib, "SherpaOnnxVoiceActivityDetectorReset"),
            version,
            _lib: lib,
            _ort: ort,
        })
    }
}
