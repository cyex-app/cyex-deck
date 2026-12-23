//! Aggregation, gate evaluation against thresholds.json, JSON + Markdown reports.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::metrics::{self, Counts};
use crate::run::{FileResult, MultiResult, tokens};

/// Stand-in latency for "never showed a meaningful caption" (counts against p95).
pub const NEVER: f64 = 999.0;

pub const BLOCKED: [(&str, &str); 3] = [
    (
        "A05",
        "Regional accents: no accent-labelled licensed corpus with transcripts",
    ),
    (
        "A08",
        "Gaming terminology: no licensed gaming speech with transcripts",
    ),
    ("A15", "Shouting and laughter: no licensed source"),
];

pub struct LangRun {
    pub lang: String,
    pub cer: bool,
    pub files: Vec<FileResult>,
    pub meta: Value,
    pub nondeterministic: Option<usize>,
    pub multi: Vec<MultiResult>,
    /// (fixture id, reference text) of every item of the run.
    pub refs: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct Agg {
    pub files: usize,
    pub minutes: f64,
    pub words: Counts,
    pub chars: Counts,
    pub missing_begin: usize,
    pub missing_end: usize,
    pub loops: usize,
    pub dups: usize,
    pub halluc: usize,
    pub first_partial: Vec<f64>,
    pub finalise: Vec<f64>,
    pub gaps: Vec<f64>,
    pub partials: usize,
    pub unstable: usize,
    pub output_chars: usize,
    pub false_captions: usize,
}

pub fn aggregate(files: &[FileResult]) -> BTreeMap<String, Agg> {
    let mut m: BTreeMap<String, Agg> = BTreeMap::new();
    for f in files {
        let a = m.entry(f.category.clone()).or_default();
        a.files += 1;
        a.minutes += f.audio_s / 60.0;
        a.words.add(f.words);
        a.chars.add(f.chars);
        a.missing_begin += usize::from(f.missing_begin);
        a.missing_end += usize::from(f.missing_end);
        a.loops += f.loops;
        a.dups += f.dups;
        a.halluc += f.halluc;
        if !f.reference.is_empty() && f.timed {
            a.first_partial.push(f.first_partial.unwrap_or(NEVER));
            a.finalise.push(f.finalise.unwrap_or(NEVER));
        }
        a.gaps.extend_from_slice(&f.partial_gaps);
        a.partials += f.partials;
        a.unstable += f.unstable;
        a.output_chars += f.output_chars;
        a.false_captions += f.false_captions;
    }
    m
}

fn p(v: &[f64], q: f64) -> Option<f64> {
    (!v.is_empty()).then(|| metrics::percentile(v, q))
}

pub struct GateResult {
    pub id: String,
    pub class: String,
    pub what: String,
    pub lang: String,
    pub scope: String,
    pub value: Option<f64>,
    pub op: String,
    pub threshold: f64,
    pub status: &'static str,
    pub note: String,
}

fn cmp(v: f64, op: &str, t: f64) -> bool {
    match op {
        "<=" => v <= t,
        "<" => v < t,
        "==" => (v - t).abs() < 1e-12,
        ">=" => v >= t,
        _ => false,
    }
}

const PROXY: [&str; 19] = [
    "A01", "A02", "A03", "A04", "A06", "A09", "A10", "A16", "A17", "A19", "A20", "A21", "A22", "A23", "A24",
    "A11", "A13", "A14", "A12",
];

fn multi_for(r: &LangRun, n: usize) -> Vec<&MultiResult> {
    r.multi.iter().filter(|m| m.streams == n).collect()
}

pub fn evaluate(thresholds: &Value, runs: &[LangRun], cer_langs: &[String]) -> Vec<GateResult> {
    let mut out = Vec::new();
    let gates = thresholds["gates"].as_array().cloned().unwrap_or_default();
    for r in runs {
        let agg = aggregate(&r.files);
        let quality_ran = !r.files.is_empty();
        let is_cer = cer_langs.contains(&r.lang);
        for g in &gates {
            let langs = g["languages"].as_str().unwrap_or("all");
            if (langs == "wer" && is_cer) || (langs == "cer" && !is_cer) {
                continue;
            }
            let metric = g["metric"].as_str().unwrap_or("");
            let op = g["op"].as_str().unwrap_or("<=").to_owned();
            let th = g["value"].as_f64().unwrap_or(0.0);
            let cats: Vec<String> = g["categories"]
                .as_array()
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
                .unwrap_or_default();
            let mut push = |scope: String, value: Option<f64>, note: String| {
                let status = match value {
                    None => "Not tested",
                    Some(v) if cmp(v, &op, th) => "Passed",
                    Some(_) => "Failed",
                };
                out.push(GateResult {
                    id: g["id"].as_str().unwrap_or("").to_owned(),
                    class: g["class"].as_str().unwrap_or("").to_owned(),
                    what: g["what"].as_str().unwrap_or("").to_owned(),
                    lang: r.lang.clone(),
                    scope,
                    value,
                    op: op.clone(),
                    threshold: th,
                    status,
                    note,
                });
            };
            let proxy_note = |c: &str| {
                if PROXY.contains(&c) {
                    "proxy fixture (FLEURS read speech / synthetic audio)".to_owned()
                } else {
                    String::new()
                }
            };
            match metric {
                "wer" | "cer" => {
                    for c in &cats {
                        let v = agg.get(c).map(|a| {
                            if metric == "wer" {
                                a.words.rate()
                            } else {
                                a.chars.rate()
                            }
                        });
                        push(c.clone(), v, proxy_note(c));
                    }
                }
                "output_chars" => push(
                    "A12".into(),
                    agg.get("A12").map(|a| a.output_chars as f64),
                    String::new(),
                ),
                "false_captions_per_10min" => {
                    let (mut n, mut min) = (0usize, 0f64);
                    for c in &cats {
                        if let Some(a) = agg.get(c) {
                            n += a.false_captions;
                            min += a.minutes;
                        }
                    }
                    push(
                        cats.join("+"),
                        (min > 0.0).then(|| n as f64 / min * 10.0),
                        format!("{n} false captions in {min:.1} min (tail silence included)"),
                    );
                }
                "repeat_loops" => push(
                    "ALL".into(),
                    quality_ran.then(|| agg.values().map(|a| a.loops).sum::<usize>() as f64),
                    String::new(),
                ),
                "missing_beginning_rate" | "missing_ending_rate" => {
                    for c in &cats {
                        let v = agg.get(c).map(|a| {
                            let k = if metric == "missing_beginning_rate" {
                                a.missing_begin
                            } else {
                                a.missing_end
                            };
                            k as f64 / a.files.max(1) as f64
                        });
                        push(c.clone(), v, proxy_note(c));
                    }
                }
                "nondeterministic_files" => {
                    push("A01".into(), r.nondeterministic.map(|x| x as f64), String::new())
                }
                "first_partial_p95_s" | "first_partial_p50_s" | "finalise_p50_s" => {
                    let q = if metric == "first_partial_p50_s" || metric == "finalise_p50_s" {
                        50.0
                    } else {
                        95.0
                    };
                    for c in &cats {
                        if c == "MULTI6" {
                            for m in multi_for(r, 6) {
                                let v = p(&m.first_partials, q);
                                push(
                                    format!("MULTI6 {} batch {}", m.arrival, m.batch),
                                    v,
                                    "6 streams".into(),
                                );
                            }
                            if multi_for(r, 6).is_empty() {
                                push("MULTI6".into(), None, String::new());
                            }
                            continue;
                        }
                        let v = agg.get(c).and_then(|a| {
                            p(
                                if metric == "finalise_p50_s" {
                                    &a.finalise
                                } else {
                                    &a.first_partial
                                },
                                q,
                            )
                        });
                        push(
                            c.clone(),
                            v,
                            "engine part only (no capture, IPC or render)".into(),
                        );
                    }
                }
                "contamination_ngrams" | "multistream_wer_delta" => {
                    let refs: BTreeMap<&str, &str> =
                        r.refs.iter().map(|(i, t)| (i.as_str(), t.as_str())).collect();
                    // 1-stream text per file: the quality run, else the MULTI1 run.
                    let mut base: BTreeMap<&str, f64> =
                        r.files.iter().map(|f| (f.id.as_str(), f.words.rate())).collect();
                    if base.is_empty()
                        && let Some(m1) = r.multi.iter().find(|m| m.streams == 1)
                    {
                        for (id, hyp) in &m1.hyps {
                            if let Some(t) = refs.get(id.as_str()) {
                                base.insert(
                                    id.as_str(),
                                    metrics::align(&tokens(t, false), &tokens(hyp, false)).0.rate(),
                                );
                            }
                        }
                    }
                    let mut any = false;
                    for m in r.multi.iter().filter(|m| m.streams > 1) {
                        any = true;
                        let mut contam = 0usize;
                        let mut delta = 0f64;
                        let mut compared = 0usize;
                        let all_refs: Vec<Vec<String>> = m
                            .hyps
                            .iter()
                            .filter_map(|(id, _)| refs.get(id.as_str()).map(|t| tokens(t, false)))
                            .collect();
                        for (id, hyp) in &m.hyps {
                            let Some(own) = refs.get(id.as_str()) else {
                                continue;
                            };
                            let own_t = tokens(own, false);
                            let others: Vec<&[String]> = all_refs
                                .iter()
                                .filter(|x| **x != own_t)
                                .map(|x| x.as_slice())
                                .collect();
                            contam += metrics::contamination(&own_t, &others, &tokens(hyp, false));
                            if let Some(b) = base.get(id.as_str()) {
                                let (c, _) = metrics::align(&own_t, &tokens(hyp, false));
                                delta = delta.max((c.rate() - b).abs());
                                compared += 1;
                            }
                        }
                        let scope = format!("MULTI{} {} batch {}", m.streams, m.arrival, m.batch);
                        if metric == "contamination_ngrams" {
                            push(scope, Some(contam as f64), String::new());
                        } else {
                            push(
                                scope,
                                (compared > 0).then_some(delta),
                                format!("{compared} files compared with the 1-stream quality run"),
                            );
                        }
                    }
                    if !any {
                        push("MULTI".into(), None, String::new());
                    }
                }
                "rtf" | "machine_cpu_pct" | "incremental_private_mib" => {
                    let n: usize = cats
                        .first()
                        .and_then(|c| c.trim_start_matches("MULTI").parse().ok())
                        .unwrap_or(0);
                    let ms = multi_for(r, n);
                    if ms.is_empty() {
                        push(cats.join(","), None, String::new());
                    }
                    for m in ms {
                        let v = match metric {
                            "rtf" => m.rtf,
                            "machine_cpu_pct" => m.machine_cpu_pct,
                            _ => m.incremental_private_mib,
                        };
                        push(
                            format!("MULTI{n} {} batch {}", m.arrival, m.batch),
                            Some(v),
                            "engine only, offline-derived; continuous speech".into(),
                        );
                    }
                }
                "retained_private_mib" => {
                    let v = r
                        .multi
                        .iter()
                        .map(|m| m.retained_private_mib)
                        .fold(None, |a: Option<f64>, x| Some(a.map_or(x, |y| y.max(x))));
                    push("UNLOAD (max over runs)".into(), v, String::new());
                }
                _ => push(cats.join(","), None, format!("unknown metric {metric}")),
            }
        }
    }
    out
}

pub fn multi_json(m: &MultiResult) -> Value {
    json!({
        "streams": m.streams, "arrival": m.arrival, "max_batch": m.batch, "source": m.source,
        "audio_s_total": m.audio_s_total, "audio_s_longest": m.audio_s_longest,
        "cpu_s": m.cpu_s, "wall_s": m.wall_s, "cpu_per_audio_s": m.cpu_per_audio_s,
        "machine_cpu_pct": m.machine_cpu_pct, "rtf": m.rtf,
        "private_before_mib": m.private_before_mib, "private_loaded_mib": m.private_loaded_mib,
        "private_peak_mib": m.private_peak_mib, "ws_peak_mib": m.ws_peak_mib,
        "incremental_private_mib": m.incremental_private_mib, "retained_private_mib": m.retained_private_mib,
        "threads_loaded": m.threads_loaded, "load_s": m.load_s,
        "decode_calls": m.decode_calls, "decoded_streams": m.decoded_streams,
        "avg_batch": m.decoded_streams as f64 / m.decode_calls.max(1) as f64,
        "dropped_samples": m.dropped_samples,
        "first_partial_p50_s": p(&m.first_partials, 50.0), "first_partial_p95_s": p(&m.first_partials, 95.0),
        "hyps": m.hyps.iter().map(|(id, h)| json!([id, h])).collect::<Vec<_>>(),
        "first_partials": m.first_partials,
        "isolated": m.isolated, "process_base_mib": m.process_base_mib,
        "worker_private_mib": if m.isolated { Some(m.process_base_mib + m.incremental_private_mib) } else { None },
        "machine_load_pct": m.machine_load_pct,
        "segment_decode_calls": m.seg_work.map(|w| w.0), "segment_audio_s_decoded": m.seg_work.map(|w| w.1),
    })
}

/// Inverse of `multi_json` (the isolated worker prints JSON; the parent reads it back).
pub fn multi_from_json(v: &Value) -> Option<MultiResult> {
    let fl = |k: &str| v[k].as_f64();
    let u = |k: &str| v[k].as_u64();
    Some(MultiResult {
        streams: u("streams")? as usize,
        arrival: if v["arrival"].as_str()? == "async" { "async" } else { "sync" },
        batch: u("max_batch")? as usize,
        source: v["source"].as_str()?.to_owned(),
        audio_s_total: fl("audio_s_total")?,
        audio_s_longest: fl("audio_s_longest")?,
        cpu_s: fl("cpu_s")?,
        wall_s: fl("wall_s")?,
        cpu_per_audio_s: fl("cpu_per_audio_s")?,
        machine_cpu_pct: fl("machine_cpu_pct")?,
        rtf: fl("rtf")?,
        private_before_mib: fl("private_before_mib")?,
        private_loaded_mib: fl("private_loaded_mib")?,
        private_peak_mib: fl("private_peak_mib")?,
        ws_peak_mib: fl("ws_peak_mib")?,
        incremental_private_mib: fl("incremental_private_mib")?,
        retained_private_mib: fl("retained_private_mib")?,
        threads_loaded: u("threads_loaded")? as u32,
        load_s: fl("load_s")?,
        decode_calls: u("decode_calls")?,
        decoded_streams: u("decoded_streams")?,
        dropped_samples: u("dropped_samples")?,
        first_partials: v["first_partials"].as_array()?.iter().filter_map(Value::as_f64).collect(),
        hyps: v["hyps"]
            .as_array()?
            .iter()
            .filter_map(|p| Some((p[0].as_str()?.to_owned(), p[1].as_str()?.to_owned())))
            .collect(),
        isolated: v["isolated"].as_bool()?,
        process_base_mib: fl("process_base_mib")?,
        machine_load_pct: fl("machine_load_pct"),
        seg_work: match (u("segment_decode_calls"), fl("segment_audio_s_decoded")) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => None,
        },
    })
}

