//! LM7 (files) and LM8 of `tests/captions/pass6-memory-plan.md`.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use super::*;
use crate::adapters::segment::Segment;
use crate::any;
use crate::backend::{BackendError, RecognitionBackend, SpeechDetector};
use crate::engine::Engine;
use crate::packs::{self, PACKS, by_id};
use crate::session::{Generation, SessionId};

const LEAN: [&str; 4] = ["en-fastconformer-multi-480", "en-fastconformer-480", "es-fastconformer-1424", "fr-zipformer-2023-04-14"];

/// The standard packs (and the first English one) have lean files, pinned like the rest, every sidecar included.
#[test]
fn lean_packs_are_pinned() {
    for p in PACKS {
        assert_eq!(p.lean.is_some(), LEAN.contains(&p.id), "{}", p.id);
        let Some(l) = &p.lean else { continue };
        assert_ne!(l.dir, p.dir, "{}: a folder of its own", p.id);
        for f in l.files {
            assert!(f.rel.starts_with(&format!("{}/", l.dir)), "{}", f.rel);
            assert_eq!(f.sha256.len(), 64);
        }
        let pinned = |name: &str| l.files.iter().any(|f| f.rel == format!("{}/{name}", l.dir));
        for m in [p.encoder, p.decoder, p.joiner] {
            assert!(pinned(m) && pinned(&m.replace(".onnx", ".weights")), "{}: {m}", p.id);
        }
        assert!(pinned(p.tokens));
        assert!(l.cpu_config.is_none_or(pinned));
        // The tokens are the same file.
        let sha = |set: &[crate::assets::Pinned]| set.iter().find(|f| f.rel.ends_with("/tokens.txt")).map(|f| f.sha256);
        assert_eq!(sha(l.files), sha(p.files));
        // Arena off for Spanish only.
        assert_eq!(l.cpu_config.is_some(), p.id == "es-fastconformer-1424", "{}", p.id);
    }
}

/// LM8 every standard set-up stays within its position tables.
#[test]
fn lm8_standard_packs_fit() {
    let r = |id: &str| {
        let p = by_id(id).unwrap();
        let l = p.lean.as_ref().unwrap();
        assert_eq!(l.positions, 512);
        assert!(l.fits(&p.setup, &any::config(p)), "{id}");
        reach(l.window, &p.setup, &any::config(p))
    };
    // 65 feature frames / 8 + 70 cached; 39 / 2 + 64 cached; 16,26 s of audio.
    assert_eq!(r("en-fastconformer-multi-480"), 79);
    assert_eq!(r("en-fastconformer-480"), 79);
    assert_eq!(r("fr-zipformer-2023-04-14"), 84);
    assert_eq!(r("es-fastconformer-1424"), 205);
}

/// LM8 a longer Spanish segment, or a longer queue, passes the tables and is refused.
#[test]
fn lm8_a_longer_segment_does_not_fit() {
    let p = by_id("es-fastconformer-1424").unwrap();
    let l = p.lean.as_ref().unwrap();
    let c = any::config(p);
    let with = |len: usize| {
        let Setup::Segments { partial_every, min_chars, model_type, cut_search, late_from, partial_late, .. } = p.setup else {
            panic!("segments")
        };
        Setup::Segments { partial_every, min_chars, model_type, max_len: len, cut_search, late_from, partial_late }
    };
    assert!(l.fits(&with(20 * 16_000), &c));
    assert!(l.fits(&with(34 * 16_000), &c));
    assert!(!l.fits(&with(35 * 16_000), &c));
    assert!(!l.fits(&p.setup, &EngineConfig { queue_cap: 40 * 16_000, ..c }));
    // Without a segment limit there is no bound at all.
    assert!(!l.fits(&Setup::Transducer, &c));
}

/// Backend over the real `Segment` that only records the longest input it was given.
struct Longest(SegConfig, Rc<Cell<usize>>);

struct Loud;
impl SpeechDetector for Loud {
    fn accept(&mut self, s: &[f32]) -> bool {
        s.iter().any(|x| x.abs() > 0.05)
    }
    fn reset(&mut self) {}
}

