//! `manifest.json`: provenance, licences and SHA-256 of everything the suite uses.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// Every download: local name in `dl/`, URL, version, licence.
pub const DOWNLOADS: &[(&str, &str, &str, &str)] = &[
    (
        "sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib.tar.bz2",
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib.tar.bz2",
        "sherpa-onnx 2.0.4 (bundles ONNX Runtime 1.x)",
        "Apache-2.0 (sherpa-onnx); MIT (ONNX Runtime)",
    ),
    (
        "c-api.h",
        "https://raw.githubusercontent.com/k2-fsa/sherpa-onnx/v2.0.4/sherpa-onnx/c-api/c-api.h",
        "v2.0.4",
        "Apache-2.0",
    ),
    (
        "silero_vad.onnx",
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx",
        "Silero VAD (sherpa-onnx asr-models release)",
        "MIT (Silero VAD)",
    ),
    (
        "ten-vad.onnx",
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/ten-vad.onnx",
        "TEN VAD (not used in V1 runs)",
        "Apache-2.0 with TEN additional conditions: verify before shipping",
    ),
    (
        "sherpa-onnx-streaming-zipformer-en-20M-2023-02-17.tar.bz2",
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-streaming-zipformer-en-20M-2023-02-17.tar.bz2",
        "2023-02-17 (icefall pruned_transducer_stateless7_streaming small, LibriSpeech)",
        "Apache-2.0 (model card)",
    ),
    (
        "sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06.tar.bz2",
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06.tar.bz2",
        "Kroko EN community 2025-08-06",
        "CC-BY-SA per Banafo/Kroko-ASR README (LICENSE file text not retrievable): verify",
    ),
    (
        "sherpa-onnx-streaming-zipformer-fr-kroko-2025-08-06.tar.bz2",
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-streaming-zipformer-fr-kroko-2025-08-06.tar.bz2",
        "Kroko FR community 2025-08-06",
        "CC-BY-SA per Banafo/Kroko-ASR README: verify",
    ),
    (
        "sherpa-onnx-streaming-zipformer-es-kroko-2025-08-06.tar.bz2",
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-streaming-zipformer-es-kroko-2025-08-06.tar.bz2",
        "Kroko ES community 2025-08-06",
        "CC-BY-SA per Banafo/Kroko-ASR README: verify",
    ),
    (
        "sherpa-onnx-streaming-zipformer-korean-2024-06-16.tar.bz2",
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-streaming-zipformer-korean-2024-06-16.tar.bz2",
        "2024-06-16 (icefall zipformer v1 streaming, KsponSpeech)",
        "Apache-2.0 on the model card; trained on KsponSpeech (AI Hub terms): redistribution needs review",
    ),
    (
        "fleurs-en_us-test.tsv",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/en_us/test.tsv",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-en_us-dev.tsv",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/en_us/dev.tsv",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-es_419-test.tsv",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/es_419/test.tsv",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-es_419-dev.tsv",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/es_419/dev.tsv",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-fr_fr-test.tsv",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/fr_fr/test.tsv",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-fr_fr-dev.tsv",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/fr_fr/dev.tsv",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-ko_kr-test.tsv",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/ko_kr/test.tsv",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-ko_kr-dev.tsv",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/ko_kr/dev.tsv",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-en_us-test.tar.gz",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/en_us/audio/test.tar.gz",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-en_us-dev.tar.gz",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/en_us/audio/dev.tar.gz",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-es_419-test.tar.gz",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/es_419/audio/test.tar.gz",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-es_419-dev.tar.gz",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/es_419/audio/dev.tar.gz",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-fr_fr-test.tar.gz",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/fr_fr/audio/test.tar.gz",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-fr_fr-dev.tar.gz",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/fr_fr/audio/dev.tar.gz",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-ko_kr-test.tar.gz",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/ko_kr/audio/test.tar.gz",
        "google/fleurs main",
        "CC BY 4.0",
    ),
    (
        "fleurs-ko_kr-dev.tar.gz",
        "https://huggingface.co/datasets/google/fleurs/resolve/main/data/ko_kr/audio/dev.tar.gz",
        "google/fleurs main",
        "CC BY 4.0",
    ),
];

