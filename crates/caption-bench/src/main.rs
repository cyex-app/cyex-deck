//! CYEX-CAPTION-BENCH runner. See tests/captions/README.md.
//!
//! caption-bench build --split eval|dev|smoke|all       fixtures + references
//! caption-bench manifest                               hashes everything into manifest.json
//! caption-bench --verify-fixtures                      integrity only (exit 2 on mismatch)
//! caption-bench --suite v1 --backend sherpa --model NAME [--int8] --language en,es
//!     [--split eval] [--pipeline gated] [--batch 6] [--streams 1,2,4,6] [--arrival sync,async]
//!     [--repeat 3] [--threads 1] [--categories A01,A21] [--no-quality] [--output DIR] [--compare OLD.json]

mod backends;
mod fixtures;
mod manifest;
mod metrics;
mod observe;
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
    parse_from(std::env::args().skip(1))
}

fn parse_from(args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut flags = HashMap::new();
    let mut cmd = None;
    let mut it = args.peekable();
    while let Some(a) = it.next() {
        if let Some(k) = a.strip_prefix("--") {
            let boolean = matches!(
                k,
                "int8" | "verify-fixtures" | "no-quality" | "help" | "isolate" | "no-itn" | "speech-only"
            );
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

/// Pass-2 candidate options (benchmark-v1.1 3): backend family, endpoint rules, stream-start
/// shaping and the segment path. Every default reproduces the pass-1 behaviour.
#[derive(Clone, Debug, PartialEq)]
struct Pass2 {
    kind: backends::Kind,
    rules: Option<(f32, f32, f32)>,
    shape: cyex_captions::adapters::shaper::ShapeConfig,
    seg: cyex_captions::adapters::segment::SegConfig,
    model_language: Option<String>,
    itn: bool,
    vad_none: bool,
    speech_only: bool,
    min_chars: usize,
    stream_options: Vec<(String, String)>,
    model_type: String,
}

fn pass2(flags: &HashMap<String, String>) -> Result<Pass2, String> {
    let num = |k: &str, d: f32| -> Result<f32, String> {
        flags
            .get(k)
            .map(|v| v.parse::<f32>().map_err(|_| format!("--{k}: not a number: {v}")))
            .unwrap_or(Ok(d))
    };
    let kind_s = flags.get("backend").map(String::as_str).unwrap_or("sherpa");
    let kind = backends::Kind::parse(kind_s).ok_or(format!("unknown --backend {kind_s}"))?;
    let rules = if ["rule1", "rule2", "rule3"].iter().any(|k| flags.contains_key(*k)) {
        Some((num("rule1", 2.4)?, num("rule2", 0.8)?, num("rule3", 20.0)?))
    } else {
        None
    };
    let ms = |k: &str| -> Result<usize, String> { Ok((num(k, 0.0)?.max(0.0) * 16.0).round() as usize) };
    Ok(Pass2 {
        kind,
        rules,
        shape: cyex_captions::adapters::shaper::ShapeConfig {
            primer_samples: ms("primer-ms")?,
            fade_samples: ms("fade-ms")?,
        },
        seg: cyex_captions::adapters::segment::SegConfig {
            partial_every: ms("partial-ms")?,
            max_len: (num("max-seg-s", 20.0)?.max(1.0) * 16_000.0) as usize,
            cut_search: ms("cut-search-ms")?,
            late_from: ms("late-from-ms")?,
            partial_late: ms("partial-late-ms")?,
        },
        model_language: flags.get("model-language").cloned(),
        itn: !flags.contains_key("no-itn"),
        vad_none: flags.get("vad").map(String::as_str) == Some("none"),
        speech_only: flags.contains_key("speech-only"),
        min_chars: num("min-chars", 0.0)?.max(0.0) as usize,
        stream_options: cyex_captions::adapters::online::parse_stream_options(
            &flags.get("stream-option").map(|s| list(s)).unwrap_or_default(),
        )?,
        model_type: flags.get("model-type").cloned().unwrap_or_default(),
    })
}

fn pass2_note(p: &Pass2) -> String {
    let mut v = vec![format!("backend {}", p.kind.name())];
    if let Some(r) = p.rules {
        v.push(format!("endpoint rules {}/{}/{} s", r.0, r.1, r.2));
    }
    if p.vad_none {
        v.push("VAD off (gate skips digital silence only)".into());
    }
    if p.shape.primer_samples > 0 {
        v.push(format!("silence primer {} ms", p.shape.primer_samples / 16));
    }
    if p.shape.fade_samples > 0 {
        v.push(format!("fade-in {} ms", p.shape.fade_samples / 16));
    }
    if p.kind == backends::Kind::Offline {
        v.push(format!(
            "segment path: partial re-decode every {} ms (0 = finals only), max segment {} s, ITN {}",
            p.seg.partial_every / 16,
            p.seg.max_len / 16_000,
            p.itn
        ));
        if p.seg.cut_search > 0 {
            v.push(format!("forced cut at the quietest point of the last {} ms", p.seg.cut_search / 16));
        }
        if p.seg.late_from > 0 && p.seg.partial_late > 0 {
            v.push(format!(
                "partials every {} ms once a segment is {} ms long",
                p.seg.partial_late / 16,
                p.seg.late_from / 16
            ));
        }
        if !p.stream_options.is_empty() {
            v.push(format!("stream options {:?}", p.stream_options));
        }
        if !p.model_type.is_empty() {
            v.push(format!("model type {}", p.model_type));
        }
        if p.min_chars > 0 {
            v.push(format!("segment texts under {} letters/digits dropped", p.min_chars));
        }
        if p.speech_only {
            v.push("SenseVoice event filter: text kept only from segments tagged Speech".into());
        }
    }
    v.join(", ")
}

fn make_backend(
    assets: &Path,
    flags: &HashMap<String, String>,
    model_dir: PathBuf,
    lang: &str,
) -> Result<run::Backend, String> {
    let p = pass2(flags)?;
    let f = |k: &str, d: &str| flags.get(k).cloned().unwrap_or_else(|| d.to_owned());
    Ok(run::Backend {
        runtime_dir: assets.join("runtime/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib/lib"),
        model_dir,
        int8: flags.contains_key("int8"),
        threads: f("threads", "1").parse().unwrap_or(1),
        vad_model: assets.join("dl/silero_vad.onnx"),
        vad_threshold: f("vad-threshold", "0.35").parse().unwrap_or(0.5),
        kind: p.kind,
        rules: p.rules,
        shape: p.shape,
        seg: p.seg,
        model_language: p.model_language.unwrap_or_else(|| lang.to_owned()),
        itn: p.itn,
        vad_off: p.vad_none,
        speech_only: p.speech_only,
        min_chars: p.min_chars,
        stream_options: p.stream_options,
        model_type: p.model_type,
        cpu_config: flags.get("cpu-config").map(|f| std::path::absolute(f).unwrap_or_else(|_| PathBuf::from(f))),
        pack: match flags.get("pack") {
            Some(id) => {
                let pack = cyex_captions::packs::by_id(id).ok_or(format!("unknown --pack {id}"))?;
                Some((assets.to_path_buf(), pack))
            }
            None => None,
        },
    })
}

/// Files a model folder holds (recursive, test audio and docs skipped), for hashing.
fn model_folder_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if name != "test_wavs" {
                    todo.push(p);
                }
            } else if !name.ends_with(".md") && !name.ends_with(".sh") && name != "README" {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// True when the file contains `needle` (read in 8 MiB blocks with overlap).
fn file_contains(p: &Path, needle: &[u8]) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(p) else {
        return false;
    };
    let mut buf = vec![0u8; 8 << 20];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        let n = match f.read(&mut buf) {
            Ok(0) | Err(_) => return false,
            Ok(n) => n,
        };
        carry.extend_from_slice(&buf[..n]);
        if carry.windows(needle.len()).any(|w| w == needle) {
            return true;
        }
        let keep = carry.len().saturating_sub(needle.len());
        carry.drain(..keep);
    }
}

/// Quantisation of a model: `int8` when a model file is named `*.int8.*` or was written by the
/// ONNX Runtime quantiser (metadata `onnxruntime.quant`), else `fp32`. Pass 3: the Kroko files
/// are int8 inside despite plain names, which the name-only rule of passes 1-2 missed.
fn quant_label(files: &[PathBuf]) -> &'static str {
    let onnx: Vec<&PathBuf> = files
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "onnx"))
        .collect();
    let int8 = onnx.iter().any(|p| {
        p.file_name().is_some_and(|n| n.to_string_lossy().contains(".int8."))
            || file_contains(p, b"onnxruntime.quant")
    });
    if int8 {
        "int8"
    } else if onnx.is_empty() {
        "n/a (Kaldi)"
    } else {
        "fp32"
    }
}

