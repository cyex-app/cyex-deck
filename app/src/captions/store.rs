//! Captions pass 7: the models on disk. Where they live, which are there, and how they go.
//!
//! Only files this build has pins for are ever touched, and only in the app's own folder: with
//! `CYEX_CAPTIONS_ASSETS` (test builds only) the files are somebody else's and stay as they are.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use cyex_captions::assets;
use cyex_captions::packs::{self, PACKS, Pack};
use cyex_captions::plan::{self, FileSpec};
use cyex_translate::PackInfo;

use super::fetch::part_path;

/// What a stopped download left behind goes after this long.
pub const LEFTOVER: Duration = Duration::from_secs(7 * 24 * 3600);

/// The captions folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub path: PathBuf,
    /// The app's own: it may download into it and delete from it.
    pub own: bool,
}

/// `captions` in the app's local data folder; test builds take `CYEX_CAPTIONS_ASSETS` first.
pub fn root() -> Option<Root> {
    #[cfg(feature = "mocks")]
    let var = std::env::var_os("CYEX_CAPTIONS_ASSETS");
    #[cfg(not(feature = "mocks"))]
    let var: Option<std::ffi::OsString> = None;
    choose(var.as_deref(), crate::paths::current().map(|d| d.local.as_path()))
}

fn choose(var: Option<&OsStr>, local: Option<&Path>) -> Option<Root> {
    match var.filter(|v| !v.is_empty()) {
        Some(v) => Some(Root { path: v.into(), own: false }),
        None => local.map(|l| Root { path: l.join("captions"), own: true }),
    }
}

/// Test builds may use models whose licence isn't cleared for handing out.
pub fn test_build() -> bool {
    #[cfg(feature = "mocks")]
    {
        // Shows what a release build offers.
        std::env::var_os("CYEX_CAPTIONS_CLEARED_MOCK").is_none()
    }
    #[cfg(not(feature = "mocks"))]
    false
}

/// Models on their way out: nothing new may start on them.
static LEAVING: LazyLock<Mutex<BTreeSet<&'static str>>> = LazyLock::new(Mutex::default);

