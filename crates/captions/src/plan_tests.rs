//! D1-D7 of `docs/captions/pass7-download-test-plan.md`.

use std::path::PathBuf;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::*;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cyex-plan-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn put(root: &Path, f: &FileSpec, size: u64) {
    let p = root.join(&f.rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::File::create(p).unwrap().set_len(size).unwrap();
}

/// D1 V119-23 one model and its speech detector; the runtime, the VAD and four files for Nemotron.
#[test]
fn d1_files_per_language() {
    let base = if cfg!(windows) { 4 } else { 3 };
    assert_eq!(shared().len(), base);
    let of = [("en", "tiny-en-es-it-pt"), ("es", "tiny-en-es-it-pt"), ("it", "tiny-en-es-it-pt"), ("fr", "tiny-fr-de"), ("de", "tiny-fr-de"), ("ko", "tiny-ko")];
    for (lang, id) in of {
        let p = plan(lang, Tier::Light, false, true).unwrap();
        assert_eq!((p.pack.id, p.key().as_str(), p.files.len()), (id, id, 2));
        assert!(p.translation.is_none());
        assert!(bytes(&p.files) < 45_000_000, "{lang}: one small download");
    }
    for lang in ["en", "es", "fr"] {
        let p = plan(lang, Tier::Accurate, false, true).unwrap();
        assert_eq!((p.pack.id, p.files.len()), ("nemotron-3.5-560", base + 4));
        for f in &p.files {
            assert!(f.size > 0 && f.sha256.len() == 64, "{}", f.rel);
        }
    }
    assert!(plan("ja", Tier::Light, false, true).is_none());
}

/// D2 the translation comes only when English is asked for.
#[test]
fn d2_english() {
    for (lang, file) in [("es", "translate/spa-eng.pack"), ("fr", "translate/fra-eng.pack"), ("de", "translate/deu-eng.pack"), ("it", "translate/ita-eng.pack")] {
        let (without, with) = (plan(lang, Tier::Light, false, true).unwrap(), plan(lang, Tier::Light, true, true).unwrap());
        assert_eq!(with.files.len(), without.files.len() + 1);
        assert_eq!(with.files.last().unwrap().rel, file);
        assert_ne!(with.key(), without.key());
    }
    for lang in ["en", "ko"] {
        assert!(plan(lang, Tier::Light, true, true).unwrap().translation.is_none());
    }
}

/// D3 what is there isn't fetched again; a cut-off file isn't there.
#[test]
fn d3_missing() {
    let d = tmp("d3");
    let p = plan("es", Tier::Light, true, true).unwrap();
    assert_eq!(bytes(&p.missing(&d)), bytes(&p.files));
    // The speech detector came with another language.
    let detector = plan("fr", Tier::Light, false, true).unwrap().files.pop().unwrap();
    put(&d, &detector, detector.size);
    let left = p.missing(&d);
    assert_eq!(left.len(), p.files.len() - 1);
    for f in &left {
        put(&d, f, f.size);
    }
    assert!(p.missing(&d).is_empty());
    put(&d, &left[0], left[0].size - 1);
    assert_eq!(p.missing(&d), vec![left[0].clone()]);
    let _ = std::fs::remove_dir_all(&d);
}

/// D4 every pin is the real file. Needs the caption assets: `CYEX_CAPTIONS_ASSETS`.
#[test]
fn d4_pins_are_the_files() {
    let Some(root) = std::env::var_os("CYEX_CAPTIONS_ASSETS").map(PathBuf::from) else { return };
    for f in known() {
        let b = std::fs::read(root.join(&f.rel)).unwrap_or_else(|e| panic!("{}: {e}", f.rel));
        let hash: String = Sha256::digest(&b).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!((b.len() as u64, hash.as_str()), (f.size, f.sha256), "{}", f.rel);
    }
}

/// D5 a release build never plans a file whose licence isn't cleared.
#[test]
fn d5_only_cleared_packs_in_a_release() {
    let blocked: Vec<&str> = PACKS.iter().filter(|p| !p.shippable).map(|p| p.id).collect();
    assert_eq!(blocked, ["en-fastconformer-480", "nemotron-3.5-560", "kroko-en"]);
    assert!(offered(false).all(|p| p.shippable && p.listed));
    for lang in packs::LANGUAGES {
        // One switch for both directions.
        assert_eq!(translation(lang, false).is_some(), cyex_translate::SHIPPED && !matches!(lang, "en" | "ko"), "{lang}");
        for tier in [Tier::Light, Tier::Accurate] {
            if let Some(p) = plan(lang, tier, true, false) {
                assert!(p.pack.shippable && p.translation.is_none_or(|t| t.shippable), "{lang}");
                let off = PACKS.iter().filter(|p| !p.shippable).flat_map(pack_files);
                let off: Vec<FileSpec> = off.chain(cyex_translate::PACKS.iter().filter(|t| !t.shippable).map(translation_file)).collect();
                assert!(p.files.iter().all(|f| !off.contains(f)), "{lang}");
            }
        }
    }
    assert!(!offered(true).any(|p| p.id == "kroko-en"), "unlisted stays unlisted");
}

/// D6 every language in a release build has its Standard model (English since the CC BY 4.0 one).
#[test]
fn d6_standard_models_are_cleared() {
    for lang in packs::LANGUAGES {
        let p = |test| plan(lang, Tier::Light, false, test).unwrap().pack;
        assert_eq!((p(false).tier, p(false).id), (Tier::Light, p(true).id), "{lang}");
    }
}

/// N1 (Rust side) every pack a release hands out has its licence text here, whole.
#[test]
fn n1_shipped_packs_have_their_texts() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/public/licences");
    for name in texts(false) {
        assert!(dir.join(&name).metadata().is_ok_and(|m| m.len() > 200), "{name}");
    }
    for p in PACKS.iter().filter(|p| p.shippable) {
        assert_eq!(pack_texts(p).len(), if p.setup == Setup::Live { 3 } else { 2 }, "{}: no text for {}", p.id, p.licence);
    }
}

