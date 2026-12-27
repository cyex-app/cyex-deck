//! LM7 of `tests/captions/pass6-memory-plan.md`, over the real worker exe and model files: a
//! damaged or missing file of a lean pack is `NoModel`, and the worker lives on. Needs the assets:
//!
//! ```text
//! CYEX_CAPTIONS_ASSETS=<dir> cargo test -p cyex-caption-worker --test packs -- --ignored
//! ```

use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use cyex_captions::assets::Pinned;
use cyex_captions::packs::{self, Pack};
use cyex_captions::wire::{self, FromWorker, OpenError, ToWorker};
use cyex_captions::{Generation, SessionId};

const STANDARD: [&str; 5] = ["en-fastconformer-multi-480", "es-fastconformer-1424", "tiny-ko", "tiny-en-es-it-pt", "fr-zipformer-2023-04-14"];

struct Worker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next: u64,
}

impl Worker {
    fn start(assets: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_cyex-caption-worker"))
            .arg("--assets")
            .arg(assets)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self { child, stdin, stdout, next: 0 }
    }

    /// Opens a session on `pack` and closes it again.
    fn open(&mut self, pack: &str) -> Result<(), OpenError> {
        self.next += 1;
        let id = SessionId(self.next);
        let open = ToWorker::Open { session: id, generation: Generation(1), pack: pack.into(), lang: self::pack(pack).languages[0].into(), translate: false };
        let mut buf = Vec::new();
        open.encode(&mut buf).unwrap();
        self.stdin.write_all(&buf).unwrap();
        let result = loop {
            assert!(wire::read_frame(&mut self.stdout, &mut buf).unwrap(), "the worker ended");
            if let FromWorker::Opened { session, result } = FromWorker::decode(&buf).unwrap() {
                assert_eq!(session, id);
                break result;
            }
        };
        buf.clear();
        ToWorker::Close { session: id }.encode(&mut buf).unwrap();
        self.stdin.write_all(&buf).unwrap();
        result
    }

    /// Ends it the way the app does: how long it took and whether it ended by itself, cleanly.
    fn end(mut self) -> (Duration, bool) {
        drop(self.stdin);
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(5) {
            if let Some(s) = self.child.try_wait().unwrap() {
                return (t.elapsed(), s.success());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        (t.elapsed(), false)
    }
}

fn assets() -> PathBuf {
    std::env::var_os("CYEX_CAPTIONS_ASSETS").map(PathBuf::from).expect("CYEX_CAPTIONS_ASSETS")
}

/// A tree with the runtime, the VAD and the lean files of `ids`, hard links where possible.
fn tree(name: &str, ids: &[&str]) -> PathBuf {
    let to = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&to);
    for f in packs::BASE.iter().chain(ids.iter().flat_map(|id| files(pack(id)))) {
        let (a, b) = (assets().join(f.rel), to.join(f.rel));
        std::fs::create_dir_all(b.parent().unwrap()).unwrap();
        if std::fs::hard_link(&a, &b).is_err() {
            std::fs::copy(&a, &b).unwrap();
        }
    }
    to
}

fn files(p: &'static Pack) -> &'static [Pinned] {
    p.lean.as_ref().map_or(p.files, |l| l.files)
}

fn pack(id: &str) -> &'static Pack {
    packs::by_id(id).unwrap()
}

#[test]
#[ignore = "needs CYEX_CAPTIONS_ASSETS"]
fn lm7_damaged_or_missing_files_are_no_model() {
    for id in STANDARD {
        let other = if id == STANDARD[4] { STANDARD[0] } else { STANDARD[4] };
        let d = tree(&format!("lm7-{id}"), &[id, other]);
        for f in files(pack(id)) {
            let p = d.join(f.rel);
            let good = std::fs::read(&p).unwrap();
            // Never through the hard link: that is the real asset.
            std::fs::remove_file(&p).unwrap();
            let mut flipped = good.clone();
            let mid = flipped.len() / 2;
            flipped[mid] ^= 1;
            let half = good[..mid].to_vec();
            let cases = [("missing", None), ("one bit", Some(flipped)), ("half", Some(half)), ("empty", Some(Vec::new()))];
            let mut w = Worker::start(&d);
            for (what, bytes) in cases {
                match bytes {
                    Some(b) => std::fs::write(&p, b).unwrap(),
                    None => assert!(!packs::present(&d, pack(id)), "{}", f.rel),
                }
                assert_eq!(w.open(id), Err(OpenError::NoModel), "{} {what}", f.rel);
            }
            // The same worker still captions another language, and this one once it is repaired.
            assert_eq!(w.open(other), Ok(()), "{}", f.rel);
            std::fs::write(&p, &good).unwrap();
            assert_eq!(w.open(id), Ok(()), "{} repaired", f.rel);
            assert!(w.end().1);
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// The app's folder can hold spaces and letters outside ASCII (a Windows user name).
#[test]
#[ignore = "needs CYEX_CAPTIONS_ASSETS"]
fn lean_packs_load_from_any_folder() {
    for name in ["lean with spaces", "lean-José-Müller"] {
        let d = tree(name, &STANDARD);
        for id in STANDARD {
            let mut w = Worker::start(&d);
            assert_eq!(w.open(id), Ok(()), "{name}: {id}");
            let (took, clean) = w.end();
            assert!(clean && took < Duration::from_secs(1), "{name}: {id} ended in {took:?}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
