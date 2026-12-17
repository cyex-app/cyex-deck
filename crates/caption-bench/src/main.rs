//! CYEX-CAPTION-BENCH runner. See tests/captions/README.md.
//!
//! caption-bench build --split eval|dev|smoke|all       fixtures + references
//! caption-bench manifest                               hashes everything into manifest.json
//! caption-bench --verify-fixtures                      integrity only (exit 2 on mismatch)
//! caption-bench --suite v1 --backend sherpa --model NAME [--int8] --language en,es
//!     [--split eval] [--pipeline gated] [--batch 6] [--streams 1,2,4,6] [--arrival sync,async]
//!     [--repeat 3] [--threads 1] [--categories A01,A21] [--no-quality] [--output DIR] [--compare OLD.json]

mod fixtures;
mod manifest;
mod metrics;
mod report;
mod run;
mod synth;
mod sys;
mod text;
mod wav;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};

const EXIT_GATE: u8 = 1;
const EXIT_INTEGRITY: u8 = 2;
const EXIT_BACKEND: u8 = 3;
const EXIT_USAGE: u8 = 4;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("."))
}

struct Args {
    flags: HashMap<String, String>,
    cmd: Option<String>,
}

fn parse() -> Result<Args, String> {
    let mut flags = HashMap::new();
    let mut cmd = None;
    let mut it = std::env::args().skip(1).peekable();
    while let Some(a) = it.next() {
        if let Some(k) = a.strip_prefix("--") {
            let boolean = matches!(k, "int8" | "verify-fixtures" | "no-quality" | "help");
            let v = if boolean {
                "1".to_owned()
            } else {
                it.next().ok_or(format!("--{k} needs a value"))?
            };
            flags.insert(k.to_owned(), v);
        } else if cmd.is_none() {
            cmd = Some(a);
        } else {
            return Err(format!("unexpected argument {a}"));
        }
    }
    Ok(Args { flags, cmd })
}

fn ffmpeg_version(ff: &str) -> String {
    std::process::Command::new(ff)
        .arg("-version")
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "ffmpeg not found".into())
}

fn list(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect()
}

fn main() -> ExitCode {
    let args = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let repo = repo_root();
    let assets = args
        .flags
        .get("assets")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo.join("target/captions-assets"));
    let ff = args
        .flags
        .get("ffmpeg")
        .cloned()
        .unwrap_or_else(|| "ffmpeg".into());
    match args.cmd.as_deref() {
        Some("build") => {
            let split = args.flags.get("split").map(String::as_str).unwrap_or("all");
            let splits: Vec<&str> = if split == "all" {
                vec!["eval", "dev", "smoke"]
            } else {
                vec![split]
            };
            for s in splits {
                eprintln!("building {s}");
                match fixtures::build(&assets, &repo, s, &ff) {
                    Ok(f) => eprintln!("  {} files", f.len()),
                    Err(e) => {
                        eprintln!("{e}");
                        return ExitCode::from(EXIT_INTEGRITY);
                    }
                }
            }
            ExitCode::SUCCESS
        }
        Some("manifest") => match manifest::write(&repo, &assets, &ffmpeg_version(&ff)) {
            Ok(_) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(EXIT_INTEGRITY)
            }
        },
        Some("decode") => {
            // Debug: one WAV through one stream, prints every event. Not a suite result.
            let fl = |k: &str, d: &str| args.flags.get(k).cloned().unwrap_or_else(|| d.to_owned());
            let b = run::Backend {
                runtime_dir: assets
                    .join("runtime/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib/lib"),
                model_dir: assets.join("models").join(fl("model", "")),
                int8: args.flags.contains_key("int8"),
                threads: 1,
                vad_model: assets.join("dl/silero_vad.onnx"),
                vad_threshold: fl("vad-threshold", "0.35").parse().unwrap_or(0.5),
            };
            let o = run::Opts {
                pipeline: run::pipeline(
                    &fl("pipeline", "raw"),
                    fl("preroll-ms", "").parse().ok(),
                    fl("hangover-ms", "").parse().ok(),
                ),
                max_batch: 1,
                agc: fl("agc", "on") != "off",
            };
            let r = run::make_engine(&b, o).and_then(|mut e| {
                let s = wav::read_mono16k(Path::new(&fl("file", "")))?;
                run::run_one(&mut e, cyex_captions::SessionId(1), &s)
            });
            match r {
                Ok(t) => {
                    for e in &t.events {
                        println!("{:7.2} {} {}", e.0, if e.2 { "FINAL" } else { "part " }, e.3);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::from(EXIT_BACKEND)
                }
            }
        }
        Some(other) => {
            eprintln!("unknown command {other}");
            ExitCode::from(EXIT_USAGE)
        }
        None if args.flags.contains_key("verify-fixtures") && !args.flags.contains_key("model") => {
            match manifest::verify(
                &repo,
                &assets,
                &["spec", "references", "fixtures", "models", "runtime", "downloads"],
                None,
            ) {
                Ok(bad) if bad.is_empty() => {
                    eprintln!("all hashes match");
                    ExitCode::SUCCESS
                }
                Ok(bad) => {
                    bad.iter().for_each(|b| eprintln!("{b}"));
                    ExitCode::from(EXIT_INTEGRITY)
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::from(EXIT_INTEGRITY)
                }
            }
        }
        None => bench(&args, &repo, &assets),
    }
}

