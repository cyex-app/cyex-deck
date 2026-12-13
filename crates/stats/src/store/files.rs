//! V115-ST1 Paths, tolerant reads and writes. A line that doesn't parse (a crash's half line)
//! is skipped and counted; a file with a newer `"v"` is left alone (never written over); a
//! whole file that won't parse is renamed `.bad-<day>` and the newest backup copy is used.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::FORMAT;
use crate::piece::Piece;
use crate::side::Versioned;

pub const META: &str = "meta.json";
pub const NAMES: &str = "channels.json";
pub const MILESTONES: &str = "milestones.json";
pub const WATCH: &str = "watch";
pub const STREAMS: &str = "streams";
pub const CLIPS: &str = "clips";
pub const CHAT: &str = "chat";
pub const BACKUPS: &str = "backups";

#[derive(Serialize, Deserialize)]
struct Header {
    cyex: String,
    v: u32,
    month: String,
}

const HEADER_TAG: &str = "stats-watch";

/// What reads ran into; kept by the store for the status line.
#[derive(Default)]
pub struct Health {
    /// Files with a newer format: never written.
    pub frozen: HashSet<PathBuf>,
    /// Lines skipped.
    pub unreadable: u32,
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn file(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    pub fn watch(&self, month: &str) -> PathBuf {
        self.root.join(WATCH).join(format!("{month}.jsonl"))
    }

    pub fn streams(&self, month: &str) -> PathBuf {
        self.root.join(STREAMS).join(format!("{month}.json"))
    }

    pub fn clips(&self, month: &str) -> PathBuf {
        self.root.join(CLIPS).join(format!("{month}.json"))
    }

    pub fn chat(&self, account: &str, month: &str) -> PathBuf {
        self.root.join(CHAT).join(account).join(format!("{month}.json"))
    }

    pub fn backups(&self) -> PathBuf {
        self.root.join(BACKUPS)
    }

    /// `yyyy-mm` of every file in a month folder, oldest first.
    pub fn months(&self, dir: &Path, ext: &str) -> Vec<String> {
        let mut out: Vec<String> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let month = name.strip_suffix(ext)?;
                crate::clock::parse_month(month).map(|_| month.to_owned())
            })
            .collect();
        out.sort();
        out
    }

    pub fn watch_months(&self) -> Vec<String> {
        self.months(&self.root.join(WATCH), ".jsonl")
    }

    pub fn streams_months(&self) -> Vec<String> {
        self.months(&self.root.join(STREAMS), ".json")
    }

    pub fn clips_months(&self) -> Vec<String> {
        self.months(&self.root.join(CLIPS), ".json")
    }

    /// Account ids with a chat folder.
    pub fn chat_accounts(&self) -> Vec<String> {
        let mut out: Vec<String> = fs::read_dir(self.root.join(CHAT))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        out.sort();
        out
    }

    pub fn chat_months(&self, account: &str) -> Vec<String> {
        self.months(&self.root.join(CHAT).join(account), ".json")
    }

    /// The path below the root, for the backup copies.
    pub fn rel<'a>(&self, path: &'a Path) -> Option<&'a Path> {
        path.strip_prefix(&self.root).ok()
    }
}

fn bad_name(path: &Path, day: &str) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".bad-{day}"));
    path.with_file_name(name)
}

/// Reads a side file. Missing: default. Newer version: default, and the file is frozen.
/// Broken: renamed `.bad-<day>`, then the newest backup copy that reads.
pub fn read_json<T: DeserializeOwned + Default + Versioned>(paths: &Paths, path: &Path, day: &str, health: &mut Health) -> T {
    let Ok(bytes) = fs::read(path) else {
        return T::default();
    };
    match serde_json::from_slice::<T>(&bytes) {
        Ok(v) if v.version() > FORMAT => {
            health.frozen.insert(path.to_path_buf());
            T::default()
        }
        Ok(v) => v,
        Err(_) => {
            let _ = fs::rename(path, bad_name(path, day));
            for copy in super::backup::copies_of(paths, path) {
                if let Ok(v) = fs::read(&copy).map_err(|_| ()).and_then(|b| serde_json::from_slice::<T>(&b).map_err(|_| ()))
                    && v.version() <= FORMAT
                {
                    let _ = fs::copy(&copy, path);
                    return v;
                }
            }
            T::default()
        }
    }
}

