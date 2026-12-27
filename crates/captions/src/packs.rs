//! Captions pass 4: the model registry. Which model pack captions which language, at which
//! tier, with which files (pinned by SHA-256), licence and set-up (owner's decision 2026/12/17,
//! `tests/captions/decisions.md` pass 3):
//!
//! - Standard (light, default): EN = NeMo streaming FastConformer 480 ms int8 (gated), since
//!   2026/12/23 our export of the CC BY 4.0 model;
//!   ES = NeMo FastConformer ES 1424 h int8 on VAD segments with 1 s partials (gated; pass 5:
//!   10 s segments cut at a pause, 2 s partials past 4 s);
//!   FR = streaming Zipformer FR 2023-04-14 int8 (gated since V118-64).
//! - High accuracy (opt-in): Nemotron 3.5 streaming 560 ms int8, one model for en/es/fr with the
//!   language set per stream (gated).
//! - Kroko EN and the first FastConformer EN (NGC terms): unlisted; only a developer override
//!   reaches them.
//!
//! Pass 6: the standard packs also have lean files (`lean.rs`): the same weights in less
//! memory. They are what is installed; the untrimmed files stay known as the fallback.
//!
//! Pure data and look-ups: nothing here loads anything. `present` only looks for files (the CC
//! button); `verify` hashes them in the worker right before a load.

use std::path::Path;

use crate::adapters::segment::SegConfig;
use crate::any;
use crate::assets::{self, Pinned};
use crate::lean::{Lean, Window};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Light,
    Accurate,
}

impl Tier {
    /// The settings value (`general.captions.model`): `accurate`, anything else is standard.
    pub fn from_setting(v: &str) -> Self {
        if v == "accurate" { Tier::Accurate } else { Tier::Light }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Streaming recogniser: audio in, partials out as it goes.
    Streaming,
    /// Non-streaming model run on the gate's speech segments, re-decoded for partials.
    Segment,
}

/// How the worker builds the backend for a pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setup {
    /// The core streaming transducer backend (`sherpa::SherpaBackend`).
    Transducer,
    /// Streaming transducer with per-stream options (`adapters::online`): the language.
    PerStreamLanguage,
    /// Offline transducer on VAD segments (`adapters::offline`).
    Segments {
        /// Re-decode for a partial every this many new samples.
        partial_every: usize,
        /// Segment texts with fewer letters/digits are dropped (noise fillers).
        min_chars: usize,
        model_type: &'static str,
        /// Pass 5: longest segment, quiet-point search before a forced cut, and the slower
        /// partial cadence for long segments (`adapters::segment::SegConfig`), in samples.
        max_len: usize,
        cut_search: usize,
        late_from: usize,
        partial_late: usize,
    },
    /// V119-23 Hears, cuts and writes by itself (`live.rs`): no runtime, gate or segments of ours.
    Live,
}

impl Setup {
    /// The segment path's settings.
    pub fn segments(&self) -> Option<SegConfig> {
        match *self {
            Setup::Segments { partial_every, max_len, cut_search, late_from, partial_late, .. } => {
                Some(SegConfig { partial_every, max_len, cut_search, late_from, partial_late })
            }
            _ => None,
        }
    }
}

pub struct Pack {
    pub id: &'static str,
    pub languages: &'static [&'static str],
    pub kind: Kind,
    pub tier: Tier,
    /// Offered to users. Unlisted packs only load through the developer override.
    pub listed: bool,
    /// Pass 7: the licence allows us to hand the files out (licence review of
    /// 2026/12/22). A release build neither offers nor uses a pack without it; test builds do.
    pub shippable: bool,
    pub setup: Setup,
    /// Speech gate (VAD) before the recogniser; false = every sample goes in (raw).
    pub gated: bool,
    /// Model folder under the assets root, and the four model files in it.
    pub dir: &'static str,
    pub encoder: &'static str,
    pub decoder: &'static str,
    pub joiner: &'static str,
    pub tokens: &'static str,
    /// Every model file, pinned (the runtime and VAD are in `BASE`).
    pub files: &'static [Pinned],
    /// The same model in less memory; used when its folder is installed and the set-up fits.
    pub lean: Option<Lean>,
    pub licence: &'static str,
    pub attribution: &'static str,
    /// Worker memory with one stream, measured (isolated worker, private), MiB.
    pub approx_mib: u32,
}

