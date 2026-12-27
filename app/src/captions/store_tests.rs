//! M5-M7, L14 of `docs/captions/pass7-download-test-plan.md`.

use super::*;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cyex-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn own(path: &Path) -> Root {
    Root { path: path.to_owned(), own: true }
}

/// A file of the right size, `days` old.
fn put(root: &Path, rel: &str, size: u64, days: u64) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let f = std::fs::File::create(p).unwrap();
    f.set_len(size).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(days * 24 * 3600)).unwrap();
}

fn install(root: &Path, files: &[FileSpec], days: u64) {
    for f in files {
        put(root, &f.rel, f.size, days);
    }
}

fn pack(id: &str) -> &'static Pack {
    packs::by_id(id).unwrap()
}

const ES: &str = "tiny-en-es-it-pt";
const FR: &str = "tiny-fr-de";
/// The one that needs the shared files.
const BIG: &str = "nemotron-3.5-560";

#[test]
fn m7_the_variable_wins_and_its_files_are_not_ours() {
    let local = Path::new("A:/data/local");
    assert_eq!(choose(None, Some(local)), Some(own(&local.join("captions"))));
    assert_eq!(choose(Some(OsStr::new("")), Some(local)), Some(own(&local.join("captions"))));
    assert_eq!(choose(Some(OsStr::new("A:/assets")), Some(local)), Some(Root { path: "A:/assets".into(), own: false }));
    assert_eq!(choose(None, None), None);

    let d = dir("m7");
    install(&d, &plan::pack_files(pack(ES)), 30);
    put(&d, "models/x.part", 5, 30);
    let theirs = Root { path: d.clone(), own: false };
    assert!(Model::Speech(pack(ES)).delete(&theirs, &BTreeSet::new()));
    assert!(sweep(&theirs, &plan::known(), &BTreeSet::new(), LEFTOVER));
    assert!(!Model::Speech(pack(ES)).weed(&theirs));
    assert!(Model::Speech(pack(ES)).whole(&d), "nothing was touched");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn m6_the_shared_files_go_with_the_last_model() {
    let d = dir("m6");
    install(&d, &plan::shared(), 0);
    install(&d, &plan::pack_files(pack(ES)), 0);
    install(&d, &plan::pack_files(pack(FR)), 0);
    install(&d, &plan::pack_files(pack(BIG)), 0);
    let t = plan::translation_file(cyex_translate::into_english("es").unwrap());
    install(&d, std::slice::from_ref(&t), 0);
    std::fs::write(d.join("mine.txt"), b"not ours").unwrap();
    let ids = |d: &Path| models(d).iter().map(|m| m.id()).collect::<Vec<_>>();
    if test_build() {
        assert_eq!(ids(&d), [ES, FR, BIG, "spa-eng"]);
    }
    let shared = |d: &Path| plan::shared().iter().all(|f| assets::there(d, &f.rel, f.size));
    assert!(Model::Speech(pack(ES)).delete_leaving(&d));
    assert!(!Model::Speech(pack(ES)).whole(&d) && Model::Speech(pack(FR)).whole(&d) && shared(&d));
    assert!(Model::by_id("spa-eng").unwrap().delete_leaving(&d));
    assert!(!d.join("translate").exists() && shared(&d));
    assert!(Model::Speech(pack(BIG)).delete_leaving(&d));
    assert!(!shared(&d) && Model::Speech(pack(FR)).whole(&d), "V119-23 the rest does without them");
    assert!(Model::Speech(pack(FR)).delete_leaving(&d));
    let left: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, ["mine.txt"]);
    let _ = std::fs::remove_dir_all(&d);
}

impl Model {
    /// As the command does it: marked first.
    fn delete_leaving(self, root: &Path) -> bool {
        // Marks are app-wide; other tests look at the same models.
        let _one = TESTS.lock().unwrap_or_else(PoisonError::into_inner);
        let _leaving = Leaving::start(self.id()).unwrap();
        assert!(Leaving::start(self.id()).is_none(), "not twice at once");
        self.delete(&own(root), &BTreeSet::new())
    }
}

static TESTS: Mutex<()> = Mutex::new(());

#[test]
fn l14_old_leftovers_go_and_whole_models_stay() {
    let _one = TESTS.lock().unwrap_or_else(PoisonError::into_inner);
    let d = dir("l14");
    let (big, fr) = (plan::pack_files(pack(BIG)), plan::pack_files(pack(FR)));
    // One whole file and a piece of the next.
    let es = &big[..2];
    install(&d, &fr, 30);
    // Nemotron stopped after its first file, 8 days ago; Korean yesterday.
    put(&d, &es[0].rel, es[0].size, 8);
    put(&d, &format!("{}.part", es[1].rel), 1_000, 8);
    let ko = plan::pack_files(pack("tiny-ko"));
    put(&d, &format!("{}.part", ko[0].rel), 1_000, 1);
    let there = |rel: &str| d.join(rel).exists();

    // A download that still wants them keeps them.
    let busy: BTreeSet<String> = es.iter().map(|f| f.rel.clone()).collect();
    sweep(&own(&d), &plan::known(), &busy, LEFTOVER);
    assert!(there(&es[0].rel) && there(&format!("{}.part", es[1].rel)));

    sweep(&own(&d), &plan::known(), &BTreeSet::new(), LEFTOVER);
    assert!(!there(&es[0].rel) && !there(&format!("{}.part", es[1].rel)));
    assert!(!d.join(&es[1].rel).parent().unwrap().exists(), "no empty folder left");
    assert!(there(&format!("{}.part", ko[0].rel)), "a young one can still go on");
    assert!(Model::Speech(pack(FR)).whole(&d));
    let _ = std::fs::remove_dir_all(&d);
}

