//! RT1-RT3 of `tests/captions/pass4-test-plan.md`, over a fake backend.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use super::*;
use crate::backend::{BackendError, SpeechDetector};
use crate::engine::Pipeline;
use crate::packs::by_id;

#[derive(Default)]
struct Log {
    loaded: BTreeMap<&'static str, i32>,
    langs: Vec<(&'static str, Option<String>)>,
}

struct Fake {
    pack: &'static str,
    log: Rc<RefCell<Log>>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        *self.log.borrow_mut().loaded.entry(self.pack).or_default() -= 1;
    }
}

struct Never;
impl SpeechDetector for Never {
    fn accept(&mut self, _: &[f32]) -> bool {
        false
    }
    fn reset(&mut self) {}
}

impl RecognitionBackend for Fake {
    type Stream = ();
    fn sample_rate(&self) -> u32 {
        16_000
    }
    fn new_stream(&self) -> Result<(), BackendError> {
        self.new_stream_for(None)
    }
    fn new_stream_for(&self, lang: Option<&str>) -> Result<(), BackendError> {
        self.log.borrow_mut().langs.push((self.pack, lang.map(str::to_owned)));
        Ok(())
    }
    fn accept(&self, _: &mut (), _: &[f32]) {}
    fn input_finished(&self, _: &mut ()) {}
    fn is_ready(&self, _: &()) -> bool {
        false
    }
    fn decode(&self, _: &mut [&mut ()]) {}
    fn text(&self, _: &()) -> String {
        String::new()
    }
    fn is_endpoint(&self, _: &()) -> bool {
        false
    }
    fn reset(&self, _: &mut ()) {}
    fn speech_detector(&self) -> Result<Box<dyn SpeechDetector>, BackendError> {
        Ok(Box::new(Never))
    }
}

fn router(fail: &'static [&'static str]) -> (Router<Fake>, Rc<RefCell<Log>>) {
    let log = Rc::new(RefCell::new(Log::default()));
    let l = log.clone();
    let r = Router::new(Box::new(move |pack: &'static Pack| {
        let cfg = EngineConfig {
            pipeline: Pipeline::Raw,
            max_batch: 1,
            idle_unload: Duration::from_secs(3_600),
            ..EngineConfig::default()
        };
        let l = l.clone();
        let loader: Loader<Fake> = Box::new(move || {
            if fail.contains(&pack.id) {
                return Err(BackendError::Model("missing".into()));
            }
            *l.borrow_mut().loaded.entry(pack.id).or_default() += 1;
            Ok(Fake { pack: pack.id, log: l.clone() })
        });
        (cfg, loader)
    }), Box::new(|_| panic!("not here")));
    (r, log)
}

const EN: &str = "en-fastconformer-480";
const ES: &str = "es-fastconformer-1424";
const FR: &str = "fr-zipformer-2023-04-14";
const BIG: &str = "nemotron-3.5-560";
const G: Generation = Generation(1);

fn p(id: &str) -> &'static Pack {
    by_id(id).unwrap()
}

fn live(log: &Rc<RefCell<Log>>) -> Vec<&'static str> {
    log.borrow().loaded.iter().filter(|(_, n)| **n > 0).map(|(k, _)| *k).collect()
}

/// RT1 one pack per language in use.
#[test]
fn rt1_one_pack_per_language() {
    let (mut r, log) = router(&[]);
    r.open(SessionId(1), G, p(EN), Some("en")).unwrap();
    r.open(SessionId(2), G, p(EN), Some("en")).unwrap();
    assert_eq!(r.loads, 1);
    assert_eq!(live(&log), vec![EN]);
    r.open(SessionId(3), G, p(ES), Some("es")).unwrap();
    assert_eq!(r.loads, 2);
    assert_eq!(live(&log), vec![EN, ES]);
    assert_eq!(r.loaded(), vec![EN, ES]);
    // Every loaded model is loaded exactly once.
    assert!(log.borrow().loaded.values().all(|n| *n <= 1));
}

/// RT2 a swap unloads the old pack at once when no one uses it; a shared pack stays.
#[test]
fn rt2_clean_swap() {
    let (mut r, log) = router(&[]);
    r.open(SessionId(1), G, p(EN), Some("en")).unwrap();
    r.open(SessionId(2), G, p(EN), Some("en")).unwrap();
    // Tier change for session 1 only: EN stays (session 2).
    r.open(SessionId(1), G, p(BIG), Some("en")).unwrap();
    assert_eq!(live(&log), vec![EN, BIG]);
    // Session 2 too: EN goes at once.
    r.open(SessionId(2), G, p(BIG), Some("en")).unwrap();
    assert_eq!(live(&log), vec![BIG]);
    // Language change inside the same pack: same model, new language on the stream.
    r.open(SessionId(2), G, p(BIG), Some("fr")).unwrap();
    assert_eq!(r.loads, 2);
    assert_eq!(log.borrow().langs.last(), Some(&(BIG, Some("fr".into()))));
    // Everything closed: the last pack stays warm (the worker exits after the app's idle).
    r.close(SessionId(1));
    r.close(SessionId(2));
    assert_eq!(live(&log), vec![BIG]);
    // A new language after that: the idle pack goes before the new one loads.
    r.open(SessionId(3), G, p(FR), Some("fr")).unwrap();
    assert_eq!(live(&log), vec![FR]);
}

/// RT3 the cap: every language at once is fine (V118-56: French was refused beside English and
/// Spanish); one pack more is refused, nothing loaded, and opens once one is free.
#[test]
fn rt3_cap() {
    let (mut r, log) = router(&[]);
    r.open(SessionId(1), G, p(EN), Some("en")).unwrap();
    r.open(SessionId(2), G, p(ES), Some("es")).unwrap();
    r.open(SessionId(3), G, p(FR), Some("fr")).unwrap();
    assert!(matches!(r.open(SessionId(4), G, p(BIG), Some("en")), Err(RouteError::TooMany)));
    assert_eq!(live(&log), vec![EN, ES, FR]);
    assert_eq!(r.session_count(), 3);
    r.close(SessionId(1));
    assert_eq!(live(&log), vec![ES, FR]);
    r.open(SessionId(4), G, p(BIG), Some("en")).unwrap();
    assert_eq!(live(&log), vec![ES, FR, BIG]);
}

/// A pack that fails to load leaves nothing behind and doesn't count against the cap.
#[test]
fn failed_load_leaves_nothing() {
    let (mut r, log) = router(&[ES]);
    r.open(SessionId(1), G, p(EN), Some("en")).unwrap();
    assert!(matches!(r.open(SessionId(2), G, p(ES), Some("es")), Err(RouteError::Engine(_))));
    assert_eq!(live(&log), vec![EN]);
    assert_eq!(r.session_count(), 1);
    r.open(SessionId(3), G, p(FR), Some("fr")).unwrap();
    assert_eq!(live(&log), vec![EN, FR]);
}