/// Offered languages, in menu order.
pub const LANGUAGES: [&str; 6] = ["en", "es", "fr", "de", "it", "ko"];

/// Most packs loaded at once: every light one of the beta (about 150 MB each since they are lean).
/// One more, such as the accurate one beside them, is refused until one is free.
pub const MAX_LOADED: usize = 3;

const VAD_PIN: Pinned = Pinned {
    rel: VAD,
    size: 643_854,
    sha256: "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6",
};

macro_rules! runtime {
    ($build:literal, $($file:literal, $size:literal, $sha:literal;)+) => {
        &[$(Pinned { rel: concat!("runtime/sherpa-onnx-v2.0.4-", $build, "/lib/", $file), size: $size, sha256: $sha },)+ VAD_PIN]
    };
}

/// Runtime and VAD: every pack needs them. Both from k2-fsa's v2.0.4 release, pinned.
pub const BASE_WINDOWS: &[Pinned] = runtime!("win-x64-shared-MD-Release-no-tts-lib",
    "onnxruntime.dll", 17_136_128, "422d776ab0e3218260f7f628fcb84606aaa5c21116f720c8619a6da5e0b2e0f9";
    "onnxruntime_providers_shared.dll", 10_752, "0190137dee4933261c065c5d030c3568a68c7aa43cad942b4726a07011738bc2";
    "sherpa-onnx-c-api.dll", 4_885_504, "ea2b0a61d57160b737360d27431921c5b306beb42215684ffe4494c9aee07e72";
);
/// From sherpa-onnx-v2.0.4-linux-x64-shared-no-tts-lib.tar.bz2 (sha256 dcf27991f0c4becb...). Needs
/// glibc 2.17 and libstdc++ (GLIBCXX 3.4.19).
pub const BASE_LINUX: &[Pinned] = runtime!("linux-x64-shared-no-tts-lib",
    "libonnxruntime.so", 27_026_609, "4b3607aebd1784b26b6f9b20e4bd974c7ab8287043e4d095cb7d2cb40b5e566e";
    "libsherpa-onnx-c-api.so", 7_299_880, "a01f09f095921f3c920d4ab9034d91a8517970741eac6e818fbb8385ce921a3f";
);

#[cfg(windows)]
pub const BASE: &[Pinned] = BASE_WINDOWS;
#[cfg(windows)]
const RT: &str = "runtime/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib/lib";
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const BASE: &[Pinned] = BASE_LINUX;
#[cfg(not(windows))]
const RT: &str = "runtime/sherpa-onnx-v2.0.4-linux-x64-shared-no-tts-lib/lib";
/// No runtime build for other systems.
#[cfg(not(any(windows, all(target_os = "linux", target_arch = "x86_64"))))]
pub const BASE: &[Pinned] = &[];

pub const RUNTIME_DIR: &str = RT;
pub const VAD: &str = "dl/silero_vad.onnx";

macro_rules! pin {
    ($dir:literal, $file:literal, $size:literal, $sha:literal) => {
        Pinned {
            rel: concat!("models/", $dir, "/", $file),
            size: $size,
            sha256: $sha,
        }
    };
}