fn agg_json(a: &Agg) -> Value {
    json!({
        "files": a.files, "minutes": a.minutes,
        "wer": a.words.rate(), "cer": a.chars.rate(), "ref_words": a.words.n,
        "sub_rate": a.words.sub as f64 / a.words.n.max(1) as f64,
        "del_rate": a.words.del as f64 / a.words.n.max(1) as f64,
        "ins_rate": a.words.ins as f64 / a.words.n.max(1) as f64,
        "missing_begin": a.missing_begin, "missing_end": a.missing_end,
        "repeat_loops": a.loops, "duplicates": a.dups, "hallucinated_runs": a.halluc,
        "first_partial_p50_s": p(&a.first_partial, 50.0), "first_partial_p95_s": p(&a.first_partial, 95.0),
        "finalise_p50_s": p(&a.finalise, 50.0), "finalise_p95_s": p(&a.finalise, 95.0),
        "partial_gap_p50_s": p(&a.gaps, 50.0), "partial_gap_p95_s": p(&a.gaps, 95.0),
        "partials": a.partials, "instability": a.unstable as f64 / a.partials.max(1) as f64,
        "output_chars": a.output_chars, "false_captions": a.false_captions,
    })
}

pub fn to_json(header: Value, runs: &[LangRun], gates: &[GateResult]) -> Value {
    let langs: Vec<Value> = runs
        .iter()
        .map(|r| {
            let agg = aggregate(&r.files);
            json!({
                "language": r.lang, "metric": if r.cer { "cer" } else { "wer" },
                "quality_meta": r.meta,
                "nondeterministic_files": r.nondeterministic,
                "categories": agg.iter().map(|(k, a)| (k.clone(), agg_json(a))).collect::<serde_json::Map<_, _>>(),
                "files": r.files.iter().map(|f| json!({
                    "id": f.id, "wer": f.words.rate(), "cer": f.chars.rate(), "hyp": f.hyp,
                    "first_partial_s": f.first_partial, "finalise_s": f.finalise,
                    "missing_begin": f.missing_begin, "missing_end": f.missing_end, "loops": f.loops,
                })).collect::<Vec<_>>(),
                "multi": r.multi.iter().map(multi_json).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "header": header,
        "languages": langs,
        "gates": gates.iter().map(|g| json!({
            "id": g.id, "class": g.class, "what": g.what, "language": g.lang, "scope": g.scope,
            "value": g.value, "op": g.op, "threshold": g.threshold, "status": g.status, "note": g.note,
        })).collect::<Vec<_>>(),
        "blocked": BLOCKED.iter().map(|(c, w)| json!({ "category": c, "why": w })).collect::<Vec<_>>(),
        "experimental": ["A07 overlapping speakers (scoring vs first speaker)", "A18 mixed language (single-language models)", "revision/instability metrics", "all FLEURS-based categories are read-speech proxies"],
        "not_tested": ["layer A scenarios P00-P30", "L01 L05 L07 L08 L09 L10", "lifecycle 3.8", "UI 3.9", "translation 3.10", "display punctuation", "language detection", "de/pt/ja/it", "60-minute endurance"],
    })
}

fn f(v: Option<f64>, d: usize) -> String {
    match v {
        Some(x) if x >= NEVER => "never".into(),
        Some(x) => format!("{x:.d$}"),
        None => "-".into(),
    }
}

pub fn to_markdown(rep: &Value, compare: Option<&Value>) -> String {
    let mut s = String::new();
    let h = &rep["header"];
    let _ = writeln!(s, "# {} report\n", h["suite"].as_str().unwrap_or(""));
    let _ = writeln!(
        s,
        "- Backend: {} {} | model `{}` ({}) | pipeline {} | AGC {} | max batch {} | threads {}",
        h["backend"],
        h["backend_version"],
        h["model"].as_str().unwrap_or(""),
        h["quantisation"].as_str().unwrap_or(""),
        h["pipeline"],
        h["agc"],
        h["max_batch"],
        h["threads"]
    );
    let _ = writeln!(
        s,
        "- Split {} | created {} | git {} (dirty {})",
        h["split"],
        h["created"],
        h["environment"]["git_commit"].as_str().unwrap_or(""),
        h["environment"]["git_dirty"]
    );
    let _ = writeln!(
        s,
        "- CPU {} | RAM {} GiB | {}",
        h["environment"]["cpu"].as_str().unwrap_or(""),
        h["environment"]["ram_gib"].as_str().unwrap_or(""),
        h["environment"]["os"].as_str().unwrap_or("")
    );
    let _ = writeln!(
        s,
        "- Layer E only (engine in-process, offline audio). App, UI and translation layers: Not tested.\n"
    );
    for l in rep["languages"].as_array().into_iter().flatten() {
        let _ = writeln!(
            s,
            "## {} ({} gated)\n",
            l["language"].as_str().unwrap_or(""),
            l["metric"].as_str().unwrap_or("")
        );
        let qm = &l["quality_meta"];
        if qm.is_object() {
            let _ = writeln!(
                s,
                "Quality pass: {:.1} min audio, {:.3} CPU-s per audio-s (1 stream, sequential).\n",
                qm["audio_s"].as_f64().unwrap_or(0.0) / 60.0,
                qm["cpu_per_audio_s"].as_f64().unwrap_or(0.0)
            );
        }
        let _ = writeln!(
            s,
            "| Cat | Files | Min | WER | CER | Sub | Del | Ins | Miss begin | Miss end | Loops | Dups | Halluc | L02 p50 | L02 p95 | L03 p50 | Out chars | False |"
        );
        let _ = writeln!(
            s,
            "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
        );
        for (k, a) in l["categories"].as_object().into_iter().flatten() {
            let g = |x: &str| a[x].as_f64();
            let _ = writeln!(
                s,
                "| {k} | {} | {:.1} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                a["files"],
                g("minutes").unwrap_or(0.0),
                f(g("wer"), 3),
                f(g("cer"), 3),
                f(g("sub_rate"), 3),
                f(g("del_rate"), 3),
                f(g("ins_rate"), 3),
                a["missing_begin"],
                a["missing_end"],
                a["repeat_loops"],
                a["duplicates"],
                a["hallucinated_runs"],
                f(g("first_partial_p50_s"), 2),
                f(g("first_partial_p95_s"), 2),
                f(g("finalise_p50_s"), 2),
                a["output_chars"],
                a["false_captions"]
            );
        }
        if let Some(ms) = l["multi"].as_array().filter(|m| !m.is_empty()) {
            let _ = writeln!(
                s,
                "\n| Streams | Arrival | Batch | Audio min | CPU-s/audio-s | Machine CPU % | RTF | Avg batch | Private before | Peak private | Incr. MiB | Retained MiB | Threads | Load s | L02 p50 | L02 p95 |"
            );
            let _ = writeln!(
                s,
                "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
            );
            for m in ms {
                let g = |x: &str| m[x].as_f64();
                let _ = writeln!(
                    s,
                    "| {} | {} | {} | {:.1} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                    m["streams"],
                    m["arrival"].as_str().unwrap_or(""),
                    m["max_batch"],
                    g("audio_s_total").unwrap_or(0.0) / 60.0,
                    f(g("cpu_per_audio_s"), 4),
                    f(g("machine_cpu_pct"), 2),
                    f(g("rtf"), 3),
                    f(g("avg_batch"), 2),
                    f(g("private_before_mib"), 1),
                    f(g("private_peak_mib"), 1),
                    f(g("incremental_private_mib"), 1),
                    f(g("retained_private_mib"), 1),
                    m["threads_loaded"],
                    f(g("load_s"), 2),
                    f(g("first_partial_p50_s"), 2),
                    f(g("first_partial_p95_s"), 2)
                );
            }
            if ms.iter().any(|m| m["isolated"].as_bool() == Some(true) || m["machine_load_pct"].is_number()) {
                let _ = writeln!(
                    s,
                    "\n| Streams | Arrival | Isolated | Machine load before % | Process base MiB | Worker private MiB (base + incr.) | Segment decodes | Segment audio s decoded |"
                );
                let _ = writeln!(s, "|---|---|---|---|---|---|---|---|");
                for m in ms {
                    let g = |x: &str| m[x].as_f64();
                    let _ = writeln!(
                        s,
                        "| {} | {} | {} | {} | {} | {} | {} | {} |",
                        m["streams"],
                        m["arrival"].as_str().unwrap_or(""),
                        m["isolated"],
                        f(g("machine_load_pct"), 0),
                        f(g("process_base_mib"), 1),
                        f(g("worker_private_mib"), 1),
                        m["segment_decode_calls"],
                        f(g("segment_audio_s_decoded"), 1)
                    );
                }
            }
        }
        let _ = writeln!(s);
    }
    let old: BTreeMap<String, f64> = compare
        .and_then(|c| c["gates"].as_array())
        .map(|a| {
            a.iter()
                .filter_map(|g| {
                    Some((
                        format!(
                            "{}|{}|{}",
                            g["id"].as_str()?,
                            g["language"].as_str()?,
                            g["scope"].as_str()?
                        ),
                        g["value"].as_f64()?,
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    for status in ["Failed", "Passed", "Not tested"] {
        let gates: Vec<&Value> = rep["gates"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|g| g["status"] == status)
            .collect();
        let _ = writeln!(s, "## {status} ({})\n", gates.len());
        if gates.is_empty() {
            continue;
        }
        let _ = writeln!(
            s,
            "| Gate | Class | Lang | Scope | Value | Rule | Note |{}",
            if compare.is_some() { " Old | Delta |" } else { "" }
        );
        let _ = writeln!(
            s,
            "|---|---|---|---|---|---|---|{}",
            if compare.is_some() { "---|---|" } else { "" }
        );
        let mut gates = gates;
        gates.sort_by_key(|g| {
            (
                g["class"] != "required",
                g["id"].as_str().unwrap_or("").to_owned(),
            )
        });
        for g in gates {
            let key = format!(
                "{}|{}|{}",
                g["id"].as_str().unwrap_or(""),
                g["language"].as_str().unwrap_or(""),
                g["scope"].as_str().unwrap_or("")
            );
            let v = g["value"].as_f64();
            let extra = if compare.is_some() {
                let o = old.get(&key).copied();
                format!(" {} | {} |", f(o, 3), f(o.zip(v).map(|(a, b)| b - a), 3))
            } else {
                String::new()
            };
            let _ = writeln!(
                s,
                "| {} {} | {} | {} | {} | {} | {} {} | {} |{extra}",
                g["id"].as_str().unwrap_or(""),
                g["what"].as_str().unwrap_or(""),
                g["class"].as_str().unwrap_or(""),
                g["language"].as_str().unwrap_or(""),
                g["scope"].as_str().unwrap_or(""),
                f(v, 3),
                g["op"].as_str().unwrap_or(""),
                g["threshold"],
                g["note"].as_str().unwrap_or("")
            );
        }
        let _ = writeln!(s);
    }
    let _ = writeln!(s, "## Blocked\n");
    for b in rep["blocked"].as_array().into_iter().flatten() {
        let _ = writeln!(
            s,
            "- {}: {}",
            b["category"].as_str().unwrap_or(""),
            b["why"].as_str().unwrap_or("")
        );
    }
    let _ = writeln!(s, "\n## Experimental\n");
    for b in rep["experimental"].as_array().into_iter().flatten() {
        let _ = writeln!(s, "- {}", b.as_str().unwrap_or(""));
    }
    let _ = writeln!(s, "\n## Not tested\n");
    for b in rep["not_tested"].as_array().into_iter().flatten() {
        let _ = writeln!(s, "- {}", b.as_str().unwrap_or(""));
    }
    s
}
