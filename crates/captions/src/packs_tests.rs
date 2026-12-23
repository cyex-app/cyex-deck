//! P1-P7 and S4 of `tests/captions/pass4-test-plan.md`.

use std::path::PathBuf;

use super::*;

fn all(_: &Pack) -> bool {
    true
}

fn only(ids: &'static [&'static str]) -> impl Fn(&Pack) -> bool {
    move |p| ids.contains(&p.id)
}

/// P1 every pack is fully described.
#[test]
fn p1_manifest_shape() {
    let mut ids: Vec<&str> = PACKS.iter().map(|p| p.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), PACKS.len(), "unique ids");
    for p in PACKS {
        assert!(!p.languages.is_empty(), "{}", p.id);
        assert!(!p.licence.is_empty() && !p.attribution.is_empty(), "{}", p.id);
        assert!(p.approx_mib > 0, "{}", p.id);
        assert_eq!(p.files.len(), 4, "{}: encoder, decoder, joiner, tokens", p.id);
        for f in p.files {
            assert!(!f.rel.starts_with('/') && !f.rel.contains(".."), "{}", f.rel);
            assert!(f.rel.starts_with(p.dir), "{} under {}", f.rel, p.dir);
            assert_eq!(f.sha256.len(), 64);
            assert!(f.sha256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        }
        for name in [p.encoder, p.decoder, p.joiner, p.tokens] {
            assert!(p.files.iter().any(|f| f.rel.ends_with(&format!("/{name}"))), "{}: {name} pinned", p.id);
        }
    }
    for f in BASE {
        assert_eq!(f.sha256.len(), 64);
    }
}

/// P2 Kroko is never offered, only reachable by the developer override.
#[test]
fn p2_kroko_unlisted() {
    let kroko = by_id("kroko-en").expect("still known for tests");
    assert!(!kroko.listed);
    for lang in ["en", "es", "fr", "ko", "de"] {
        for tier in [Tier::Light, Tier::Accurate] {
            assert_ne!(resolve(lang, tier, None, all).map(|p| p.id), Some("kroko-en"));
        }
    }
    assert_eq!(resolve("en", Tier::Light, Some("kroko-en"), all).map(|p| p.id), Some("kroko-en"));
    assert_eq!(resolve("en", Tier::Accurate, Some("kroko-en"), all).map(|p| p.id), Some("kroko-en"));
    // The override covers English only; other languages resolve as usual.
    assert_eq!(resolve("fr", Tier::Light, Some("kroko-en"), all).map(|p| p.id), Some("fr-zipformer-2023-04-14"));
    // Not installed: no override.
    assert_eq!(
        resolve("en", Tier::Light, Some("kroko-en"), only(&["en-fastconformer-multi-480"])).map(|p| p.id),
        Some("en-fastconformer-multi-480")
    );
    assert!(!languages(only(&["kroko-en"])).contains(&"en"), "an unlisted pack advertises nothing");
}

/// P3 language x tier -> pack.
#[test]
fn p3_resolution() {
    let r = |l, t| resolve(l, t, None, all).map(|p| p.id);
    assert_eq!(r("en", Tier::Light), Some("en-fastconformer-multi-480"));
    assert_eq!(r("es", Tier::Light), Some("es-fastconformer-1424"));
    assert_eq!(r("fr", Tier::Light), Some("fr-zipformer-2023-04-14"));
    for l in ["en", "es", "fr"] {
        assert_eq!(r(l, Tier::Accurate), Some("nemotron-3.5-560"));
    }
    assert_eq!(by_id("nemotron-3.5-560").map(|p| p.setup), Some(Setup::PerStreamLanguage));
    for l in ["ko", "de", "", "auto"] {
        assert_eq!(r(l, Tier::Light), None);
        assert_eq!(r(l, Tier::Accurate), None);
    }
}