/// A TinyASR pack: the model and the speech detector it needs, nothing else (no runtime).
macro_rules! tiny {
    ($id:literal, [$($lang:literal),+], $file:literal, $size:literal, $sha:literal, $mib:literal) => {
        Pack {
            id: $id,
            languages: &[$($lang),+],
            kind: Kind::Streaming,
            tier: Tier::Light,
            listed: true,
            shippable: true,
            setup: Setup::Live,
            gated: false,
            dir: TINY_DIR,
            encoder: $file,
            decoder: "",
            joiner: "",
            tokens: "",
            files: &[
                pin!("tinyasr-10", $file, $size, $sha),
                pin!("tinyasr-10", "silero_vad.onnx", 2_204_103, "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31"),
            ],
            lean: None,
            licence: "GPL-3.0-or-later",
            attribution: "TinyASR by Telegram, GPL-3.0-or-later, https://huggingface.co/TelegramMessenger/TinyASR. Trained mainly on YODAS v3 (videos under Creative Commons Attribution). Speech detector: Silero VAD, MIT.",
            approx_mib: $mib,
        }
    };
}

/// TinyASR's models, by the version of the library that reads them.
const TINY_DIR: &str = "models/tinyasr-10";
/// Its speech detector, in the same folder.
pub const TINY_VAD: &str = "silero_vad.onnx";