/// Total machine CPU load in percent (5 samples, 1 s apart), for the run log.
fn machine_load() -> Option<f64> {
    let o = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "$s=0;1..5|%{$s+=(Get-CimInstance Win32_Processor|Measure-Object LoadPercentage -Average).Average;Start-Sleep -Milliseconds 1000};[math]::Round($s/5,1)",
        ])
        .output()
        .ok()?;
    String::from_utf8_lossy(&o.stdout).trim().parse().ok()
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
            let b = match make_backend(
                &assets,
                &args.flags,
                assets.join("models").join(fl("model", "")),
                &fl("language", "en"),
            ) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(EXIT_USAGE);
                }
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
                    if let Some(ec) = &t.events_by_label {
                        println!("segment events (kept, dropped): {ec}");
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::from(EXIT_BACKEND)
                }
            }
        }
        Some("worker") => worker(&args, &repo, &assets),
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
    let p2 = match pass2(&args.flags) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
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
    let backend = match make_backend(
        assets,
        &args.flags,
        model_dir.clone(),
        langs.first().map(String::as_str).unwrap_or("en"),
    ) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let used_files: Vec<PathBuf> = match p2.kind {
        backends::Kind::Sherpa => match cyex_captions::sherpa::ModelConfig::from_dir(&model_dir, backend.int8) {
            Ok(m) => m.files(),
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::from(EXIT_BACKEND);
            }
        },
        backends::Kind::Offline => {
            match cyex_captions::adapters::offline::OfflineModel::from_dir(&model_dir, backend.int8, "") {
                Ok(m) => m.files(),
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(EXIT_BACKEND);
                }
            }
        }
        backends::Kind::Kaldi => model_folder_files(&model_dir),
    };
    let isolate = args.flags.contains_key("isolate");
    let rt_version = match cyex_captions::sherpa::Runtime::load(&backend.runtime_dir) {
        Ok(r) => r.version().to_owned(),
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(EXIT_BACKEND);
        }
    };
    let model_files: Vec<Value> = used_files
        .iter()
        .chain(std::iter::once(&backend.vad_model))
        .map(|p| {
            let (h, n) = manifest::sha256_file(p).unwrap_or_default();
            json!({ "file": p.strip_prefix(assets).unwrap_or(p).to_string_lossy().replace('\\', "/"), "sha256": h, "bytes": n })
        })
        .collect();
    let quant = quant_label(&used_files);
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
        let backend = {
            let mut b = backend.clone();
            if p2.model_language.is_none() {
                b.model_language = lang.clone();
            }
            b
        };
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
                    let mut load = machine_load();
                    // `--wait-load N`: wait (up to 30 min) until total machine load is under N %.
                    if let Some(limit) = args.flags.get("wait-load").and_then(|v| v.parse::<f64>().ok()) {
                        let t0 = std::time::Instant::now();
                        while load.is_some_and(|l| l >= limit) && t0.elapsed().as_secs() < 1_800 {
                            log(&format!("  machine load {load:?} % >= {limit} %: waiting"));
                            std::thread::sleep(std::time::Duration::from_secs(30));
                            load = machine_load();
                        }
                    }
                    log(&format!("  machine load before: {load:?} %"));
                    let r = if isolate {
                        run_isolated(&args.flags, lang, n, arr)
                    } else {
                        run::multi(&backend, opts, &a01, n, arr, &warm, cer, &mut Default::default())
                    };
                    match r {
                        Ok(mut m) => {
                            m.machine_load_pct = load;
                            reps.push(m)
                        }
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(EXIT_BACKEND);
                        }
                    }
                }
                reps.sort_by(|a, b| a.cpu_per_audio_s.total_cmp(&b.cpu_per_audio_s));
                let cpus: Vec<f64> = reps.iter().map(|m| m.cpu_per_audio_s).collect();
                let incr: Vec<String> = reps
                    .iter()
                    .map(|m| format!("{:.1}/{:.1}", m.incremental_private_mib, m.process_base_mib))
                    .collect();
                log(&format!("  incremental/base MiB repeats (sorted by CPU) {incr:?}"));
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
        "backend": match p2.kind { backends::Kind::Sherpa => "sherpa-onnx", backends::Kind::Offline => "sherpa-onnx offline (VAD segments)", backends::Kind::Kaldi => "sherpa-onnx kaldi (Vosk)" },
        "backend_version": rt_version,
        "model": model,
        "model_files": model_files,
        "quantisation": quant,
        "threads": threads,
        "pipeline": run::pipeline_name(pipeline),
        "pass2_options": pass2_note(&p2),
        "isolated_worker": isolate,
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