pub fn write_json<T: Serialize>(path: &Path, value: &T, health: &Health) -> io::Result<()> {
    if health.frozen.contains(path) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    cyex_settings::write_atomic(path, &bytes)
}

/// Pieces of one month. Skips lines that don't parse.
pub fn read_watch(paths: &Paths, path: &Path, day: &str, health: &mut Health) -> Vec<Piece> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    match parse_watch(&bytes) {
        Parsed::Newer => {
            health.frozen.insert(path.to_path_buf());
            Vec::new()
        }
        Parsed::Ok(pieces, skipped) => {
            health.unreadable += skipped;
            pieces
        }
        Parsed::Broken => {
            let _ = fs::rename(path, bad_name(path, day));
            for copy in super::backup::copies_of(paths, path) {
                if let Ok(b) = fs::read(&copy)
                    && let Parsed::Ok(pieces, skipped) = parse_watch(&b)
                {
                    let _ = fs::copy(&copy, path);
                    health.unreadable += skipped;
                    return pieces;
                }
            }
            Vec::new()
        }
    }
}

enum Parsed {
    Ok(Vec<Piece>, u32),
    Newer,
    Broken,
}

fn parse_watch(bytes: &[u8]) -> Parsed {
    let text = String::from_utf8_lossy(bytes);
    let mut pieces = Vec::new();
    let mut skipped = 0;
    let mut header = false;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Ok(p) = serde_json::from_str::<Piece>(line) {
            pieces.push(p);
        } else if let Ok(h) = serde_json::from_str::<Header>(line)
            && h.cyex == HEADER_TAG
        {
            if h.v > FORMAT {
                return Parsed::Newer;
            }
            header = true;
        } else {
            skipped += 1;
        }
    }
    if !header && pieces.is_empty() && skipped > 0 {
        return Parsed::Broken;
    }
    Parsed::Ok(pieces, skipped)
}

fn header_line(month: &str) -> String {
    let h = Header { cyex: HEADER_TAG.into(), v: FORMAT, month: month.into() };
    serde_json::to_string(&h).unwrap_or_default()
}

/// One `write` per call. A half last line from a crash is closed first so it stays the only
/// broken line.
pub fn append_watch(path: &Path, month: &str, pieces: &[Piece], health: &Health) -> io::Result<()> {
    if pieces.is_empty() || health.frozen.contains(path) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut file = OpenOptions::new().create(true).read(true).append(true).open(path)?;
    let len = file.metadata()?.len();
    let mut out = String::with_capacity(pieces.len() * 140 + 64);
    if len == 0 {
        out.push_str(&header_line(month));
        out.push('\n');
    } else {
        let mut last = [0u8; 1];
        file.seek(SeekFrom::Start(len - 1))?;
        file.read_exact(&mut last)?;
        if last[0] != b'\n' {
            out.push('\n');
        }
    }
    for p in pieces {
        out.push_str(&serde_json::to_string(p).map_err(io::Error::other)?);
        out.push('\n');
    }
    file.write_all(out.as_bytes())
}

/// Rewrites a month whole (compaction, delete). No pieces left: the file goes.
pub fn write_watch(path: &Path, month: &str, pieces: &[Piece], health: &Health) -> io::Result<()> {
    if health.frozen.contains(path) {
        return Ok(());
    }
    if pieces.is_empty() {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let mut out = header_line(month);
    out.push('\n');
    for p in pieces {
        out.push_str(&serde_json::to_string(p).map_err(io::Error::other)?);
        out.push('\n');
    }
    cyex_settings::write_atomic(path, out.as_bytes())
}

/// Size of everything under `dir`.
pub fn size(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => size(&e.path()),
            _ => e.metadata().map_or(0, |m| m.len()),
        })
        .sum()
}

pub fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
