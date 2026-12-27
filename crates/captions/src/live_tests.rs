//! V119-23. With the real models: `CYEX_CAPTIONS_ASSETS=<dir> cargo test -p cyex-captions live -- --ignored`.

use super::*;
use crate::packs::{self, TINY_VAD};

fn word(text: &str, start: f32, join: bool) -> Word {
    Word { text: text.into(), start, end: start + 0.2, join }
}

#[test]
fn words_become_a_line_with_its_times() {
    let l = line(&[word("Hola,", 1.0, false), word(" ", 1.1, false), word("mundo", 1.5, false), word(".", 2.0, true)]).unwrap();
    assert_eq!(l.0, "Hola, mundo.");
    assert!((l.1 - 1.0).abs() < 1e-6 && (l.2 - 2.2).abs() < 1e-6);
    assert_eq!(line(&[]), None);
    assert_eq!(line(&[word(" ", 0.0, false)]), None);
    // A model stuck on a word (or a singer).
    let again: Vec<Word> = (0..12).map(|i| word("mega,", i as f32, false)).collect();
    assert_eq!(line(&again).unwrap().0, "mega, mega, mega,");
}

#[test]
fn a_model_that_is_not_there_is_an_error_and_leaves_no_session() {
    let mut e = LiveEngine::new(Box::new(|| LiveModel::load(Path::new("nowhere.tzf"), Path::new("nowhere.onnx"))));
    assert!(matches!(e.add_session_in(SessionId(1), Generation(0), Some("es")), Err(EngineError::Backend(BackendError::Model(_)))));
    assert!(!e.is_loaded() && e.session_count() == 0);
    assert!(matches!(e.push_i16(SessionId(1), Generation(0), 0.0, &[0; 160]), Err(EngineError::UnknownSession)));
}

struct Run {
    e: LiveEngine,
    pcm: Vec<i16>,
    out: Vec<CaptionEvent>,
}

const ID: SessionId = SessionId(7);

impl Run {
    /// Speech of the test set: `<assets>/fixtures/v1/eval/<file>`.
    fn new(pack: &str, lang: &str, files: &[&str]) -> Self {
        let root = std::path::PathBuf::from(std::env::var_os("CYEX_CAPTIONS_ASSETS").expect("CYEX_CAPTIONS_ASSETS"));
        let p = packs::by_id(pack).unwrap();
        packs::verify(&root, p).unwrap();
        let dir = root.join(p.dir);
        let (model, vad) = (dir.join(p.encoder), dir.join(TINY_VAD));
        let mut e = LiveEngine::new(Box::new(move || LiveModel::load(&model, &vad)));
        e.add_session_in(ID, Generation(1), Some(lang)).unwrap();
        let mut pcm = Vec::new();
        for f in files {
            let wav = std::fs::read(root.join("fixtures/v1/eval").join(f)).unwrap();
            let at = wav.windows(4).position(|w| w == b"data").unwrap() + 8;
            pcm.extend(wav[at..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)));
            pcm.extend([0; 16_000 * 4]);
        }
        Self { e, pcm, out: Vec::new() }
    }

    /// From second `from` to `to`, as the app sends it: 150 ms at a time, at media time `base` on.
    fn play(&mut self, generation: u32, base: f64, from: f64, to: f64) {
        let (a, b) = ((from * RATE) as usize, ((to * RATE) as usize).min(self.pcm.len()));
        for (i, c) in self.pcm[a..b].chunks(2_400).enumerate() {
            self.e.push_i16(ID, Generation(generation), base + i as f64 * 0.15, c).unwrap();
            self.out.extend(self.e.step());
        }
    }

    fn finals(&self) -> Vec<&CaptionEvent> {
        self.out.iter().filter(|e| e.kind == CueKind::Final).collect()
    }
}

fn first(root: &str, n: usize) -> Vec<String> {
    let dir = std::path::PathBuf::from(std::env::var_os("CYEX_CAPTIONS_ASSETS").unwrap()).join("fixtures/v1/eval").join(root);
    let mut all: Vec<String> = std::fs::read_dir(dir).unwrap().map(|f| format!("{root}/{}", f.unwrap().file_name().to_string_lossy())).collect();
    all.sort();
    all.truncate(n);
    all
}