/// P4 only languages with installed files are advertised; runtime/VAD missing = nothing.
#[test]
fn p4_languages_follow_files() {
    let d = std::env::temp_dir().join(format!("cyex-packs-p4-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let put = |set: &[Pinned]| {
        for f in set {
            let p: PathBuf = d.join(f.rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            // The right size, no content.
            std::fs::File::create(p).unwrap().set_len(f.size).unwrap();
        }
    };
    let has = |p: &Pack| present(&d, p);
    assert!(languages(has).is_empty());
    put(by_id("fr-zipformer-2023-04-14").unwrap().files);
    if cfg!(windows) {
        assert!(languages(has).is_empty(), "no runtime or VAD yet");
        put(BASE);
        assert_eq!(languages(has), vec!["fr"]);
        put(by_id("en-fastconformer-multi-480").unwrap().files);
        put(by_id("es-fastconformer-1424").unwrap().files);
        assert_eq!(languages(has), vec!["en", "es", "fr"]);
        assert!(!has_tier(Tier::Accurate, has));
        assert!(has_tier(Tier::Light, has));
        std::fs::remove_file(d.join(BASE[0].rel)).unwrap();
        assert!(languages(has).is_empty(), "runtime gone");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// P5 a missing tier falls back to the other one.
#[test]
fn p5_tier_fallback() {
    let light = only(&["en-fastconformer-multi-480", "es-fastconformer-1424", "fr-zipformer-2023-04-14"]);
    assert_eq!(resolve("es", Tier::Accurate, None, &light).map(|p| p.id), Some("es-fastconformer-1424"));
    let big = only(&["nemotron-3.5-560"]);
    assert_eq!(resolve("fr", Tier::Light, None, &big).map(|p| p.id), Some("nemotron-3.5-560"));
    assert_eq!(languages(&big), vec!["en", "es", "fr"]);
    assert!(has_tier(Tier::Accurate, &big) && !has_tier(Tier::Light, &big));
}

/// P6 a tampered file of one pack fails that pack only.
#[test]
fn p6_pinned_per_pack() {
    let d = std::env::temp_dir().join(format!("cyex-packs-p6-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let p = by_id("fr-zipformer-2023-04-14").unwrap();
    for f in p.files.iter().chain(BASE) {
        let path = d.join(f.rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"not the model").unwrap();
    }
    let e = verify(&d, p).unwrap_err();
    assert!(e.contains("not the pinned"), "{e}");
    assert!(verify(&d, by_id("en-fastconformer-480").unwrap()).is_err(), "missing files");
    let _ = std::fs::remove_dir_all(&d);
}

/// P7 each pack's set-up is the one measured in pass 3.
#[test]
fn p7_setup() {
    let es = by_id("es-fastconformer-1424").unwrap();
    assert_eq!(es.kind, Kind::Segment);
    assert!(es.gated);
    let Setup::Segments { partial_every, min_chars, model_type, .. } = es.setup else {
        panic!("ES runs on segments");
    };
    assert_eq!((partial_every, min_chars, model_type), (16_000, 2, "nemo_transducer"));
    let fr = by_id("fr-zipformer-2023-04-14").unwrap();
    assert!(!fr.gated, "FR runs raw (pass 3: E3-ZFR-r)");
    assert!(fr.encoder.contains(".int8."));
    for id in ["en-fastconformer-multi-480", "en-fastconformer-480", "nemotron-3.5-560"] {
        let p = by_id(id).unwrap();
        assert!(p.gated && p.kind == Kind::Streaming, "{id}");
    }
    assert_eq!(Tier::from_setting("accurate"), Tier::Accurate);
    for v in ["standard", "", "ACCURATE", "x"] {
        assert_eq!(Tier::from_setting(v), Tier::Light);
    }
}

/// ES2 (pass 5): the ES pack cuts at 10 s at a pause (searched over the last 3 s, owner decision
/// 2026/12/18) and slows its partials to every 2 s past 4 s.
#[test]
fn es2_segment_setup() {
    let es = by_id("es-fastconformer-1424").unwrap();
    assert_eq!(
        es.setup,
        Setup::Segments {
            partial_every: 16_000,
            min_chars: 2,
            model_type: "nemo_transducer",
            max_len: 160_000,
            cut_search: 48_000,
            late_from: 64_000,
            partial_late: 32_000,
        }
    );
}

/// S4 the language a tile is captioned in.
#[test]
fn s4_auto_language() {
    let all3 = ["en", "es", "fr"];
    assert_eq!(spoken("fr", Some("ES"), &all3), Spoken::Lang("fr"), "explicit wins");
    assert_eq!(spoken("es", None, &all3), Spoken::Lang("es"));
    assert_eq!(spoken("ko", None, &all3), Spoken::Unsupported);
    assert_eq!(spoken("auto", Some("ES"), &all3), Spoken::Lang("es"));
    assert_eq!(spoken("auto", Some("fr"), &all3), Spoken::Lang("fr"));
    assert_eq!(spoken("auto", Some("en-gb"), &all3), Spoken::Lang("en"));
    assert_eq!(spoken("auto", None, &all3), Spoken::Lang("en"));
    assert_eq!(spoken("auto", Some(""), &all3), Spoken::Lang("en"));
    assert_eq!(spoken("auto", Some("OTHER"), &all3), Spoken::Lang("en"));
    assert_eq!(spoken("auto", Some("KO"), &all3), Spoken::Unsupported);
    assert_eq!(spoken("auto", Some("DE"), &all3), Spoken::Unsupported);
    // Only French installed: auto without a hint has nothing.
    assert_eq!(spoken("auto", None, &["fr"]), Spoken::Unsupported);
    assert_eq!(spoken("auto", Some("FR"), &["fr"]), Spoken::Lang("fr"));
}