pub const PACKS: &[Pack] = &[
    // V119-23 TinyASR: every language since 2026/12/27. Fewer errors than what it replaced in all of them
    // (English 17,1 to 9,8 %, Spanish 10,0 to 6,9, French 27,5 to 16,3 against text written by people).
    tiny!("tiny-en-es-it-pt", ["en", "es", "it"], "en-es-it-pt.tzf", 36_923_569, "93d31b5893148bc52012611ad0075fd84d1b51eee5b32bac8fca39fa1c8afdf3", 129),
    tiny!("tiny-fr-de", ["fr", "de"], "fr-de.tzf", 37_013_290, "18d414e8063fc51930fde88790432d1072043f8a23962c494371471d3cdbb4dc", 118),
    tiny!("tiny-ko", ["ko"], "ko.tzf", 42_241_406, "e35c44fd5da9f41daed7a7a2f18ef5cf3c00946a828de698258a28dce367dc4b", 125),
    Pack {
        id: "en-fastconformer-multi-480",
        languages: &["en"],
        kind: Kind::Streaming,
        tier: Tier::Light,
        listed: false,
        shippable: true,
        setup: Setup::Transducer,
        gated: true,
        dir: "models/cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8",
        encoder: "encoder.int8.onnx",
        decoder: "decoder.int8.onnx",
        joiner: "joiner.int8.onnx",
        tokens: "tokens.txt",
        files: &[
            pin!("cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8", "encoder.int8.onnx", 136_209_136, "653ade83f8d6c4452296040c7afaad798d3a9c9eb3e551c8d366b53e446827b4"),
            pin!("cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8", "decoder.int8.onnx", 3_955_863, "0a6c0a0b8c75a120ac8b4734e2bfe7498f133b3364a632cd852a42d473ec43a2"),
            pin!("cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8", "joiner.int8.onnx", 1_408_183, "b05c4bc677799345a1e40b0c8880598d02cc19e683735373c3851d2f54715035"),
            pin!("cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8", "tokens.txt", 11_896, "618dc110fc2213886b52e063ff42329bbdf37a266ca7705184090fa5f39f3131"),
        ],
        lean: Some(Lean {
            dir: "models/cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8-lean",
            files: &[
                pin!("cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8-lean", "encoder.int8.onnx", 4_593_201, "28cc2f51cdc6436b83440a6d322f9c3f2ffcfedf0344cf9f1e76f4d2f4191122"),
                pin!("cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8-lean", "encoder.int8.weights", 113_246_208, "d0b4207d3c58933d4c2b9418e463d377fa304e1059a2cd2133156159b2cfea6c"),
                pin!("cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8-lean", "decoder.int8.onnx", 2_839, "c8cc87f953d05a81a505c4265c30da7a9acec202cf35e6a867328fbca853bcad"),
                pin!("cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8-lean", "decoder.int8.weights", 4_063_232, "28044cf9af2a274ad5de38a3e1e176b93296292e8e5e011fb3d09afbde1819e8"),
                pin!("cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8-lean", "joiner.int8.onnx", 15_092, "4ad931c3be4b94cafe551035c6e653982b770882a28d33efb29d8fbb260465bb"),
                pin!("cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8-lean", "joiner.int8.weights", 1_442_432, "a98c691ce69625ed58e383cc430c5e8e47182fbeadd544da911c3070b8b5acaa"),
                pin!("cyex-nemo-streaming-fast-conformer-transducer-en-multi-480ms-int8-lean", "tokens.txt", 11_896, "618dc110fc2213886b52e063ff42329bbdf37a266ca7705184090fa5f39f3131"),
            ],
            cpu_config: None,
            positions: 512,
            window: Window::Chunk { feats: 65, subsampling: 8, left: 70 },
        }),
        // Our own export (`tools/captions/export_en.py`) of NVIDIA's Hugging Face model, revision
        // ae98143333690bd7ced4bc8ec16769bcb8918374.
        licence: "CC-BY-4.0",
        attribution: "STT En FastConformer Hybrid Large Streaming Multi by NVIDIA, CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/), https://huggingface.co/nvidia/stt_en_fastconformer_hybrid_large_streaming_multi. Changed by us: transducer part exported to ONNX at 480 ms, quantized to int8 (front end left as it was), re-packed, position table shortened. No endorsement by NVIDIA. Training data includes LDC corpora (Fisher, Switchboard, WSJ).",
        approx_mib: 199,
    },
    // Unlisted since the CC BY 4.0 model above replaced it: the comparison point for benchmarks.
    Pack {
        id: "en-fastconformer-480",
        languages: &["en"],
        kind: Kind::Streaming,
        tier: Tier::Light,
        listed: false,
        shippable: false,
        setup: Setup::Transducer,
        gated: true,
        dir: "models/sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8",
        encoder: "encoder.int8.onnx",
        decoder: "decoder.int8.onnx",
        joiner: "joiner.int8.onnx",
        tokens: "tokens.txt",
        files: &[
            pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8", "encoder.int8.onnx", 131_507_603, "100c5616929a131b5b3c8c8ab0d83aaba2cdcae163acd8d190b4e5ffa5f7d051"),
            pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8", "decoder.int8.onnx", 3_955_864, "4f04431988472f8c7b815f942aa6901976929c9e22353029681fcdb262da0164"),
            pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8", "joiner.int8.onnx", 1_408_182, "d2d8e7290a6a8245a83ed211aa0dd8cdf8effb8a7c64fe392399561111b52f30"),
            pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8", "tokens.txt", 11_896, "618dc110fc2213886b52e063ff42329bbdf37a266ca7705184090fa5f39f3131"),
        ],
        lean: Some(Lean {
            dir: "models/sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8-lean",
            files: &[
                pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8-lean", "encoder.int8.onnx", 4_610_284, "3a4ac123d1918f2e5ebdc8eabd59022d366eec8285b03f0e6df8fb0cae838589"),
                pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8-lean", "encoder.int8.weights", 108_527_616, "0b7bdfde1430d3bc3a04b21c082e3638b0257fcfdb038e3f8868bebd220b98e2"),
                pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8-lean", "decoder.int8.onnx", 2_840, "6c751333937a509a1c9bd52453009444e7212788eac829da6da457332a2463db"),
                pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8-lean", "decoder.int8.weights", 4_063_232, "518acebe7eb865a15a975846a43fb3c41fa09c242392d8fc93b935f774232004"),
                pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8-lean", "joiner.int8.onnx", 15_091, "386689c3f2a0ad540eb11b93670ffc2cbedb90b8aacdfcb790b484d0a8a31ec0"),
                pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8-lean", "joiner.int8.weights", 1_442_432, "70e5fdc97d004f2ebc508943a1a747ccff7683a28b08242859772cd3e36479de"),
                pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8-lean", "tokens.txt", 11_896, "618dc110fc2213886b52e063ff42329bbdf37a266ca7705184090fa5f39f3131"),
            ],
            cpu_config: None,
            positions: 512,
            window: Window::Chunk { feats: 65, subsampling: 8, left: 70 },
        }),
        // The export comes from NVIDIA's NGC page, which allows use but no passing on. The CC BY 4.0
        // model with the same name on Hugging Face is another one.
        licence: "NVIDIA Technology Access Terms (not cleared)",
        attribution: "FastConformer streaming EN 480 ms by NVIDIA (NGC); ONNX export by k2-fsa sherpa-onnx. Test only: not shipped. Training data includes LDC corpora (Fisher, Switchboard, WSJ).",
        approx_mib: 181,
    },
    Pack {
        id: "es-fastconformer-1424",
        languages: &["es"],
        kind: Kind::Segment,
        tier: Tier::Light,
        listed: false,
        shippable: true,
        setup: Setup::Segments {
            partial_every: 16_000,
            min_chars: 2,
            model_type: "nemo_transducer",
            // Pass 5: 10 s segments cut at the quietest point of their last 3 s keep the
            // runtime's working memory at about 322 MiB instead of 447 (it steps with the longest
            // input) for +0.008 WER on V1 eval (owner: on, 2026/12/18); partials every 2 s past
            // 4 s halve the re-decode work of long segments.
            max_len: 160_000,
            cut_search: 48_000,
            late_from: 64_000,
            partial_late: 32_000,
        },
        gated: true,
        dir: "models/sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8",
        encoder: "encoder.int8.onnx",
        decoder: "decoder.int8.onnx",
        joiner: "joiner.int8.onnx",
        tokens: "tokens.txt",
        files: &[
            pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8", "encoder.int8.onnx", 131_113_475, "17bde3c5005f7a9d0614336ea13db7d2c3c1c4efcacfa380e962b36d768b907e"),
            pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8", "decoder.int8.onnx", 3_955_863, "e759e0c04faa31526c34a96927bd8c69574e9b5e83360559b4f924be98f89f0e"),
            pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8", "joiner.int8.onnx", 1_408_182, "78f941bcda8d7e3d43b89a8fd805a8e77e99d06bde4c6ceedc9ec423ee4d04bd"),
            pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8", "tokens.txt", 10_871, "6191b4853e3654f053c42f6fd184ca53b402987aefdd6ff6baa68034d803ee85"),
        ],
        lean: Some(Lean {
            dir: "models/sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8-lean",
            files: &[
                pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8-lean", "encoder.int8.onnx", 4_314_342, "b15fc74879d66d2cdcbd9c06ef1f2847d999dbc40c1bc4ce2b7ef6eb10ae3df6"),
                pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8-lean", "encoder.int8.weights", 108_396_544, "9ed03fb88a2d46d89746d000494541661d30244648bb01fee1201a1d521a6e7c"),
                pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8-lean", "decoder.int8.onnx", 2_839, "98824ca1601a7a7041ef6f23cd987484a27c9141deabdafadcf48f76c93f98e8"),
                pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8-lean", "decoder.int8.weights", 4_063_232, "c99cdf1c8e592358bd7cb1951a77881f3aab087889f01b98cdfa290dc172a8fb"),
                pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8-lean", "joiner.int8.onnx", 15_091, "22fac670d3b2c3a90a81c19506567010c98d0afbf9a58fd4a0a7be7c87ad21c1"),
                pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8-lean", "joiner.int8.weights", 1_442_432, "8bed9ef137c2a87bcf6798817e0f96728677b858af7a24ae455bc34c3cc95a83"),
                pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8-lean", "tokens.txt", 10_871, "6191b4853e3654f053c42f6fd184ca53b402987aefdd6ff6baa68034d803ee85"),
                pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8-lean", "cpu.config", 20, "df3e015e389b92d6c5b60d02bef3023485693ee0186c872cf3ce2c5b5dc7470b"),
            ],
            cpu_config: Some("cpu.config"),
            positions: 512,
            window: Window::Input { subsampling: 8 },
        }),
        licence: "CC-BY-4.0",
        attribution: "FastConformer ES by NVIDIA, CC BY 4.0; ONNX export by k2-fsa sherpa-onnx. Training data includes Fisher Spanish (LDC).",
        approx_mib: 159,
    },
    Pack {
        id: "fr-zipformer-2023-04-14",
        languages: &["fr"],
        kind: Kind::Streaming,
        tier: Tier::Light,
        listed: false,
        shippable: true,
        setup: Setup::Transducer,
        // V118-64 Raw until 2026/12/24. On four streams the gate has fewer missing words and fewer errors.
        gated: true,
        dir: "models/sherpa-onnx-streaming-zipformer-fr-2023-04-14",
        encoder: "encoder-epoch-29-avg-9-with-averaged-model.int8.onnx",
        decoder: "decoder-epoch-29-avg-9-with-averaged-model.int8.onnx",
        joiner: "joiner-epoch-29-avg-9-with-averaged-model.int8.onnx",
        tokens: "tokens.txt",
        files: &[
            pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14", "encoder-epoch-29-avg-9-with-averaged-model.int8.onnx", 126_655_903, "47a94a7fdc8dff63d708be4ea0535747640224467f91e238311f1ddbdd09327e"),
            pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14", "decoder-epoch-29-avg-9-with-averaged-model.int8.onnx", 1_307_157, "e72b2b9ed36355bd0dd43433f7dd258e7226ab54c9ef42b28c73ebb785805623"),
            pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14", "joiner-epoch-29-avg-9-with-averaged-model.int8.onnx", 259_572, "fc2f3bb851a15a532c6f2422d53eecd1ca949f12b0897e07a852021c30481711"),
            pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14", "tokens.txt", 4_819, "37fb3f2a7bcb85e5fff3f1f66be04e6fbb05077a22f56d177fe85704e945fb31"),
        ],
        lean: Some(Lean {
            dir: "models/sherpa-onnx-streaming-zipformer-fr-2023-04-14-lean",
            files: &[
                pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14-lean", "encoder-epoch-29-avg-9-with-averaged-model.int8.onnx", 1_528_590, "f4665e185b6f6d33eb4d4e5e1d043572fa1d0c21cc8803d1415549d7367b113a"),
                pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14-lean", "encoder-epoch-29-avg-9-with-averaged-model.int8.weights", 114_032_640, "7954fd2deb9bd2b56caf28b4d15281376da2de06bcccaed32d7265542a04c6b0"),
                pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14-lean", "decoder-epoch-29-avg-9-with-averaged-model.int8.onnx", 4_931, "e78aca9b31dfb9975fd5b42c7c59c4211705a78e846fef2e053d908dc3870fa0"),
                pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14-lean", "decoder-epoch-29-avg-9-with-averaged-model.int8.weights", 1_376_256, "3479f2030adc172de7357bbce4a81a8bb17bf2b5879111dcb6bff337eddcf902"),
                pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14-lean", "joiner-epoch-29-avg-9-with-averaged-model.int8.onnx", 3_667, "24d813029335ec435d89a93c4299155ffdbf6210f28ade4279ccaf6385de0de1"),
                pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14-lean", "joiner-epoch-29-avg-9-with-averaged-model.int8.weights", 256_000, "a0f6fe2edb170a06ce5cfe163af76c57be18c197ec278638764f1dbaaad7b08f"),
                pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14-lean", "tokens.txt", 4_819, "37fb3f2a7bcb85e5fff3f1f66be04e6fbb05077a22f56d177fe85704e945fb31"),
            ],
            cpu_config: None,
            positions: 512,
            window: Window::Chunk { feats: 39, subsampling: 2, left: 64 },
        }),
        licence: "Apache-2.0",
        attribution: "Streaming Zipformer FR (icefall, shaojieli), Apache-2.0; LibriSpeech (CC BY 4.0) + Common Voice 12 (CC0).",
        approx_mib: 105,
    },
    Pack {
        id: "nemotron-3.5-560",
        languages: &["en", "es", "fr"],
        kind: Kind::Streaming,
        tier: Tier::Accurate,
        listed: true,
        // Not in the beta. Its licence text is there: true is all it takes (docs/captions/release.md).
        shippable: false,
        setup: Setup::PerStreamLanguage,
        gated: true,
        dir: "models/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11",
        encoder: "encoder.int8.onnx",
        decoder: "decoder.int8.onnx",
        joiner: "joiner.int8.onnx",
        tokens: "tokens.txt",
        files: &[
            pin!("sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11", "encoder.int8.onnx", 657_601_403, "012e9321373af99021415e0b0eb3ec827b4be3153be6f30d9b448fe65e896e68"),
            pin!("sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11", "decoder.int8.onnx", 14_978_075, "19f9c98fc6d0a2c33a65a43b36fdb2e914c26c0aa9764be3aebc502a1e982fb0"),
            pin!("sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11", "joiner.int8.onnx", 9_504_438, "4101c7c679a0bc30483794b27a059e34e79232aa2068d78d51231a22c8b0d7ce"),
            pin!("sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11", "tokens.txt", 131_440, "729cc103155bafa785f9cd45746cd41cabe97eab7182fc04d594129587958f8a"),
        ],
        lean: None,
        licence: "OpenMDW-1.1",
        attribution: "Nemotron 3.5 ASR Streaming 0.6B by NVIDIA, OpenMDW-1.1; ONNX export by k2-fsa sherpa-onnx.",
        approx_mib: 785,
    },
    // Unlisted: licence unclear (owner 2026/12/17). Developer override only.
    Pack {
        id: "kroko-en",
        languages: &["en"],
        kind: Kind::Streaming,
        tier: Tier::Light,
        listed: false,
        shippable: false,
        setup: Setup::Transducer,
        gated: true,
        dir: "models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06",
        encoder: "encoder.onnx",
        decoder: "decoder.onnx",
        joiner: "joiner.onnx",
        tokens: "tokens.txt",
        files: &[
            pin!("sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06", "encoder.onnx", 70_092_599, "d4881c57449d581e0770fd53fa66c2fdc6cd167d92ece7c715e603defc96d9d4"),
            pin!("sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06", "decoder.onnx", 617_488, "455ba38466fce8d5a57e7db68a323b684079ca4d9e1dd93a740d9b2429aae3b1"),
            pin!("sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06", "joiner.onnx", 336_817, "d406f616736350e2a7df3e39398b78eb2fc1a2ca6973a19d3853fa3227e25b52"),
            pin!("sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06", "tokens.txt", 6_310, "396dbeb5f4858875690716084f54e90d339679d0ba3e6b5b584f3d7589254d2d"),
        ],
        lean: None,
        licence: "unclear (test only)",
        attribution: "Kroko streaming Zipformer EN (Banafo). Test only: not shipped.",
        approx_mib: 164,
    },
];

