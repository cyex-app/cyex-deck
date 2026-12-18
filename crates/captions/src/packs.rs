//! Captions pass 4: the model registry. Which model pack captions which language, at which
//! tier, with which files (pinned by SHA-256), licence and set-up (owner's decision 2026/12/17,
//! `tests/captions/decisions.md` pass 3):
//!
//! - Standard (light, default): EN = NeMo streaming FastConformer 480 ms int8 (gated);
//!   ES = NeMo FastConformer ES 1424 h int8 on VAD segments with 1 s partials (gated; pass 5:
//!   10 s segments cut at a pause, 2 s partials past 4 s);
//!   FR = streaming Zipformer FR 2023-04-14 int8 (raw).
//! - High accuracy (opt-in): Nemotron 3.5 streaming 560 ms int8, one model for en/es/fr with the
//!   language set per stream (gated).
//! - Kroko EN: unlisted (unclear licence); only a developer override reaches it.
//!
//! Pure data and look-ups: nothing here loads anything. `present` only looks for files (the CC
//! button); `verify` hashes them in the worker right before a load.

use std::path::Path;

use crate::assets::{self, Pinned};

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
}

pub struct Pack {
    pub id: &'static str,
    pub languages: &'static [&'static str],
    pub kind: Kind,
    pub tier: Tier,
    /// Offered to users. Unlisted packs only load through the developer override.
    pub listed: bool,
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
    pub licence: &'static str,
    pub attribution: &'static str,
    /// Worker memory with one stream, measured (pass 3, isolated worker), MiB.
    pub approx_mib: u32,
}

/// Offered languages, in menu order.
pub const LANGUAGES: [&str; 3] = ["en", "es", "fr"];

/// Most packs loaded at once. Two light packs already pass the 200-300 MB target (EN + ES is
/// about 670 MiB); a third language waits until one is free.
pub const MAX_LOADED: usize = 2;

const RT: &str = "runtime/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib/lib";

/// Runtime and VAD: every pack needs them.
#[cfg(windows)]
pub const BASE: &[Pinned] = &[
    Pinned {
        rel: "runtime/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib/lib/onnxruntime.dll",
        sha256: "422d776ab0e3218260f7f628fcb84606aaa5c21116f720c8619a6da5e0b2e0f9",
    },
    Pinned {
        rel: "runtime/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib/lib/onnxruntime_providers_shared.dll",
        sha256: "0190137dee4933261c065c5d030c3568a68c7aa43cad942b4726a07011738bc2",
    },
    Pinned {
        rel: "runtime/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib/lib/sherpa-onnx-c-api.dll",
        sha256: "ea2b0a61d57160b737360d27431921c5b306beb42215684ffe4494c9aee07e72",
    },
    Pinned {
        rel: "dl/silero_vad.onnx",
        sha256: "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6",
    },
];

/// No runtime build for other systems yet (Linux is a later stage).
#[cfg(not(windows))]
pub const BASE: &[Pinned] = &[];

pub const RUNTIME_DIR: &str = RT;
pub const VAD: &str = "dl/silero_vad.onnx";

macro_rules! pin {
    ($dir:literal, $file:literal, $sha:literal) => {
        Pinned {
            rel: concat!("models/", $dir, "/", $file),
            sha256: $sha,
        }
    };
}