fn bench(args: &Args, repo: &Path, assets: &Path) -> ExitCode {
    let f = |k: &str, d: &str| args.flags.get(k).cloned().unwrap_or_else(|| d.to_owned());
    if f("suite", "") != "v1" {
        eprintln!("--suite v1 required");
        return ExitCode::from(EXIT_USAGE);
    }
    if f("backend", "sherpa") != "sherpa" {
        eprintln!("only --backend sherpa exists in V1");
        return ExitCode::from(EXIT_BACKEND);
    }
    let Some(model) = args.flags.get("model").cloned() else {
        eprintln!("--model NAME (a folder in target/captions-assets/models) required");
        return ExitCode::from(EXIT_USAGE);
    };
    let split = f("split", "eval");
    let langs = list(&f("language", "en"));
    let pipeline = run::pipeline(
        &f("pipeline", "gated"),
        f("preroll-ms", "").parse().ok(),
        f("hangover-ms", "").parse().ok(),
    );
    let max_batch: usize = f("batch", "6").parse().unwrap_or(6);
    let streams: Vec<usize> = list(&f("streams", ""))
        .iter()
        .filter_map(|s| s.parse().ok())
        .collect();
    let arrivals: Vec<&'static str> = list(&f("arrival", "sync,async"))
        .iter()
        .map(|a| if a == "async" { "async" } else { "sync" })
        .collect();
    let repeat: usize = f("repeat", "3").parse().unwrap_or(3).max(1);
    let threads: i32 = f("threads", "1").parse().unwrap_or(1);
    let cats = list(&f("categories", ""));
    let quality = !args.flags.contains_key("no-quality");
    let model_dir = assets.join("models").join(&model);
    let thresholds: Value = match std::fs::read_to_string(repo.join("tests/captions/thresholds.json"))
        .map_err(|e| e.to_string())
        .and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
    {
        Ok(v) => v,
        Err(e) => {
            eprintln!("thresholds.json: {e}");
            return ExitCode::from(EXIT_INTEGRITY);
        }
    };
    // 1. Integrity of what this run uses.
    let prefix = format!("fixtures/v1/{split}/");
    match manifest::verify(repo, assets, &["spec", "references", "fixtures"], Some(&prefix)) {
        Ok(bad) if bad.is_empty() => {}
        Ok(bad) => {
            bad.iter().take(20).for_each(|b| eprintln!("{b}"));
            return ExitCode::from(EXIT_INTEGRITY);
        }
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(EXIT_INTEGRITY);
        }
    }
    let backend = run::Backend {
        runtime_dir: assets.join("runtime/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib/lib"),
        model_dir: model_dir.clone(),
        int8: args.flags.contains_key("int8"),
        threads,
        vad_model: assets.join("dl/silero_vad.onnx"),
        vad_threshold: f("vad-threshold", "0.35").parse().unwrap_or(0.5),
    };
    let mcfg = match cyex_captions::sherpa::ModelConfig::from_dir(&model_dir, backend.int8) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(EXIT_BACKEND);
        }
    };
    let rt_version = match cyex_captions::sherpa::Runtime::load(&backend.runtime_dir) {
        Ok(r) => r.version().to_owned(),
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(EXIT_BACKEND);
        }
    };
    let model_files: Vec<Value> = mcfg
        .files()
        .iter()
        .chain(std::iter::once(&backend.vad_model))
        .map(|p| {
            let (h, n) = manifest::sha256_file(p).unwrap_or_default();
            json!({ "file": p.strip_prefix(assets).unwrap_or(p).to_string_lossy().replace('\\', "/"), "sha256": h, "bytes": n })
        })
        .collect();
    let quant = if mcfg
        .files()
        .iter()
        .any(|p| p.to_string_lossy().contains(".int8."))
    {
        "int8"
    } else {
        "fp32"
    };
    let cer_langs: Vec<String> = thresholds["cer_languages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect();
    let agc = f("agc", "on") != "off";
    let opts = run::Opts {
        pipeline,
        max_batch,
        agc,
    };
    let mut runs = Vec::new();
    let mut log = |s: &str| eprintln!("{s}");
    for lang in &langs {
        let cer = cer_langs.contains(lang);
        let mut items = match run::load_refs(repo, assets, &split, lang) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::from(EXIT_INTEGRITY);
            }
        };
        if let Ok(common) = run::load_refs(repo, assets, &split, "common") {
            items.extend(common);
        }
        if !cats.is_empty() {
            items.retain(|i| cats.contains(&i.category));
        }
        let mut lr = report::LangRun {
            lang: lang.clone(),
            cer,
            files: Vec::new(),
            meta: Value::Null,
            nondeterministic: None,
            multi: Vec::new(),
            refs: items.iter().map(|i| (i.id.clone(), i.text.clone())).collect(),
        };
        if quality {
            log(&format!("{lang}: quality, {} fixtures", items.len()));
            match run::quality(&backend, opts, &items, cer, &mut log) {
                Ok((files, hyps, meta)) => {
                    lr.files = files;
                    lr.meta = meta;
                    if repeat >= 2 {
                        let a01: Vec<run::Item> =
                            items.iter().filter(|i| i.category == "A01").cloned().collect();
                        let first: Vec<&String> = items
                            .iter()
                            .zip(&hyps)
                            .filter(|(i, _)| i.category == "A01")
                            .map(|(_, h)| h)
                            .collect();
                        log(&format!("{lang}: determinism re-run of {} A01 files", a01.len()));
                        match run::quality(&backend, opts, &a01, cer, &mut |_| {}) {
                            Ok((_, again, _)) => {
                                lr.nondeterministic =
                                    Some(first.iter().zip(&again).filter(|(a, b)| **a != *b).count())
                            }
                            Err(e) => eprintln!("determinism run: {e}"),
                        }
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(EXIT_BACKEND);
                }
            }
        }
        let a01: Vec<run::Item> = items.iter().filter(|i| i.category == "A01").cloned().collect();
        let warm: Vec<f32> = a01
            .iter()
            .take(8)
            .filter_map(|i| wav::read_mono16k(&i.file).ok())
            .flatten()
            .take(60 * 16_000)
            .collect();
        for &n in &streams {
            for &arr in &arrivals {
                if n == 1 && arr == "async" {
                    continue;
                }
                let mut reps = Vec::new();
                for r in 0..repeat {
                    log(&format!(
                        "{lang}: {n} streams {arr} batch {max_batch} repeat {}",
                        r + 1
                    ));
                    match run::multi(&backend, opts, &a01, n, arr, &warm, cer) {
                        Ok(m) => reps.push(m),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(EXIT_BACKEND);
                        }
                    }
                }
                reps.sort_by(|a, b| a.cpu_per_audio_s.total_cmp(&b.cpu_per_audio_s));
                let cpus: Vec<f64> = reps.iter().map(|m| m.cpu_per_audio_s).collect();
                let retained = reps
                    .iter()
                    .map(|m| m.retained_private_mib)
                    .fold(f64::MIN, f64::max);
                let mut med = reps.swap_remove(reps.len() / 2);
                med.retained_private_mib = retained;
                log(&format!("  cpu/audio-s repeats {cpus:?}"));
                lr.multi.push(med);
            }
        }
        runs.push(lr);
    }
    let gates = report::evaluate(&thresholds, &runs, &cer_langs);
    let now = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", "Get-Date -Format 'yyyy/MM/dd HH:mm:ss'"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let header = json!({
        "suite": "CYEX-CAPTION-BENCH-V1",
        "created": now,
        "command": std::env::args().collect::<Vec<_>>().join(" "),
        "environment": sys::environment(),
        "backend": "sherpa-onnx",
        "backend_version": rt_version,
        "model": model,
        "model_files": model_files,
        "quantisation": quant,
        "threads": threads,
        "pipeline": run::pipeline_name(pipeline),
        "gate_params": match pipeline { cyex_captions::Pipeline::Gated(g) => format!("pre-roll {} ms, hangover {} ms, digital silence <= {} LSB, Silero threshold {}, min speech 0.1 s, endpoint rules 2.4/0.8/20 s, tail pad 0.66 s", g.preroll_samples / 16, g.hangover_samples / 16, g.silence_max_abs, backend.vad_threshold), cyex_captions::Pipeline::Raw => "no gate; endpoint rules 2.4/0.8/20 s, tail pad 0.66 s".to_owned() },
        "max_batch": max_batch,
        "agc": agc,
        "split": split,
        "languages": langs,
        "streams": streams,
        "arrivals": arrivals,
        "repeat": repeat,
        "async_offset_note": "async start offsets are k x 370 ms rounded down to 100 ms chunks (0, 300, 700, 1100, 1400, 1800 ms)",
        "chunk_ms": 100,
        "translated_streams": 0,
    });
    let rep = report::to_json(header, &runs, &gates);
    let compare: Option<Value> = args
        .flags
        .get("compare")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok());
    let md = report::to_markdown(&rep, compare.as_ref());
    let out = args.flags.get("output").map(PathBuf::from).unwrap_or_else(|| {
        repo.join("tests/captions/results")
            .join(format!("{model}-{}", run::pipeline_name(pipeline)))
    });
    if let Err(e) = std::fs::create_dir_all(&out)
        .and_then(|_| {
            std::fs::write(
                out.join("report.json"),
                serde_json::to_string_pretty(&rep).unwrap_or_default(),
            )
        })
        .and_then(|_| std::fs::write(out.join("report.md"), &md))
    {
        eprintln!("writing report: {e}");
    }
    let failed_required = gates
        .iter()
        .filter(|g| g.class == "required" && g.status == "Failed")
        .count();
    let failed_obj = gates
        .iter()
        .filter(|g| g.class != "required" && g.status == "Failed")
        .count();
    let passed = gates.iter().filter(|g| g.status == "Passed").count();
    let nt = gates.iter().filter(|g| g.status == "Not tested").count();
    eprintln!(
        "gates: {passed} passed, {failed_required} required failed, {failed_obj} objective failed, {nt} not tested; report in {}",
        out.display()
    );
    if failed_required > 0 {
        ExitCode::from(EXIT_GATE)
    } else {
        ExitCode::SUCCESS
    }
}
