//! Pinned files (spec 24: no unverified assets, no arbitrary binaries). The sets themselves are
//! in `packs.rs` (pass 4: one set per model pack plus the runtime and VAD), laid out like
//! `target/captions-assets` (runtime, models, dl). Packaging decides the real layout later.
//!
//! `present` only looks for the files (cheap, for the CC button). `verify` hashes them and
//! runs in the worker right before the first load, never at app start (spec 3.7).

use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub struct Pinned {
    pub rel: &'static str,
    pub sha256: &'static str,
}

/// All pinned files exist under `root`. No hashing.
pub fn present(root: &Path, set: &[Pinned]) -> bool {
    !set.is_empty() && set.iter().all(|p| root.join(p.rel).is_file())
}

/// Hashes every pinned file; the first mismatch or missing file is the error.
pub fn verify(root: &Path, set: &[Pinned]) -> Result<(), String> {
    if set.is_empty() {
        return Err("no caption files for this system".into());
    }
    let mut buf = vec![0u8; 1 << 20];
    for p in set {
        let path: PathBuf = root.join(p.rel);
        let mut f = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", p.rel))?;
        let mut h = Sha256::new();
        loop {
            let n = f.read(&mut buf).map_err(|e| format!("{}: {e}", p.rel))?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != p.sha256 {
            return Err(format!("{}: not the pinned file", p.rel));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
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
        let set = [Pinned { rel: "a/x.bin", sha256: ABC }];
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