pub const PACKS: &[Pack] = &[
    Pack {
        id: "en-fastconformer-480",
        languages: &["en"],
        kind: Kind::Streaming,
        tier: Tier::Light,
        listed: true,
        setup: Setup::Transducer,
        gated: true,
        dir: "models/sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8",
        encoder: "encoder.int8.onnx",
        decoder: "decoder.int8.onnx",
        joiner: "joiner.int8.onnx",
        tokens: "tokens.txt",
        files: &[
            pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8", "encoder.int8.onnx", "100c5616929a131b5b3c8c8ab0d83aaba2cdcae163acd8d190b4e5ffa5f7d051"),
            pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8", "decoder.int8.onnx", "4f04431988472f8c7b815f942aa6901976929c9e22353029681fcdb262da0164"),
            pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8", "joiner.int8.onnx", "d2d8e7290a6a8245a83ed211aa0dd8cdf8effb8a7c64fe392399561111b52f30"),
            pin!("sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8", "tokens.txt", "618dc110fc2213886b52e063ff42329bbdf37a266ca7705184090fa5f39f3131"),
        ],
        licence: "CC-BY-4.0",
        attribution: "FastConformer streaming EN by NVIDIA, CC BY 4.0; ONNX export by k2-fsa sherpa-onnx. Training data includes LDC corpora (Fisher, Switchboard, WSJ).",
        approx_mib: 218,
    },
    Pack {
        id: "es-fastconformer-1424",
        languages: &["es"],
        kind: Kind::Segment,
        tier: Tier::Light,
        listed: true,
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
            pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8", "encoder.int8.onnx", "17bde3c5005f7a9d0614336ea13db7d2c3c1c4efcacfa380e962b36d768b907e"),
            pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8", "decoder.int8.onnx", "e759e0c04faa31526c34a96927bd8c69574e9b5e83360559b4f924be98f89f0e"),
            pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8", "joiner.int8.onnx", "78f941bcda8d7e3d43b89a8fd805a8e77e99d06bde4c6ceedc9ec423ee4d04bd"),
            pin!("sherpa-onnx-nemo-fast-conformer-transducer-es-1424-int8", "tokens.txt", "6191b4853e3654f053c42f6fd184ca53b402987aefdd6ff6baa68034d803ee85"),
        ],
        licence: "CC-BY-4.0",
        attribution: "FastConformer ES by NVIDIA, CC BY 4.0; ONNX export by k2-fsa sherpa-onnx. Training data includes Fisher Spanish (LDC).",
        approx_mib: 322,
    },
    Pack {
        id: "fr-zipformer-2023-04-14",
        languages: &["fr"],
        kind: Kind::Streaming,
        tier: Tier::Light,
        listed: true,
        setup: Setup::Transducer,
        gated: false,
        dir: "models/sherpa-onnx-streaming-zipformer-fr-2023-04-14",
        encoder: "encoder-epoch-29-avg-9-with-averaged-model.int8.onnx",
        decoder: "decoder-epoch-29-avg-9-with-averaged-model.int8.onnx",
        joiner: "joiner-epoch-29-avg-9-with-averaged-model.int8.onnx",
        tokens: "tokens.txt",
        files: &[
            pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14", "encoder-epoch-29-avg-9-with-averaged-model.int8.onnx", "47a94a7fdc8dff63d708be4ea0535747640224467f91e238311f1ddbdd09327e"),
            pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14", "decoder-epoch-29-avg-9-with-averaged-model.int8.onnx", "e72b2b9ed36355bd0dd43433f7dd258e7226ab54c9ef42b28c73ebb785805623"),
            pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14", "joiner-epoch-29-avg-9-with-averaged-model.int8.onnx", "fc2f3bb851a15a532c6f2422d53eecd1ca949f12b0897e07a852021c30481711"),
            pin!("sherpa-onnx-streaming-zipformer-fr-2023-04-14", "tokens.txt", "37fb3f2a7bcb85e5fff3f1f66be04e6fbb05077a22f56d177fe85704e945fb31"),
        ],
        licence: "Apache-2.0",
        attribution: "Streaming Zipformer FR (icefall, shaojieli), Apache-2.0; LibriSpeech (CC BY 4.0) + Common Voice 12 (CC0).",
        approx_mib: 176,
    },
    Pack {
        id: "nemotron-3.5-560",
        languages: &["en", "es", "fr"],
        kind: Kind::Streaming,
        tier: Tier::Accurate,
        listed: true,
        setup: Setup::PerStreamLanguage,
        gated: true,
        dir: "models/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11",
        encoder: "encoder.int8.onnx",
        decoder: "decoder.int8.onnx",
        joiner: "joiner.int8.onnx",
        tokens: "tokens.txt",
        files: &[
            pin!("sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11", "encoder.int8.onnx", "012e9321373af99021415e0b0eb3ec827b4be3153be6f30d9b448fe65e896e68"),
            pin!("sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11", "decoder.int8.onnx", "19f9c98fc6d0a2c33a65a43b36fdb2e914c26c0aa9764be3aebc502a1e982fb0"),
            pin!("sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11", "joiner.int8.onnx", "4101c7c679a0bc30483794b27a059e34e79232aa2068d78d51231a22c8b0d7ce"),
            pin!("sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11", "tokens.txt", "729cc103155bafa785f9cd45746cd41cabe97eab7182fc04d594129587958f8a"),
        ],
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
        setup: Setup::Transducer,
        gated: true,
        dir: "models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06",
        encoder: "encoder.onnx",
        decoder: "decoder.onnx",
        joiner: "joiner.onnx",
        tokens: "tokens.txt",
        files: &[
            pin!("sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06", "encoder.onnx", "d4881c57449d581e0770fd53fa66c2fdc6cd167d92ece7c715e603defc96d9d4"),
            pin!("sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06", "decoder.onnx", "455ba38466fce8d5a57e7db68a323b684079ca4d9e1dd93a740d9b2429aae3b1"),
            pin!("sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06", "joiner.onnx", "d406f616736350e2a7df3e39398b78eb2fc1a2ca6973a19d3853fa3227e25b52"),
            pin!("sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06", "tokens.txt", "396dbeb5f4858875690716084f54e90d339679d0ba3e6b5b584f3d7589254d2d"),
        ],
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

/// Runtime, VAD and the pack's model files all exist under `root`. No hashing.
pub fn present(root: &Path, p: &Pack) -> bool {
    assets::present(root, BASE) && assets::present(root, p.files)
}

/// Hashes the runtime, VAD and the pack's files.
pub fn verify(root: &Path, p: &Pack) -> Result<(), String> {
    assets::verify(root, BASE)?;
    assets::verify(root, p.files)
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