fn engine_opts(flags: &HashMap<String, String>) -> run::Opts {
    let f = |k: &str, d: &str| flags.get(k).cloned().unwrap_or_else(|| d.to_owned());
    run::Opts {
        pipeline: run::pipeline(
            &f("pipeline", "gated"),
            f("preroll-ms", "").parse().ok(),
            f("hangover-ms", "").parse().ok(),
        ),
        max_batch: f("batch", "6").parse().unwrap_or(6),
        agc: f("agc", "on") != "off",
    }
}

/// Flags handed to the isolated worker: everything that shapes the engine, nothing about
/// reporting or which runs to do.
fn worker_args(flags: &HashMap<String, String>, lang: &str, n: usize, arrival: &str) -> Vec<String> {
    const SKIP: [&str; 10] = [
        "streams", "arrival", "repeat", "output", "compare", "isolate", "language", "no-quality", "suite", "wait-load",
    ];
    let mut keys: Vec<&String> = flags.keys().filter(|k| !SKIP.contains(&k.as_str())).collect();
    keys.sort();
    let mut v = vec!["worker".to_owned()];
    for k in keys {
        v.push(format!("--{k}"));
        if !matches!(k.as_str(), "int8" | "verify-fixtures" | "help" | "no-itn" | "speech-only") {
            v.push(flags[k].clone());
        }
    }
    v.extend([
        "--language".into(),
        lang.into(),
        "--streams".into(),
        n.to_string(),
        "--arrival".into(),
        arrival.into(),
    ]);
    v
}