fn leaving() -> std::sync::MutexGuard<'static, BTreeSet<&'static str>> {
    LEAVING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Marks a model as leaving until dropped.
pub struct Leaving(&'static str);

impl Leaving {
    /// `None`: it is being removed already.
    pub fn start(id: &'static str) -> Option<Self> {
        // Not `then_some`: a refused one would be made anyway, and its drop unmarks the model.
        let new = leaving().insert(id);
        new.then(|| Self(id))
    }
}

impl Drop for Leaving {
    fn drop(&mut self) {
        leaving().remove(self.0);
    }
}

/// The pack can caption now: this build may use it and its files are there. No hashing.
pub fn has_pack(root: &Path, p: &Pack) -> bool {
    plan::allowed(p.shippable, test_build()) && !leaving().contains(p.id) && packs::present(root, p)
}

/// The translation from `lang` into English that can be used now.
pub fn translation(root: &Path, lang: &str) -> Option<&'static PackInfo> {
    let t = plan::translation(lang, test_build())?;
    let f = plan::translation_file(t);
    (!leaving().contains(t.pair) && assets::there(root, &f.rel, f.size)).then_some(t)
}

/// The files of a pack on disk: what is used, and the untrimmed ones if they are there too.
fn pack_files(p: &Pack) -> Vec<FileSpec> {
    let lean = p.lean.as_ref().map_or(&[][..], |l| l.files);
    lean.iter().chain(p.files).map(FileSpec::from).collect()
}

fn whole(root: &Path, files: &[FileSpec]) -> bool {
    files.iter().all(|f| assets::there(root, &f.rel, f.size))
}

fn whole_pack(root: &Path, p: &Pack) -> bool {
    let used: Vec<FileSpec> = packs::installed(root, p).files.iter().map(FileSpec::from).collect();
    whole(root, &used)
}

/// The files a complete model needs. V119-23 Models we no longer offer count for nothing: what
/// replaced them is a download of its own, and they would lie there unused.
fn needed(root: &Path) -> BTreeSet<String> {
    let mut keep = BTreeSet::new();
    for p in PACKS.iter().filter(|p| p.listed && whole_pack(root, p) && !leaving().contains(p.id)) {
        keep.extend(pack_files(p).into_iter().chain(packs::base(p).iter().map(FileSpec::from)).map(|f| f.rel));
    }
    for t in &cyex_translate::PACKS {
        let f = plan::translation_file(t);
        if whole(root, std::slice::from_ref(&f)) && !leaving().contains(t.pair) {
            keep.insert(f.rel);
        }
    }
    keep
}

/// Deletes of `files` what no complete model needs, if it is older than `age`. `busy`: files a
/// download is still after. `false`: something is still in use.
pub fn sweep(root: &Root, files: &[FileSpec], busy: &BTreeSet<String>, age: Duration) -> bool {
    if !root.own {
        return true;
    }
    let keep = needed(&root.path);
    if keep.is_empty() {
        super::texts::clear(root);
    }
    let old = |p: &Path| {
        let changed = p.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        changed.elapsed().unwrap_or_default() >= age
    };
    let mut clean = true;
    for f in files.iter().filter(|f| !busy.contains(&f.rel)) {
        let dest = root.path.join(&f.rel);
        let part = part_path(&dest);
        let whole = (!keep.contains(&f.rel)).then_some(&dest);
        for p in whole.into_iter().chain([&part]).filter(|p| p.is_file() && old(p)) {
            clean &= std::fs::remove_file(p).is_ok();
        }
        // Empty folders go up to the root; the first one with something in it ends it.
        for dir in dest.ancestors().skip(1).take_while(|d| *d != root.path) {
            if std::fs::remove_dir(dir).is_err() {
                break;
            }
        }
    }
    clean
}

/// A model as Settings lists it.
#[derive(Clone, Copy)]
pub enum Model {
    Speech(&'static Pack),
    Translation(&'static PackInfo),
}

impl Model {
    pub fn by_id(id: &str) -> Option<Self> {
        let translation = || cyex_translate::PACKS.iter().find(|t| t.pair == id).map(Self::Translation);
        packs::by_id(id).map(Self::Speech).or_else(translation)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Speech(p) => p.id,
            Self::Translation(t) => t.pair,
        }
    }

    fn files(self) -> Vec<FileSpec> {
        match self {
            Self::Speech(p) => pack_files(p),
            Self::Translation(t) => vec![plan::translation_file(t)],
        }
    }

    /// A running download needs all of it. One file in common, like the speech detector, is no reason to stay.
    pub fn wanted_by(self, busy: &BTreeSet<String>) -> bool {
        self.files().iter().all(|f| busy.contains(&f.rel))
    }

    pub fn whole(self, root: &Path) -> bool {
        match self {
            Self::Speech(p) => whole_pack(root, p),
            Self::Translation(t) => whole(root, &[plan::translation_file(t)]),
        }
    }

    /// What it takes on disk, without the shared files.
    pub fn bytes(self, root: &Path) -> u64 {
        self.files().iter().filter(|f| assets::there(root, &f.rel, f.size)).map(|f| f.size).sum()
    }

    /// Deletes the model, and the shared files after the last one. `false`: still in use.
    pub fn delete(self, root: &Root, busy: &BTreeSet<String>) -> bool {
        let mut files = self.files();
        files.extend(plan::shared());
        // A download that started just now may have kept it.
        sweep(root, &files, busy, Duration::ZERO) && !(root.own && self.whole(&root.path))
    }

    /// Hashes the files a recogniser refused and deletes the ones that aren't the pinned ones, so
    /// that they are downloaded again. `true`: some were.
    pub fn weed(self, root: &Root) -> bool {
        if !root.own {
            return false;
        }
        let mut files = self.files();
        if matches!(self, Self::Speech(_)) {
            files.extend(plan::shared());
        }
        let mut bad = false;
        for f in files {
            let path = root.path.join(&f.rel);
            if path.is_file() && !assets::is(&path, f.sha256).unwrap_or(false) {
                bad |= std::fs::remove_file(&path).is_ok();
            }
        }
        bad
    }
}

/// Every complete model under `root`, speech first.
pub fn models(root: &Path) -> Vec<Model> {
    let speech = PACKS.iter().filter(|p| p.listed && plan::allowed(p.shippable, test_build())).map(Model::Speech);
    let all = speech.chain(cyex_translate::PACKS.iter().map(Model::Translation));
    all.filter(|m| m.whole(root) && !leaving().contains(m.id())).collect()
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