/// Environment variable for the developer override: a pack id (unlisted ones included).
pub const DEV_OVERRIDE: &str = "CYEX_CAPTIONS_PACK";

pub fn by_id(id: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.id == id)
}

/// The files of a pack that are used under a root.
#[derive(Clone, Copy)]
pub struct Installed {
    pub dir: &'static str,
    pub files: &'static [Pinned],
    pub cpu_config: Option<&'static str>,
}

/// Lean when its folder is there and the set-up stays inside its position tables, else the
/// untrimmed files. An incomplete lean folder is not swapped for the other one: `present` and
/// `verify` report it.
pub fn installed(root: &Path, p: &Pack) -> Installed {
    match &p.lean {
        Some(l) if root.join(l.dir).is_dir() && l.fits(&p.setup, &any::config(p)) => {
            Installed { dir: l.dir, files: l.files, cpu_config: l.cpu_config }
        }
        _ => Installed { dir: p.dir, files: p.files, cpu_config: None },
    }
}

/// The runtime and VAD a pack needs beside its own files: none when it does everything itself.
pub fn base(p: &Pack) -> &'static [Pinned] {
    if p.setup == Setup::Live { &[] } else { BASE }
}

/// Runtime, VAD and the pack's model files all exist under `root`. No hashing.
pub fn present(root: &Path, p: &Pack) -> bool {
    (p.setup == Setup::Live || assets::present(root, BASE)) && assets::present(root, installed(root, p).files)
}