pub fn sha256_file(p: &Path) -> Result<(String, u64), String> {
    let mut f = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0u64;
    loop {
        let k = f.read(&mut buf).map_err(|e| e.to_string())?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
    Ok((format!("{:x}", h.finalize()), n))
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut v: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    v.sort();
    for p in v {
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn rel(base: &Path, p: &Path) -> String {
    p.strip_prefix(base)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

fn entries(base: &Path, files: &[PathBuf]) -> Result<Vec<Value>, String> {
    files
        .iter()
        .map(|p| {
            let (h, n) = sha256_file(p)?;
            Ok(json!({ "path": rel(base, p), "sha256": h, "bytes": n }))
        })
        .collect()
}

pub const SPEC_FILES: [&str; 7] = [
    "tests/captions/benchmark-v1.md",
    "tests/captions/thresholds.json",
    "tests/captions/scenarios/engine.json",
    "tests/captions/scenarios/app.json",
    "tests/captions/engine-tests-v1.md",
    "tests/captions/bench-tests-v1.md",
    "tests/captions/engine-tests-addendum-v1.md",
];

pub fn write(repo: &Path, assets: &Path, ffmpeg_version: &str) -> Result<Value, String> {
    let dl = assets.join("dl");
    let mut downloads = Vec::new();
    for (name, url, version, licence) in DOWNLOADS {
        let p = if *name == "c-api.h" {
            assets.join("include").join(name)
        } else {
            dl.join(name)
        };
        let (h, n) = sha256_file(&p)?;
        downloads.push(json!({ "file": name, "url": url, "version": version, "licence": licence, "sha256": h, "bytes": n }));
    }
    let mut rt = Vec::new();
    walk(&assets.join("runtime"), &mut rt);
    let mut models = Vec::new();
    walk(&assets.join("models"), &mut models);
    models.retain(|p| {
        let s = p.to_string_lossy();
        s.ends_with(".onnx") || s.ends_with("tokens.txt") || s.ends_with("bpe.model")
    });
    let mut fx = Vec::new();
    walk(&assets.join("fixtures/v1"), &mut fx);
    let mut refs = Vec::new();
    walk(&repo.join("tests/captions/references/v1"), &mut refs);
    let spec: Vec<PathBuf> = SPEC_FILES.iter().map(|s| repo.join(s)).collect();
    let m = json!({
        "suite": "CYEX-CAPTION-BENCH-V1",
        "note": "Paths of runtime/models/fixtures are relative to target/captions-assets; references and spec relative to the repo root. Audio and models stay out of git: tests/captions/scripts/fetch-assets.ps1 downloads and verifies them, `caption-bench build` regenerates the fixtures.",
        "tools": { "ffmpeg": ffmpeg_version },
        "downloads": downloads,
        "runtime": entries(assets, &rt)?,
        "models": entries(assets, &models)?,
        "spec": entries(repo, &spec)?,
        "references": entries(repo, &refs)?,
        "fixtures": entries(assets, &fx)?,
    });
    let s = serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?;
    std::fs::write(repo.join("tests/captions/manifest.json"), s).map_err(|e| e.to_string())?;
    Ok(m)
}

/// Re-hashes the listed groups; returns the mismatches. `filter` limits fixture paths.
pub fn verify(
    repo: &Path,
    assets: &Path,
    groups: &[&str],
    fixture_prefix: Option<&str>,
) -> Result<Vec<String>, String> {
    let p = repo.join("tests/captions/manifest.json");
    let m: Value =
        serde_json::from_str(&std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?)
            .map_err(|e| e.to_string())?;
    let mut bad = Vec::new();
    for g in groups {
        let base = if matches!(*g, "spec" | "references") {
            repo
        } else {
            assets
        };
        for e in m[*g].as_array().into_iter().flatten() {
            let Some(path) = e["path"].as_str().or_else(|| e["file"].as_str()) else {
                continue;
            };
            if *g == "fixtures" && fixture_prefix.is_some_and(|f| !path.starts_with(f)) {
                continue;
            }
            let full = if *g == "downloads" {
                if path == "c-api.h" {
                    assets.join("include").join(path)
                } else {
                    assets.join("dl").join(path)
                }
            } else {
                base.join(path)
            };
            match sha256_file(&full) {
                Ok((h, _)) if Some(h.as_str()) == e["sha256"].as_str() => {}
                Ok(_) => bad.push(format!("hash mismatch: {g}/{path}")),
                Err(x) => bad.push(format!("missing: {g}/{path} ({x})")),
            }
        }
    }
    Ok(bad)
}
