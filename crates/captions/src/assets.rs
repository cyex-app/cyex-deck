//! Pinned files (spec 24: no unverified assets, no arbitrary binaries). The sets themselves are
//! in `packs.rs` (pass 4: one set per model pack plus the runtime and VAD), laid out like
//! `target/captions-assets` (runtime, models, dl). Packaging decides the real layout later.
//!
//! `present` only looks for the files (cheap, for the CC button). `verify` hashes them and
//! runs in the worker right before the first load, never at app start (spec 3.7).

use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

pub struct Pinned {
    pub rel: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// A file of this size is there. No hashing.
pub fn there(root: &Path, rel: &str, size: u64) -> bool {
    root.join(rel).metadata().is_ok_and(|m| m.is_file() && m.len() == size)
}

/// All pinned files exist under `root` with their sizes. No hashing.
pub fn present(root: &Path, set: &[Pinned]) -> bool {
    !set.is_empty() && set.iter().all(|p| there(root, p.rel, p.size))
}

/// Whether the file at `path` has this SHA-256 (lower-case hex).
pub fn is(path: &Path, sha256: &str) -> std::io::Result<bool> {
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut h = Sha256::new();
    loop {
        match f.read(&mut buf)? {
            0 => break,
            n => h.update(&buf[..n]),
        }
    }
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(got == sha256)
}

/// Hashes every pinned file; the first mismatch or missing file is the error.
pub fn verify(root: &Path, set: &[Pinned]) -> Result<(), String> {
    if set.is_empty() {
        return Err("no caption files for this system".into());
    }
    for p in set {
        match is(&root.join(p.rel), p.sha256) {
            Ok(true) => {}
            Ok(false) => return Err(format!("{}: not the pinned file", p.rel)),
            Err(e) => return Err(format!("{}: {e}", p.rel)),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cyex-assets-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a")).unwrap();
        d
    }

    // sha256("abc")
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    // W8 a pinned file passes; a tampered or missing one is refused.
    #[test]
    fn verify_refuses_tampered_and_missing_files() {
        let d = tmp("v");
        let set = [Pinned { rel: "a/x.bin", size: 3, sha256: ABC }];
        assert!(!present(&d, &set));
        assert!(verify(&d, &set).is_err());
        std::fs::write(d.join("a/x.bin"), b"abc").unwrap();
        assert!(present(&d, &set));
        assert_eq!(verify(&d, &set), Ok(()));
        std::fs::write(d.join("a/x.bin"), b"abd").unwrap();
        assert!(verify(&d, &set).unwrap_err().contains("not the pinned"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_empty_set_is_never_present() {
        assert!(!present(Path::new("."), &[]));
        assert!(verify(Path::new("."), &[]).is_err());
    }
}