/// Hashes the runtime, VAD and the pack's files.
pub fn verify(root: &Path, p: &Pack) -> Result<(), String> {
    if p.setup != Setup::Live {
        assets::verify(root, BASE)?;
    }
    assets::verify(root, installed(root, p).files)
}

/// The pack for `lang` at `tier`, among the packs `has` says are installed. The chosen tier
/// first; else the other tier's pack for that language. `dev` (the override) wins when it is
/// installed and covers the language. `None`: no installed pack for the language.
pub fn resolve(lang: &str, tier: Tier, dev: Option<&str>, has: impl Fn(&Pack) -> bool) -> Option<&'static Pack> {
    if let Some(p) = dev.and_then(by_id).filter(|p| p.languages.contains(&lang) && has(p)) {
        return Some(p);
    }
    let fits = |p: &&Pack| p.listed && p.languages.contains(&lang) && has(p);
    PACKS
        .iter()
        .filter(fits)
        .find(|p| p.tier == tier)
        .or_else(|| PACKS.iter().find(fits))
}

/// Languages with an installed, listed pack (either tier), in menu order.
pub fn languages(has: impl Fn(&Pack) -> bool) -> Vec<&'static str> {
    LANGUAGES
        .into_iter()
        .filter(|l| PACKS.iter().any(|p| p.listed && p.languages.contains(l) && has(p)))
        .collect()
}

