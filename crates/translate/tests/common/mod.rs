//! The frozen lines and the packs, for the tests that need them.

use std::path::PathBuf;

use cyex_translate::Pack;

pub struct Line {
    pub pair: &'static str,
    /// `clean` and `noisy` are the frozen rows, `more` and `words` are plain sentences.
    pub set: &'static str,
    pub id: u32,
    pub emotes: Vec<&'static str>,
    pub source: &'static str,
    pub output: &'static str,
}

impl Line {
    pub fn frozen(&self) -> bool {
        matches!(self.set, "clean" | "noisy")
    }
}

pub fn lines() -> Vec<Line> {
    let all: Vec<Line> = include_str!("../fixtures/lines.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            assert_eq!(f.len(), 6, "{l}");
            Line {
                pair: f[0],
                set: f[1],
                id: f[2].parse().unwrap(),
                emotes: f[3].split_whitespace().collect(),
                source: f[4],
                output: f[5],
            }
        })
        .collect();
    assert_eq!(all.iter().filter(|l| l.frozen()).count(), 144);
    assert_eq!(all.iter().filter(|l| l.set == "more").count(), 6);
    all
}

/// From the folder with `spa-eng.pack` and `fra-eng.pack`.
pub fn pack(pair: &str) -> Pack {
    let folder = std::env::var_os("CYEX_TRANSLATE_PACKS").expect("set CYEX_TRANSLATE_PACKS");
    Pack::open(&PathBuf::from(folder).join(format!("{pair}.pack"))).unwrap()
}