fn manifest() -> Value {
    let list = |files: Vec<FileSpec>| files.iter().map(|f| f.sha256).collect::<Vec<_>>();
    let listed = PACKS.iter().filter(|p| p.listed);
    let base = |b: &[Pinned]| b.iter().map(FileSpec::from).collect::<Vec<_>>();
    let (windows, linux) = (base(packs::BASE_WINDOWS), base(packs::BASE_LINUX));
    let mut files: Vec<FileSpec> = [windows.clone(), linux.clone()].concat();
    files.extend(listed.clone().flat_map(pack_files));
    files.extend(cyex_translate::PACKS.iter().map(translation_file));
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    files.dedup_by(|a, b| a.sha256 == b.sha256);
    json!({
        "format": MANIFEST_FORMAT,
        "about": "Files the app downloads from <base>/<sha256>. Upload only what a pack with \"shippable\": true needs, and its \"texts\" from ui/public/licences.",
        "shared": list(windows),
        "sharedLinux": list(linux),
        "sharedTexts": SHARED_TEXTS,
        "packs": listed.map(|p| json!({
            "id": p.id, "languages": p.languages, "accurate": p.tier == Tier::Accurate,
            "licence": p.licence, "shippable": p.shippable, "runtime": !packs::base(p).is_empty(), "files": list(pack_files(p)), "texts": pack_texts(p),
        })).collect::<Vec<_>>(),
        "translations": cyex_translate::PACKS.iter().map(|t| json!({
            "id": t.pair, "from": t.source, "shippable": t.shippable, "files": [t.sha256], "texts": translation_texts(t),
        })).collect::<Vec<_>>(),
        "files": files.iter().map(|f| json!({ "path": f.rel, "size": f.size, "sha256": f.sha256 })).collect::<Vec<_>>(),
    })
}

/// D7 the checked-in manifest is this code's.
#[test]
fn d7_manifest_is_current() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("host-manifest.json");
    let want = manifest();
    if std::env::var_os(MANIFEST_WRITE).is_some() {
        std::fs::write(&path, serde_json::to_string_pretty(&want).unwrap() + "\n").unwrap();
    }
    let have: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(have, want, "run the test once with {MANIFEST_WRITE}=1");
    let hashes: Vec<&Value> = have["files"].as_array().unwrap().iter().map(|f| &f["sha256"]).collect();
    let mut once = hashes.clone();
    once.sort_by_key(|v| v.to_string());
    once.dedup();
    assert_eq!(hashes.len(), once.len(), "every file once");
}