impl RecognitionBackend for Longest {
    type Stream = Segment;
    fn sample_rate(&self) -> u32 {
        16_000
    }
    fn new_stream(&self) -> Result<Segment, BackendError> {
        Ok(Segment::default())
    }
    fn accept(&self, s: &mut Segment, a: &[f32]) {
        s.accept(a);
    }
    fn input_finished(&self, s: &mut Segment) {
        s.finish();
    }
    fn is_ready(&self, s: &Segment) -> bool {
        s.ready(&self.0)
    }
    fn decode(&self, streams: &mut [&mut Segment]) {
        for s in streams.iter_mut() {
            self.1.set(self.1.get().max(s.audio(&self.0).len()));
            s.set_text("a word".into(), &self.0);
        }
    }
    fn text(&self, s: &Segment) -> String {
        s.text().to_owned()
    }
    fn is_endpoint(&self, s: &Segment) -> bool {
        s.endpoint()
    }
    fn reset(&self, s: &mut Segment) {
        s.reset();
    }
    fn speech_detector(&self) -> Result<Box<dyn SpeechDetector>, BackendError> {
        Ok(Box::new(Loud))
    }
}

/// LM8 the bound holds in the real engine and segment code when the worker stalls and the queue
/// arrives in lumps: speech and pauses of every length, a step only every so often.
#[test]
fn lm8_no_decode_is_longer_than_the_bound() {
    let p = by_id("es-fastconformer-1424").unwrap();
    let seg = p.setup.segments().unwrap();
    let c = any::config(p);
    let bound = longest_input(&seg, &c);
    let longest = Rc::new(Cell::new(0));
    let l = longest.clone();
    let mut e = Engine::new(c, Box::new(move || Ok(Longest(seg, l.clone()))));
    let (id, g) = (SessionId(1), Generation(1));
    e.add_session(id, g).unwrap();
    let mut x = 7u32;
    let mut rnd = |n: u32| {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (x >> 8) % n
    };
    let mut at = 0.0;
    for _ in 0..4_000 {
        let amp = if rnd(10) == 0 { 0.0 } else { 0.3 };
        let frame = vec![amp; 1_600 * (1 + rnd(10) as usize)];
        e.push(id, g, at, &frame).unwrap();
        at += frame.len() as f64 / 16_000.0;
        // Up to about 11 s late: the queue overflows now and then.
        if rnd(20) == 0 {
            e.step(Instant::now());
        }
    }
    e.finish(id).unwrap();
    e.step(Instant::now());
    let got = longest.get();
    assert!(got > seg.max_len, "the test pushes past the segment limit: {got}");
    assert!(got <= bound, "{got} > {bound}");
}

fn tree(name: &str, sets: &[&[crate::assets::Pinned]]) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cyex-lean-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for f in sets.iter().copied().flatten() {
        blank(&d, f);
    }
    d
}

/// The file's size without its content.
fn blank(root: &Path, f: &crate::assets::Pinned) {
    let p = root.join(f.rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::File::create(p).unwrap().set_len(f.size).unwrap();
}

fn used(root: &Path, id: &str) -> &'static str {
    packs::installed(root, by_id(id).unwrap()).dir
}

/// LM7 lean files win when their folder is there; one missing sidecar makes the pack not present
/// and `verify` fail, also with the untrimmed files beside it.
#[test]
fn lm7_a_missing_sidecar_is_not_present() {
    for id in LEAN {
        let p = by_id(id).unwrap();
        let l = p.lean.as_ref().unwrap();
        let d = tree(id, &[l.files, p.files]);
        assert_eq!(used(&d, id), l.dir);
        assert!(crate::assets::present(&d, l.files));
        for f in l.files {
            std::fs::remove_file(d.join(f.rel)).unwrap();
            assert!(!packs::present(&d, p), "{}", f.rel);
            assert!(packs::verify(&d, p).is_err());
            assert_eq!(used(&d, id), l.dir, "a damaged lean pack is an error, not a silent swap");
            blank(&d, f);
        }
        // No lean folder at all: the untrimmed pack.
        std::fs::remove_dir_all(d.join(l.dir)).unwrap();
        assert_eq!(used(&d, id), p.dir);
        let _ = std::fs::remove_dir_all(&d);
    }
}
