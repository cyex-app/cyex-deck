//! The files one caption language needs, pinned by SHA-256 (spec 24: no unverified assets,
//! no arbitrary binaries). Stage 2 prototype: English only, laid out like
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

/// sherpa-onnx 2.0.4 C API and its ONNX Runtime (Windows x64).
pub const RUNTIME_DIR: &str = "runtime/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib/lib";
/// Kroko EN streaming zipformer, 2025-08-06.
pub const EN_MODEL_DIR: &str = "models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06";
/// Silero VAD for the speech gate.
pub const VAD: &str = "dl/silero_vad.onnx";

/// Every file the English prototype loads. Values from `tests/captions/manifest.json`.
#[cfg(windows)]
pub const EN: &[Pinned] = &[
    Pinned {
        rel: "runtime/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib/lib/onnxruntime.dll",
        sha256: "422d776ab0e3218260f7f628fcb84606aaa5c21116f720c8619a6da5e0b2e0f9",
    },
    Pinned {
        rel: "runtime/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib/lib/onnxruntime_providers_shared.dll",
        sha256: "0190137dee4933261c065c5d030c3568a68c7aa43cad942b4726a07011738bc2",
    },
    Pinned {
        rel: "runtime/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib/lib/sherpa-onnx-c-api.dll",
        sha256: "ea2b0a61d57160b737360d27431921c5b306beb42215684ffe4494c9aee07e72",
    },
    Pinned {
        rel: "models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06/encoder.onnx",
        sha256: "d4881c57449d581e0770fd53fa66c2fdc6cd167d92ece7c715e603defc96d9d4",
    },
    Pinned {
        rel: "models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06/decoder.onnx",
        sha256: "455ba38466fce8d5a57e7db68a323b684079ca4d9e1dd93a740d9b2429aae3b1",
    },
    Pinned {
        rel: "models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06/joiner.onnx",
        sha256: "d406f616736350e2a7df3e39398b78eb2fc1a2ca6973a19d3853fa3227e25b52",
    },
    Pinned {
        rel: "models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06/tokens.txt",
        sha256: "396dbeb5f4858875690716084f54e90d339679d0ba3e6b5b584f3d7589254d2d",
    },
    Pinned {
        rel: "dl/silero_vad.onnx",
        sha256: "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6",
    },
];

/// No runtime build for other systems yet (Linux is a later stage).
#[cfg(not(windows))]
pub const EN: &[Pinned] = &[];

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
