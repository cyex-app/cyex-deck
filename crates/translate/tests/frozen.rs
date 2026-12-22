//! The engine against the reference outputs. Needs the packs:
//! `CYEX_TRANSLATE_PACKS=<folder> cargo test --release -p cyex-translate -- --ignored`

mod common;

use std::sync::atomic::AtomicBool;

use common::{Line, lines, pack};
use cyex_translate::protect::{self, Kept, Shown};
use cyex_translate::{Error, Kernel, Limits, Translator};

const PAIRS: [&str; 2] = ["spa-eng", "fra-eng"];

/// One frozen row as the app would show it.
fn shown(t: &mut Translator, line: &Line) -> (String, Option<Kept<Error>>) {
    match protect::translate(line.source, &line.emotes, |s| t.translate(s, &Limits::default())) {
        Shown::New(s) => (s, None),
        Shown::Source(why) => (line.source.to_owned(), Some(why)),
    }
}

fn check_kernel(kernel: Kernel) {
    let lines = lines();
    let mut wrong = Vec::new();
    for pair in PAIRS {
        let mut t = Translator::with_kernel(pack(pair), kernel).unwrap();
        for line in lines.iter().filter(|l| l.pair == pair) {
            let (got, kept) = shown(&mut t, line);
            // The one row the strict rule changes: "dis à" comes back empty.
            let strict = pair == "fra-eng" && line.frozen() && line.id == 39;
            let want = if strict { line.source } else { line.output };
            if strict {
                assert!(matches!(kept, Some(Kept::EmptyPart)), "{kept:?}");
            }
            if got != want {
                wrong.push(format!(
                    "{pair} {} {}: {got:?}, want {want:?} ({kept:?})",
                    line.set, line.id
                ));
            }
            if !line.frozen() {
                assert_eq!(t.translate(line.source, &Limits::default()).unwrap(), line.output);
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{kernel:?}: {} wrong\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
#[ignore = "needs the packs"]
fn frozen_rows_avx512() {
    if Kernel::Avx512.available() {
        check_kernel(Kernel::Avx512);
    } else {
        eprintln!("NOT TESTED: no AVX-512 here");
    }
}

#[test]
#[ignore = "needs the packs"]
fn frozen_rows_avx2() {
    assert!(Kernel::Avx2.available(), "no AVX2 here");
    check_kernel(Kernel::Avx2);
}

#[test]
#[ignore = "needs the packs"]
fn frozen_rows_portable() {
    check_kernel(Kernel::Portable);
}

/// Every whole source line, so also what the rules would hide.
#[test]
#[ignore = "needs the packs"]
fn kernels_agree() {
    let lines = lines();
    for pair in PAIRS {
        let mut all: Vec<(Kernel, Translator)> = [Kernel::Avx512, Kernel::Avx2, Kernel::Portable]
            .into_iter()
            .filter(|k| k.available())
            .map(|k| (k, Translator::with_kernel(pack(pair), k).unwrap()))
            .collect();
        assert!(all.len() >= 2);
        for line in lines.iter().filter(|l| l.pair == pair) {
            let got: Vec<_> = all
                .iter_mut()
                .map(|(k, t)| {
                    (
                        *k,
                        t.translate(line.source, &Limits::default())
                            .map_err(|e| e.to_string()),
                    )
                })
                .collect();
            assert!(got.windows(2).all(|w| w[0].1 == w[1].1), "{got:?}");
        }
    }
}

#[test]
#[ignore = "needs the packs"]
fn limits_and_cancel() {
    let mut t = Translator::new(pack("spa-eng"));
    let text = "No abras la puerta.";
    let stop = AtomicBool::new(true);
    let limits = Limits {
        cancel: Some(&stop),
        ..Limits::default()
    };
    assert!(matches!(t.translate(text, &limits), Err(Error::Cancelled)));
    let short = Limits {
        max_tokens: 2,
        ..Limits::default()
    };
    assert!(matches!(t.translate(text, &short), Err(Error::Unfinished)));
    assert!(matches!(
        t.translate(" \t ", &Limits::default()),
        Err(Error::Empty)
    ));
    assert!(matches!(
        t.translate("📺", &Limits::default()),
        Err(Error::Unknown)
    ));
    assert!(matches!(
        t.translate(&"Hola ".repeat(300), &Limits::default()),
        Err(Error::TooLong)
    ));
    assert!(matches!(
        t.translate(&"a".repeat(5000), &Limits::default()),
        Err(Error::TooLong)
    ));
    // An error leaves nothing behind.
    assert_eq!(
        t.translate(text, &Limits::default()).unwrap(),
        "Do not open the door."
    );
}

#[test]
#[ignore = "needs the packs"]
fn table_matches_the_packs() {
    for info in &cyex_translate::PACKS {
        assert_eq!(pack(info.pair).as_bytes().len() as u64, info.size);
        assert_eq!(info.file, format!("{}.pack", info.pair));
        assert_eq!(info.sha256.len(), 64);
    }
}
