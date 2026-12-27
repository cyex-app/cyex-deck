//! Pass 7: what a language needs on disk, and what is missing. Pure look-ups; the app downloads.
//!
//! Every file is pinned here by size and hash, so nothing the host says is trusted or even asked
//! for: the app requests `<base>/<sha256>` and refuses anything else. Files keep their address for
//! good, and a new model gets new ones. The host's manifest (`host-manifest.json`) lists what to
//! upload; the app never reads it.

use std::collections::BTreeSet;
use std::path::Path;

use cyex_translate::PackInfo;

use crate::any;
use crate::assets::{self, Pinned};
use crate::packs::{self, BASE, PACKS, Pack, Setup, Tier};

/// The format of `host-manifest.json`.
pub const MANIFEST_FORMAT: u32 = 1;

/// Environment variable of the test that rewrites `host-manifest.json`.
pub const MANIFEST_WRITE: &str = "CYEX_CAPTIONS_MANIFEST_WRITE";

/// One file to have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSpec {
    /// Where it belongs under the captions folder.
    pub rel: String,
    pub size: u64,
    /// Also its name on the host.
    pub sha256: &'static str,
}

impl From<&Pinned> for FileSpec {
    fn from(p: &Pinned) -> Self {
        Self { rel: p.rel.into(), size: p.size, sha256: p.sha256 }
    }
}

/// The files of a pack that we hand out: the lean ones where the set-up allows them.
pub fn shipped(p: &Pack) -> &'static [Pinned] {
    match &p.lean {
        Some(l) if l.fits(&p.setup, &any::config(p)) => l.files,
        _ => p.files,
    }
}

/// The runtime and the VAD, which every model shares.
pub fn shared() -> Vec<FileSpec> {
    BASE.iter().map(FileSpec::from).collect()
}

pub fn pack_files(p: &Pack) -> Vec<FileSpec> {
    shipped(p).iter().map(FileSpec::from).collect()
}

pub fn translation_file(t: &PackInfo) -> FileSpec {
    FileSpec { rel: format!("{}/{}", cyex_translate::DIR, t.file), size: t.size, sha256: t.sha256 }
}

/// What captions in one language need.
pub struct Plan {
    pub pack: &'static Pack,
    pub translation: Option<&'static PackInfo>,
    pub files: Vec<FileSpec>,
}

impl Plan {
    /// Names the download: two tiles that need the same share it.
    pub fn key(&self) -> String {
        match self.translation {
            Some(t) => format!("{}+{}", self.pack.id, t.pair),
            None => self.pack.id.into(),
        }
    }

    pub fn missing(&self, root: &Path) -> Vec<FileSpec> {
        self.files.iter().filter(|f| !assets::there(root, &f.rel, f.size)).cloned().collect()
    }
}

pub fn bytes(files: &[FileSpec]) -> u64 {
    files.iter().map(|f| f.size).sum()
}

/// May this build use a pack or translation? `test`: test builds may use the ones whose licence
/// isn't cleared for handing out.
pub fn allowed(shippable: bool, test: bool) -> bool {
    shippable || test
}

/// The translation into English this build may use.
pub fn translation(lang: &str, test: bool) -> Option<&'static PackInfo> {
    cyex_translate::into_english(lang).filter(|t| allowed(t.shippable, test))
}

/// The files for captions in `lang` at `tier`, with English if `english` and there is a pack for it.
/// A language without a pack in that tier gets the other tier's. `None`: not offered, or no runtime
/// for this system.
pub fn plan(lang: &str, tier: Tier, english: bool, test: bool) -> Option<Plan> {
    let pack = packs::resolve(lang, tier, None, |p| allowed(p.shippable, test))?;
    let translation = if english { translation(lang, test) } else { None };
    // No runtime for this system.
    if pack.setup != Setup::Live && BASE.is_empty() {
        return None;
    }
    let mut files: Vec<FileSpec> = packs::base(pack).iter().map(FileSpec::from).collect();
    files.extend(pack_files(pack));
    files.extend(translation.map(translation_file));
    Some(Plan { pack, translation, files })
}

/// Every pack this build may offer.
pub fn offered(test: bool) -> impl Iterator<Item = &'static Pack> {
    PACKS.iter().filter(move |p| p.listed && allowed(p.shippable, test) && (p.setup == Setup::Live || !BASE.is_empty()))
}

/// The folder of the licence texts, in the captions folder. The app has the texts built in
/// (`ui/public/licences`) and puts them there with the first model.
pub const TEXTS_DIR: &str = "licences";

/// The texts that belong to the runtime and the VAD.
pub const SHARED_TEXTS: &[&str] =
    &["Apache-2.0.txt", "about-shared.txt", "onnxruntime-third-party.txt", "onnxruntime.txt", "sherpa-onnx.txt", "silero-vad.txt"];

/// The licence texts that have to go out with a pack: the licence, who made it and what we changed.
pub fn pack_texts(p: &Pack) -> Vec<String> {
    let licence = match p.licence {
        "Apache-2.0" => Some("Apache-2.0.txt"),
        "CC-BY-4.0" => Some("CC-BY-4.0.txt"),
        "OpenMDW-1.1" => Some("OpenMDW-1.1.txt"),
        "GPL-3.0-or-later" => Some("GPL-3.0.txt"),
        _ => None,
    };
    // TinyASR brings its own copy of the speech detector.
    let detector = (p.setup == Setup::Live).then_some("silero-vad.txt");
    licence.into_iter().chain(detector).map(str::to_owned).chain([format!("about-{}.txt", p.id)]).collect()
}

/// As `pack_texts`. The teacher models are under CC BY 4.0.
pub fn translation_texts(t: &PackInfo) -> Vec<String> {
    vec!["Apache-2.0.txt".into(), "CC-BY-4.0.txt".into(), format!("about-{}.txt", t.pair)]
}

/// Every text for what this build offers, once.
pub fn texts(test: bool) -> BTreeSet<String> {
    let translations = cyex_translate::PACKS.iter().filter(|t| allowed(t.shippable, test));
    let packs = offered(test).flat_map(pack_texts).chain(translations.flat_map(translation_texts));
    let runtime = offered(test).any(|p| !packs::base(p).is_empty());
    SHARED_TEXTS.iter().filter(|_| runtime).map(|t| (*t).to_owned()).chain(packs).collect()
}

/// Every licence text that ever lay beside the models, those of models no longer offered included.
pub fn known_texts() -> BTreeSet<String> {
    let packs = PACKS.iter().flat_map(pack_texts).chain(cyex_translate::PACKS.iter().flat_map(translation_texts));
    SHARED_TEXTS.iter().map(|t| (*t).to_owned()).chain(packs).collect()
}

/// Every file this build knows a place for, untrimmed models included (for the clean-up).
pub fn known() -> Vec<FileSpec> {
    let lean = PACKS.iter().filter_map(|p| p.lean.as_ref()).flat_map(|l| l.files);
    let mut all: Vec<FileSpec> = BASE.iter().chain(PACKS.iter().flat_map(|p| p.files)).chain(lean).map(FileSpec::from).collect();
    all.extend(cyex_translate::PACKS.iter().map(translation_file));
    all
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