/// One multi-stream run in a fresh worker process (benchmark-v1.1 2): the process exits
/// after the run, so nothing it held can stay behind in the caller.
fn run_isolated(flags: &HashMap<String, String>, lang: &str, n: usize, arrival: &str) -> Result<run::MultiResult, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let out = std::process::Command::new(exe)
        .args(worker_args(flags, lang, n, arrival))
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|e| format!("worker: {e}"))?;
    if !out.status.success() {
        return Err(format!("worker exited with {}", out.status));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().rev().find(|l| l.starts_with('{')).ok_or("worker printed no result")?;
    let v: Value = serde_json::from_str(line).map_err(|e| format!("worker result: {e}"))?;
    report::multi_from_json(&v).ok_or_else(|| "worker result: missing fields".to_owned())
}

/// `caption-bench worker ...`: one multi-stream run, result as one JSON line on stdout.
fn worker(args: &Args, repo: &Path, assets: &Path) -> ExitCode {
    let base = sys::mem().private;
    let f = |k: &str, d: &str| args.flags.get(k).cloned().unwrap_or_else(|| d.to_owned());
    let lang = f("language", "en");
    let split = f("split", "eval");
    let n: usize = f("streams", "1").parse().unwrap_or(1);
    let arrival: &'static str = if f("arrival", "sync") == "async" { "async" } else { "sync" };
    let cer = matches!(lang.as_str(), "ko" | "ja");
    let model_dir = assets.join("models").join(f("model", ""));
    let backend = match make_backend(assets, &args.flags, model_dir, &lang) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let items = match run::load_refs(repo, assets, &split, &lang) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(EXIT_INTEGRITY);
        }
    };
    let a01: Vec<run::Item> = items.into_iter().filter(|i| i.category == "A01").collect();
    let warm: Vec<f32> = a01
        .iter()
        .take(8)
        .filter_map(|i| wav::read_mono16k(&i.file).ok())
        .flatten()
        .take(60 * 16_000)
        .collect();
    let mut seen = observe::Observe::default();
    seen.trim = args.flags.contains_key("trim");
    match run::multi(&backend, engine_opts(&args.flags), &a01, n, arrival, &warm, cer, &mut seen) {
        Ok(mut m) => {
            if let Some(p) = args.flags.get("observe")
                && let Err(e) = std::fs::write(p, format!("{:#}\n", seen.json(&m)))
            {
                eprintln!("{p}: {e}");
                return ExitCode::from(EXIT_INTEGRITY);
            }
            m.isolated = true;
            m.process_base_mib = base as f64 / sys::MIB;
            println!("{}", report::multi_json(&m));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(EXIT_BACKEND)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(a: &[&str]) -> HashMap<String, String> {
        parse_from(a.iter().map(|s| s.to_string())).unwrap().flags
    }

    /// B1: pass-2 flags parse; defaults reproduce pass 1 (no rules override, no shaping).
    #[test]
    fn b1_pass2_flags() {
        let d = pass2(&flags(&["--suite", "v1"])).unwrap();
        assert_eq!(d.kind, backends::Kind::Sherpa);
        assert_eq!(d.rules, None);
        assert_eq!(d.shape, Default::default());
        assert_eq!(d.seg.partial_every, 0);
        let p = pass2(&flags(&[
            "--backend", "sherpa-offline", "--rule1", "6", "--primer-ms", "300", "--fade-ms", "100",
            "--partial-ms", "1000", "--max-seg-s", "15", "--no-itn",
        ]))
        .unwrap();
        assert_eq!(p.kind, backends::Kind::Offline);
        assert_eq!(p.rules, Some((6.0, 0.8, 20.0)));
        assert_eq!(p.shape.primer_samples, 4_800);
        assert_eq!(p.shape.fade_samples, 1_600);
        assert_eq!(p.seg.partial_every, 16_000);
        assert_eq!(p.seg.max_len, 240_000);
        assert!(!p.itn);
        assert!(!d.vad_none);
        assert!(pass2(&flags(&["--vad", "none"])).unwrap().vad_none);
        assert!(pass2(&flags(&["--backend", "whisper.cpp"])).is_err());
        assert!(pass2(&flags(&["--rule1", "x"])).is_err());
    }

    /// B2: a worker result survives the JSON round trip field for field.
    #[test]
    fn b2_multi_json_round_trip() {
        let m = run::MultiResult {
            streams: 6,
            arrival: "async",
            batch: 1,
            source: "A01".into(),
            audio_s_total: 1.5,
            audio_s_longest: 0.5,
            cpu_s: 0.25,
            wall_s: 0.75,
            cpu_per_audio_s: 0.02,
            machine_cpu_pct: 0.7,
            rtf: 0.1,
            private_before_mib: 100.0,
            private_loaded_mib: 150.0,
            private_peak_mib: 200.0,
            ws_peak_mib: 210.0,
            incremental_private_mib: 100.0,
            retained_private_mib: 1.0,
            threads_loaded: 6,
            load_s: 0.5,
            decode_calls: 10,
            decoded_streams: 12,
            dropped_samples: 0,
            first_partials: vec![1.0, 2.5],
            hyps: vec![("a".into(), "hello there".into())],
            isolated: true,
            process_base_mib: 3.5,
            machine_load_pct: Some(4.0),
            seg_work: Some((3, 9.5)),
        };
        let back = report::multi_from_json(&report::multi_json(&m)).unwrap();
        assert_eq!(format!("{m:?}"), format!("{back:?}"));
    }

    /// Q1: int8 is read from the quantiser metadata, not only from the file name.
    #[test]
    fn q1_quant_label_from_metadata() {
        let d = std::env::temp_dir().join(format!("cyex-q1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let plain = d.join("encoder.onnx");
        std::fs::write(&plain, vec![7u8; 9 << 20]).unwrap();
        assert_eq!(quant_label(std::slice::from_ref(&plain)), "fp32");
        let mut q = vec![7u8; (8 << 20) - 5];
        q.extend_from_slice(b"onnx.infer onnxruntime.quant");
        std::fs::write(&plain, &q).unwrap();
        assert_eq!(
            quant_label(std::slice::from_ref(&plain)),
            "int8",
            "marker across the 8 MiB block edge"
        );
        let named = d.join("encoder.int8.onnx");
        std::fs::write(&named, b"x").unwrap();
        assert_eq!(quant_label(&[named]), "int8");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// B3: the worker gets the engine flags, never the reporting ones.
    #[test]
    fn b3_worker_args() {
        let fl = flags(&[
            "--suite", "v1", "--model", "m", "--int8", "--isolate", "--output", "x", "--primer-ms", "300",
        ]);
        let a = worker_args(&fl, "en", 6, "sync");
        assert_eq!(a[0], "worker");
        assert!(a.contains(&"--int8".to_owned()) && a.contains(&"--primer-ms".to_owned()));
        assert!(!a.contains(&"--isolate".to_owned()) && !a.contains(&"--output".to_owned()));
        assert!(a.windows(2).any(|w| w[0] == "--streams" && w[1] == "6"));
    }
}