/// Whether an installed pack of `tier` exists (the High accuracy row is shown only then).
pub fn has_tier(tier: Tier, has: impl Fn(&Pack) -> bool) -> bool {
    PACKS.iter().any(|p| p.listed && p.tier == tier && has(p))
}

/// Why a tile gets no captions in its language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spoken {
    Lang(&'static str),
    /// The stream's language is known and not offered.
    Unsupported,
}

/// The language a tile is captioned in (spec 13 priority, without audio language-ID yet):
/// an explicit choice; else the broadcast language hint when offered; else English. `auto`
/// with a hint for a language that isn't offered is `Unsupported` (English captions of
/// another language are noise). An explicit choice not offered is `Unsupported` too.
pub fn spoken(choice: &str, hint: Option<&str>, offered: &[&'static str]) -> Spoken {
    let find = |l: &str| offered.iter().copied().find(|o| o.eq_ignore_ascii_case(l));
    if choice != "auto" {
        return find(choice).map_or(Spoken::Unsupported, Spoken::Lang);
    }
    match hint.map(str::trim).filter(|h| !h.is_empty()) {
        Some(h) => {
            // Twitch's codes: `EN`, `ES`, `FR`, `OTHER`, `ASL`...
            let primary = h.split(['-', '_']).next().unwrap_or(h);
            match find(primary) {
                Some(l) => Spoken::Lang(l),
                None if primary.eq_ignore_ascii_case("other") => default_lang(offered),
                None => Spoken::Unsupported,
            }
        }
        None => default_lang(offered),
    }
}

fn default_lang(offered: &[&'static str]) -> Spoken {
    offered
        .iter()
        .copied()
        .find(|l| *l == "en")
        .map_or(Spoken::Unsupported, Spoken::Lang)
}

#[cfg(test)]
#[path = "packs_tests.rs"]
mod tests;
