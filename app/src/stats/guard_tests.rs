//! V115-ST15 The stats never leave this PC: no network code in `stats/` or its commands, no
//! printing of the data, and the store is reached only from here (plus the one-line hooks).

use std::path::{Path, PathBuf};

const FORBIDDEN: [&str; 6] = ["cyex_twitch", "reqwest", "Http", "gql", "crate::auth", "dbg!"];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

#[test]
fn no_network_or_printing_in_stats() {
    let mut files = Vec::new();
    sources(&src().join("stats"), &mut files);
    files.push(src().join("commands").join("stats.rs"));
    for f in files.iter().filter(|f| !f.ends_with("guard_tests.rs")) {
        let text = std::fs::read_to_string(f).unwrap();
        for bad in FORBIDDEN {
            assert!(!text.contains(bad), "{} names {bad}", f.display());
        }
        assert!(!text.replace("eprintln!", "").contains("println!"), "{} prints", f.display());
        // Errors log the io error only, never names or titles.
        for line in text.lines().filter(|l| l.contains("eprintln!")) {
            let args = line.split_once("eprintln!(").map_or("", |(_, a)| a);
            assert!(
                args.starts_with("\"stats: {e}\"") || args.starts_with("\"stats: delete: {e}\"") || args.starts_with("\"stats: export: {e}\""),
                "{}: {line}",
                f.display()
            );
        }
    }
    assert!(files.len() >= 8);
}

#[test]
fn the_store_is_used_only_from_stats() {
    let mut files = Vec::new();
    sources(&src(), &mut files);
    let stats = src().join("stats");
    let commands = src().join("commands").join("stats.rs");
    for f in files.iter().filter(|f| !f.starts_with(&stats) && **f != commands) {
        let text = std::fs::read_to_string(f).unwrap();
        assert!(!text.contains("cyex_stats"), "{} uses cyex_stats", f.display());
    }
}