/// V119-23 The models of 0.1.17 and the runtime under them go once something replaced them.
#[test]
fn l16_models_we_no_longer_offer_go() {
    let _one = TESTS.lock().unwrap_or_else(PoisonError::into_inner);
    let d = dir("l16");
    let old: Vec<FileSpec> = ["en-fastconformer-multi-480", "es-fastconformer-1424", "fr-zipformer-2023-04-14"].iter().flat_map(|id| plan::pack_files(pack(id))).chain(plan::shared()).collect();
    install(&d, &old, 30);
    install(&d, &plan::pack_files(pack(FR)), 0);
    assert!(models(&d).iter().all(|m| m.id() == FR), "not in Settings either");
    assert!(sweep(&own(&d), &plan::known(), &BTreeSet::new(), LEFTOVER));
    assert!(old.iter().all(|f| !d.join(&f.rel).exists()));
    assert!(Model::Speech(pack(FR)).whole(&d));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn l15_only_the_wrong_files_of_a_refused_model_go() {
    let d = dir("l15");
    let t = Model::by_id("fra-eng").unwrap();
    let f = t.files().remove(0);
    install(&d, std::slice::from_ref(&f), 0);
    assert!(t.whole(&d), "the size alone looks right");
    assert!(t.weed(&own(&d)));
    assert!(!t.whole(&d));
    assert!(!t.weed(&own(&d)), "nothing left to find");
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(not(feature = "mocks"))]
#[test]
fn d5_a_release_does_not_even_use_a_model_that_is_not_cleared() {
    let d = dir("d5");
    install(&d, &plan::shared(), 0);
    install(&d, &plan::pack_files(pack("en-fastconformer-480")), 0);
    let es = cyex_translate::into_english("es").unwrap();
    install(&d, &[plan::translation_file(es)], 0);
    assert!(!has_pack(&d, pack("en-fastconformer-480")));
    assert_eq!(translation(&d, "es").is_some(), es.shippable, "the translation follows its switch");
    let _ = std::fs::remove_dir_all(&d);
}

/// The licence folder loses what we put there, those of old models too, and nothing else.
#[test]
fn l17_other_files_beside_the_licences_stay() {
    let _one = TESTS.lock().unwrap_or_else(PoisonError::into_inner);
    let d = dir("l17");
    let texts = d.join(plan::TEXTS_DIR);
    let ours = plan::known_texts();
    assert!(ours.contains("about-en-fastconformer-multi-480.txt") && ours.contains("GPL-3.0.txt"));
    for t in &ours {
        put(&texts, t, 10, 0);
    }
    put(&texts, "receipt.pdf", 10, 90);
    put(&texts, "mine/notes.txt", 10, 90);
    super::super::texts::clear(&own(&d));
    assert!(ours.iter().all(|t| !texts.join(t).exists()));
    assert!(texts.join("receipt.pdf").exists() && texts.join("mine/notes.txt").exists());
    std::fs::remove_file(texts.join("receipt.pdf")).unwrap();
    std::fs::remove_dir_all(texts.join("mine")).unwrap();
    super::super::texts::clear(&own(&d));
    assert!(!texts.exists(), "empty: it goes too");
    let _ = std::fs::remove_dir_all(&d);
}

/// A model a running download needs isn't half removed: it stays, and Settings hears it.
#[test]
fn l18_a_model_a_download_needs_stays() {
    let _one = TESTS.lock().unwrap_or_else(PoisonError::into_inner);
    let d = dir("l18");
    install(&d, &plan::pack_files(pack(ES)), 0);
    let es = Model::Speech(pack(ES));
    let all: BTreeSet<String> = plan::pack_files(pack(ES)).into_iter().map(|f| f.rel).collect();
    let detector: BTreeSet<String> = all.iter().filter(|f| f.ends_with(packs::TINY_VAD)).cloned().collect();
    assert_eq!(detector.len(), 1);
    assert!(es.wanted_by(&all) && !es.wanted_by(&detector) && !es.wanted_by(&BTreeSet::new()));
    let _leaving = Leaving::start(es.id());
    assert!(!es.delete(&own(&d), &all), "not gone, so no success");
    assert!(es.whole(&d));
    assert!(es.delete(&own(&d), &detector), "another language's download holds the detector only");
    assert!(!es.whole(&d));
    let _ = std::fs::remove_dir_all(&d);
}