#[test]
#[ignore = "needs CYEX_CAPTIONS_ASSETS"]
fn lines_grow_and_end_in_order_with_media_times() {
    let files = first("es/A01", 3);
    let mut r = Run::new("tiny-en-es-it-pt", "es", &files.iter().map(String::as_str).collect::<Vec<_>>());
    let secs = r.pcm.len() as f64 / RATE;
    r.play(1, 1_000.0, 0.0, secs);
    assert!(r.finals().len() >= 3, "{:?}", r.finals());
    let (mut cue, mut revision) = (0, 0);
    for e in &r.out {
        assert_eq!((e.cue, e.revision), (cue, revision + 1), "{e:?}");
        assert!(e.start >= 999.9 && e.end <= 1_000.2 + secs && e.start <= e.end, "{e:?}");
        assert!(!e.text.trim().is_empty());
        (cue, revision) = if e.kind == CueKind::Final { (cue + 1, 0) } else { (cue, revision + 1) };
    }
    assert!(r.out.iter().filter(|e| e.kind == CueKind::Partial).count() > 10);
}

#[test]
#[ignore = "needs CYEX_CAPTIONS_ASSETS"]
fn a_hidden_tile_gets_finished_lines_and_the_open_one_when_it_shows() {
    let files = first("es/A01", 4);
    let mut r = Run::new("tiny-en-es-it-pt", "es", &files.iter().map(String::as_str).collect::<Vec<_>>());
    let secs = r.pcm.len() as f64 / RATE;
    r.e.set_hidden(ID, true);
    r.play(1, 0.0, 0.0, secs);
    assert!(r.out.iter().all(|e| e.kind == CueKind::Final));
    assert!(r.finals().len() >= 4, "every sentence still ends: {:?}", r.finals());
    // In the middle of the first sentence again: what was heard so far is there at the next frame.
    let mut r = Run::new("tiny-en-es-it-pt", "es", &[&files[0]]);
    r.e.set_hidden(ID, true);
    r.play(1, 0.0, 0.0, 3.0);
    assert!(r.out.is_empty(), "{:?}", r.out);
    r.e.set_hidden(ID, false);
    r.play(1, 3.0, 3.0, 3.9);
    assert!(r.out.first().is_some_and(|e| e.kind == CueKind::Partial && e.text.split(' ').count() > 3), "{:?}", r.out);
}

#[test]
#[ignore = "needs CYEX_CAPTIONS_ASSETS"]
fn a_seek_forgets_what_was_heard_and_keeps_the_language() {
    let files = first("ko/A01", 2);
    let mut r = Run::new("tiny-ko", "ko", &files.iter().map(String::as_str).collect::<Vec<_>>());
    r.play(1, 0.0, 0.0, 4.0);
    let old = r.out.len();
    r.play(2, 500.0, 0.0, 14.0);
    assert!(r.out[old..].iter().all(|e| e.generation == Generation(2) && e.start >= 499.9), "{:?}", &r.out[old..]);
    assert_eq!(r.out[old].cue, 0);
    assert!(matches!(r.e.push_i16(ID, Generation(1), 0.0, &[0; 160]), Err(EngineError::Stale)));
    let hangul = |c: char| ('\u{ac00}'..='\u{d7a3}').contains(&c);
    assert!(r.finals().iter().any(|e| e.text.chars().filter(|c| hangul(*c)).count() > 5), "{:?}", r.finals());
}

/// A stream nobody speaks on: the audio isn't kept, and the first sentence after it comes whole and in time.
#[test]
#[ignore = "needs CYEX_CAPTIONS_ASSETS"]
fn half_an_hour_of_silence_costs_no_memory_and_no_words() {
    let files = first("es/A01", 1);
    let mut r = Run::new("tiny-en-es-it-pt", "es", &[&files[0]]);
    let secs = r.pcm.len() as f64 / RATE;
    r.play(1, 0.0, 0.0, secs);
    let want: Vec<String> = r.finals().iter().map(|e| e.text.clone()).collect();
    assert!(!want.is_empty());
    let mut r = Run::new("tiny-en-es-it-pt", "es", &[&files[0]]);
    let mut silence = vec![0_i16; 1_800 * 16_000];
    silence.append(&mut r.pcm);
    r.pcm = silence;
    let mut most = 0;
    for m in 0..30 {
        r.play(1, f64::from(m) * 60.0, f64::from(m) * 60.0, f64::from(m + 1) * 60.0);
        most = most.max(r.e.sessions[&ID].ear.hearing.held());
    }
    assert!(r.out.is_empty(), "{:?}", r.out);
    assert!(most <= 12 * 16_000, "{most} samples");
    r.play(1, 1_800.0, 1_800.0, 1_800.0 + secs);
    let got: Vec<String> = r.finals().iter().map(|e| e.text.clone()).collect();
    assert_eq!(got, want);
    assert!(r.finals().iter().all(|e| e.start >= 1_799.9 && e.end <= 1_800.2 + secs), "{:?}", r.finals());
}
