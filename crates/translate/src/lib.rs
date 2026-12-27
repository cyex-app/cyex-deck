//! Translates finished caption lines on the CPU, one line at a time on one thread.
//!
//! [`Pack`] maps a model file, [`Translator`] turns text into text, and [`protect`] holds the
//! rules around a line: what must stay as it is, and when the source is the better answer.
//! [`sentence`] takes a line of several sentences apart.
//!
//! A pack must be the exact file from [`PACKS`]. [`Pack::open`] rejects damaged files, but only
//! the hash tells whether the weights are the right ones, and the caller checks that.

mod engine;
#[allow(unsafe_code)]
mod kernel;
#[allow(unsafe_code)]
mod map;
mod math;
mod pack;
pub mod protect;
pub mod sentence;
mod tokens;

#[cfg(test)]
mod hostile_tests;

pub use engine::{Limits, MAX_TEXT_BYTES, MAX_TOKENS, Translator};
pub use kernel::Kernel;
pub use pack::Pack;

/// Whether this CPU has a fast kernel. Without one it still works, but slowly.
pub fn supported() -> bool {
    Kernel::best() != Kernel::Portable
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("can't read the pack: {0}")]
    Io(#[from] std::io::Error),
    #[error("the pack is damaged: {0}")]
    Damaged(&'static str),
    #[error("not supported on this CPU")]
    Unsupported,
    #[error("nothing to translate")]
    Empty,
    #[error("the text is too long")]
    TooLong,
    #[error("the model doesn't know this text")]
    Unknown,
    #[error("no end within the token limit")]
    Unfinished,
    #[error("cancelled")]
    Cancelled,
}

/// The one switch for the translation. `true`: release builds offer English and hand the packs out.
/// `false`: a release build has no "Show: English" at all (test builds keep it).
///
/// On since the owner's decision of 2026/12/23: the models say Apache-2.0 and their makers that they may
/// be used commercially; the training data is CC BY-NC-SA 4.0. How to take it back without a new
/// version: docs/captions/release.md.
/// After a change run the manifest test once (docs/captions/release.md).
pub const SHIPPED: bool = true;

/// A model file the engine is tested with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackInfo {
    pub pair: &'static str,
    /// ISO 639-1 codes.
    pub source: &'static str,
    pub target: &'static str,
    pub file: &'static str,
    pub size: u64,
    /// SHA-256 of the whole file, lower-case hex.
    pub sha256: &'static str,
    /// Whether the licence allows us to hand it out. Release builds leave the others alone.
    pub shippable: bool,
}

/// The packs' folder under the caption assets.
pub const DIR: &str = "translate";

/// The pack from a language into English.
pub fn into_english(source: &str) -> Option<&'static PackInfo> {
    PACKS.iter().find(|p| p.source == source && p.target == "en")
}

/// The tiled packs (sixteen outputs interleaved). The untiled ones have the same names and
/// sizes but another hash, and give nonsense here.
pub const PACKS: [PackInfo; 4] = [
    PackInfo {
        pair: "spa-eng",
        source: "es",
        target: "en",
        file: "spa-eng.pack",
        size: 18_669_284,
        sha256: "80ad4cdc203a5bbcfbf262744b243bb1b88e2793061c8c1cb89352ab8f08bee1",
        shippable: SHIPPED,
    },
    PackInfo {
        pair: "fra-eng",
        source: "fr",
        target: "en",
        file: "fra-eng.pack",
        size: 18_667_712,
        sha256: "4238c7bb9e76de91d7a4ea0df6c4a5f7fdf3312863c35e89faf0fd6af8f337cd",
        shippable: SHIPPED,
    },
    // V119-23 German and Italian passed the same test (2026/12/27). Their licence has the same open
    // point as the two above, and the owner hasn't said yes to these yet.
    PackInfo {
        pair: "deu-eng",
        source: "de",
        target: "en",
        file: "deu-eng.pack",
        size: 18_663_579,
        sha256: "812aa71f08de0b1950285fa70abc1a16b0d2ae02262c26932a7ae0fedd9e1fa8",
        shippable: false,
    },
    PackInfo {
        pair: "ita-eng",
        source: "it",
        target: "en",
        file: "ita-eng.pack",
        size: 18_667_288,
        sha256: "0be7045f24f3a391be467321a812a8b65f1586543c0edaf700f8b58abff7e573",
        shippable: false,
    },
];
