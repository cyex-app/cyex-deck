//! Engine-layer runs (benchmark-v1.md section 3): quality per fixture, multi-stream
//! resources and latency, unload.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cyex_captions::adapters::offline::{OfflineBackend, OfflineModel};
use cyex_captions::adapters::online::{OnlineBackend, OnlineKind};
use cyex_captions::adapters::segment::SegConfig;
use cyex_captions::adapters::shaper::{ShapeConfig, Shaped};
use cyex_captions::any;
use cyex_captions::packs::Pack;
use cyex_captions::sherpa::{ModelConfig, Runtime, SherpaBackend, VadConfig};
use cyex_captions::{CueKind, Engine, EngineConfig, GateConfig, Generation, Pipeline, SessionId};
use serde_json::{Value, json};

use crate::backends::{AnyBackend, Inner, Kind};
use crate::metrics::{self, Counts};
use crate::observe::Observe;
use crate::sys;
use crate::text;
use crate::wav;

pub const CHUNK: usize = 1_600;
pub const TAIL_S: f32 = 2.0;

#[derive(Clone, Debug)]
pub struct Item {
    pub id: String,
    pub category: String,
    pub file: PathBuf,
    pub text: String,
    pub speech: Vec<(f64, f64)>,
}

pub fn load_refs(repo: &Path, assets: &Path, split: &str, lang: &str) -> Result<Vec<Item>, String> {
    // `v1.1-<name>` splits are addendum sets (benchmark-v1.1 4), never V1 fixtures.
    let p = match split.strip_prefix("v1.1-") {
        Some(rest) => repo.join("tests/captions/references/v1.1").join(rest),
        None => repo.join("tests/captions/references/v1").join(split),
    }
    .join(format!("{lang}.json"));
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?)
            .map_err(|e| e.to_string())?;
    let items = v["items"].as_array().ok_or("no items")?;
    Ok(items
        .iter()
        .map(|i| Item {
            id: i["id"].as_str().unwrap_or("").to_owned(),
            category: i["category"].as_str().unwrap_or("").to_owned(),
            file: assets.join(i["file"].as_str().unwrap_or("")),
            text: i["text"].as_str().unwrap_or("").to_owned(),
            speech: i["speech"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|p| (p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0)))
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect())
}

#[derive(Clone)]
pub struct Backend {
    pub runtime_dir: PathBuf,
    pub model_dir: PathBuf,
    pub int8: bool,
    pub threads: i32,
    pub vad_model: PathBuf,
    pub vad_threshold: f32,
    /// Pass 2: backend family, endpoint rules (online), stream-start shaping, segment path.
    pub kind: Kind,
    pub rules: Option<(f32, f32, f32)>,
    pub shape: ShapeConfig,
    pub seg: SegConfig,
    pub model_language: String,
    pub itn: bool,
    /// `--vad none`: the gate skips digital silence only.
    pub vad_off: bool,
    /// `--speech-only`: segment path keeps text only from segments tagged Speech.
    pub speech_only: bool,
    pub min_chars: usize,
    /// Generic online backend: per-stream options (`language=es`).
    pub stream_options: Vec<(String, String)>,
    /// Offline backend: explicit model type (`nemo_transducer`), empty = auto.
    pub model_type: String,
    /// `--cpu-config FILE`: ONNX Runtime options for the recogniser and the VAD.
    pub cpu_config: Option<PathBuf>,
    /// `--pack ID`: the app's own pack, files and set-up (`any::load`), under this assets root.
    pub pack: Option<(PathBuf, &'static Pack)>,
}

pub type BenchEngine = Engine<Shaped<AnyBackend>>;

#[derive(Clone, Copy, Debug)]
pub struct Opts {
    pub pipeline: Pipeline,
    pub max_batch: usize,
    pub agc: bool,
}

/// `preroll_ms` / `hangover_ms` override the gate defaults (candidate tuning, recorded in the report).
pub fn pipeline(name: &str, preroll_ms: Option<usize>, hangover_ms: Option<usize>) -> Pipeline {
    if name == "raw" {
        return Pipeline::Raw;
    }
    let mut g = GateConfig::DEFAULT;
    if let Some(p) = preroll_ms {
        g.preroll_samples = p * 16;
    }
    if let Some(h) = hangover_ms {
        g.hangover_samples = h * 16;
    }
    Pipeline::Gated(g)
}

pub fn pipeline_name(p: Pipeline) -> &'static str {
    match p {
        Pipeline::Raw => "raw",
        Pipeline::Gated(_) => "gated",
    }
}

pub fn make_engine(b: &Backend, o: Opts) -> Result<BenchEngine, String> {
    let rt_dir = b.runtime_dir.clone();
    let vad = VadConfig {
        model: b.vad_model.clone(),
        threshold: b.vad_threshold,
        min_silence: 0.25,
        min_speech: 0.1,
        cpu_config: b.cpu_config.clone(),
    };
    let cfg = EngineConfig {
        pipeline: o.pipeline,
        max_batch: o.max_batch,
        agc: o.agc,
        idle_unload: Duration::from_secs(3_600),
        ..EngineConfig::default()
    };
    let shape = b.shape;
    let always_speech = b.vad_off;
    if let Some((root, pack)) = b.pack.clone() {
        return Ok(Engine::new(
            any::config(pack),
            Box::new(move || {
                let inner = Inner::Pack(any::load(&root, pack)?);
                Ok(Shaped::new(AnyBackend { inner, always_speech }, shape))
            }),
        ));
    }
    let loader: Box<dyn FnMut() -> Result<Shaped<AnyBackend>, cyex_captions::BackendError>> = match b.kind {
        Kind::Sherpa => {
            let mut m = ModelConfig::from_dir(&b.model_dir, b.int8).map_err(|e| e.to_string())?;
            m.threads = b.threads;
            m.cpu_config = b.cpu_config.clone();
            if let Some((r1, r2, r3)) = b.rules {
                m.rule1_silence = r1;
                m.rule2_silence = r2;
                m.rule3_length = r3;
            }
            Box::new(move || {
                let rt = Runtime::load(&rt_dir)?;
                let s = SherpaBackend::new(rt, &m, Some(vad.clone()))?;
                Ok(Shaped::new(AnyBackend { inner: Inner::Sherpa(s), always_speech }, shape))
            })
        }
        Kind::Offline => {
            let mut m = OfflineModel::from_dir(&b.model_dir, b.int8, &b.model_language).map_err(|e| e.to_string())?;
            m.threads = b.threads;
            m.itn = b.itn;
            m.speech_events_only = b.speech_only;
            m.min_chars = b.min_chars;
            m.model_type = b.model_type.clone();
            m.cpu_config = b.cpu_config.clone();
            let seg = b.seg;
            Box::new(move || {
                let s = OfflineBackend::new(&rt_dir, &m, Some(vad.clone()), seg)?;
                Ok(Shaped::new(AnyBackend { inner: Inner::Offline(s), always_speech }, shape))
            })
        }
        Kind::Kaldi => {
            let kind = OnlineKind::from_dir(&b.model_dir, b.int8).map_err(|e| e.to_string())?;
            let threads = b.threads;
            let rules = b.rules.unwrap_or((2.4, 0.8, 20.0));
            let options = b.stream_options.clone();
            Box::new(move || {
                let s = OnlineBackend::new(&rt_dir, &kind, threads, rules, &options, Some(vad.clone()))?;
                Ok(Shaped::new(AnyBackend { inner: Inner::Kaldi(s), always_speech }, shape))
            })
        }
    };
    Ok(Engine::new(cfg, loader))
}
/// What happened to one fixture in one stream.
#[derive(Clone, Debug, Default)]
pub struct Trace {
    /// (audio time s, wall s of the step, kind is final, text)
    pub events: Vec<(f64, f64, bool, String)>,
    pub audio_s: f64,
    /// Segment path: decoded segments per event label so far (kept, dropped).
    pub events_by_label: Option<String>,
}

impl Trace {
    pub fn hyp(&self) -> String {
        self.events
            .iter()
            .filter(|e| e.2)
            .map(|e| e.3.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Any output chars (partials included).
    pub fn output_chars(&self) -> usize {
        self.events
            .iter()
            .map(|e| text::normalize(&e.3).chars().count())
            .sum()
    }

    pub fn nonempty_finals(&self) -> usize {
        self.events
            .iter()
            .filter(|e| e.2 && !text::normalize(&e.3).is_empty())
            .count()
    }
}

pub fn tokens(s: &str, cer: bool) -> Vec<String> {
    let n = text::normalize(s);
    if cer { text::chars(&n) } else { text::words(&n) }
}

/// First event that shows a meaningful part of the reference (4.3 L02).
pub fn first_meaningful(t: &Trace, reference: &str, cer: bool, from: f64) -> Option<f64> {
    let r = text::normalize(reference);
    let rw = text::words(&r);
    let rc: Vec<char> = r.chars().filter(|c| !c.is_whitespace()).take(10).collect();
    t.events.iter().filter(|e| e.0 >= from).find_map(|e| {
        let h = text::normalize(&e.3);
        let ok = if cer {
            let hc: Vec<char> = h.chars().filter(|c| !c.is_whitespace()).collect();
            hc.windows(2).any(|w| rc.windows(2).any(|x| x == w))
        } else {
            text::words(&h).iter().any(|w| rw.iter().take(5).any(|x| x == w))
        };
        ok.then_some(e.0 + e.1)
    })
}

/// Final that carries the last reference word (4.3 L03).
pub fn final_with_last(t: &Trace, reference: &str, cer: bool) -> Option<f64> {
    let r = tokens(reference, cer);
    let last = r.last()?;
    t.events
        .iter()
        .find(|e| e.2 && tokens(&e.3, cer).iter().rev().take(3).any(|x| x == last))
        .map(|e| e.0 + e.1)
}

/// Runs one fixture as one stream on an existing engine.
pub fn run_one(e: &mut BenchEngine, sid: SessionId, samples: &[f32]) -> Result<Trace, String> {
    e.add_session(sid, Generation(0)).map_err(|x| x.to_string())?;
    let mut t = Trace::default();
    let tail = vec![0.0f32; (TAIL_S * 16_000.0) as usize];
    let all: Vec<&[f32]> = samples.chunks(CHUNK).chain(tail.chunks(CHUNK)).collect();
    let mut pos = 0usize;
    let n = all.len();
    for (i, c) in all.into_iter().enumerate() {
        e.push(sid, Generation(0), pos as f64 / 16_000.0, c)
            .map_err(|x| x.to_string())?;
        pos += c.len();
        if i + 1 == n {
            e.finish(sid).map_err(|x| x.to_string())?;
        }
        let t0 = Instant::now();
        let ev = e.step(Instant::now());
        let wall = t0.elapsed().as_secs_f64();
        for x in ev {
            t.events
                .push((pos as f64 / 16_000.0, wall, x.kind == CueKind::Final, x.text));
        }
    }
    t.audio_s = pos as f64 / 16_000.0;
    t.events_by_label = e.backend().and_then(|b| b.inner().event_counts());
    e.remove_session(sid);
    Ok(t)
}

#[derive(Clone, Debug, Default)]
pub struct FileResult {
    pub id: String,
    pub category: String,
    pub reference: String,
    pub hyp: String,
    pub words: Counts,
    pub chars: Counts,
    pub missing_begin: bool,
    pub missing_end: bool,
    pub loops: usize,
    pub dups: usize,
    pub halluc: usize,
    pub first_partial: Option<f64>,
    /// The reference has speech bounds (latency is measurable).
    pub timed: bool,
    pub finalise: Option<f64>,
    pub partial_gaps: Vec<f64>,
    pub unstable: usize,
    pub partials: usize,
    pub output_chars: usize,
    pub false_captions: usize,
    pub audio_s: f64,
}

pub fn score(item: &Item, t: &Trace, cer: bool) -> FileResult {
    let hyp = t.hyp();
    let rw = tokens(&item.text, false);
    let hw = tokens(&hyp, false);
    let (wc, ops) = metrics::align(&rw, &hw);
    let (cc, _) = metrics::align(&tokens(&item.text, true), &tokens(&hyp, true));
    let primary = if cer { tokens(&item.text, true) } else { rw.clone() };
    let hp = if cer { tokens(&hyp, true) } else { hw.clone() };
    let onset = item.speech.first().map(|s| s.0);
    let offset = item.speech.last().map(|s| s.1);
    let fp = onset.and_then(|on| first_meaningful(t, &item.text, cer, on).map(|x| x - on));
    let fin = offset.and_then(|off| final_with_last(t, &item.text, cer).map(|x| x - off));
    // Partial cadence and stability.
    let partials: Vec<&(f64, f64, bool, String)> = t.events.iter().filter(|e| !e.2).collect();
    let gaps = partials.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let mut unstable = 0;
    for w in partials.windows(2) {
        let a = text::words(&text::normalize(&w[0].3));
        let b = text::words(&text::normalize(&w[1].3));
        let keep = a.len().saturating_sub(2);
        if b.len() < keep || a[..keep] != b[..keep] {
            unstable += 1;
        }
    }
    FileResult {
        id: item.id.clone(),
        category: item.category.clone(),
        reference: item.text.clone(),
        hyp: hyp.clone(),
        words: wc,
        chars: cc,
        missing_begin: !primary.is_empty() && metrics::missing_beginning(&primary, &hp),
        missing_end: !primary.is_empty() && metrics::missing_ending(&primary, &hp),
        loops: metrics::repeat_loops(&rw, &hw),
        dups: metrics::duplicates(&rw, &hw),
        halluc: metrics::hallucinated_runs(&ops),
        first_partial: fp,
        timed: onset.is_some(),
        finalise: fin,
        partial_gaps: gaps,
        unstable,
        partials: partials.len(),
        output_chars: t.output_chars(),
        false_captions: if item.text.is_empty() {
            t.nonempty_finals()
        } else {
            0
        },
        audio_s: t.audio_s,
    }
}

/// Quality run of every item, one stream each.
pub fn quality(
    b: &Backend,
    o: Opts,
    items: &[Item],
    cer: bool,
    log: &mut dyn FnMut(&str),
) -> Result<(Vec<FileResult>, Vec<String>, Value), String> {
    let mut e = make_engine(b, o)?;
    let m0 = sys::mem();
    let t0 = Instant::now();
    let c0 = sys::cpu_seconds();
    let mut out = Vec::new();
    let mut hyps = Vec::new();
    let mut audio = 0.0;
    for (i, it) in items.iter().enumerate() {
        let s = wav::read_mono16k(&it.file)?;
        let t = run_one(&mut e, SessionId(i as u64 + 1), &s)?;
        audio += t.audio_s;
        let r = score(it, &t, cer);
        hyps.push(r.hyp.clone());
        if i % 25 == 0 {
            log(&format!("  {} {}/{}", it.category, i + 1, items.len()));
        }
        out.push(r);
    }
    let cpu = sys::cpu_seconds() - c0;
    let wall = t0.elapsed().as_secs_f64();
    let m1 = sys::mem();
    let seg_events = e.backend().and_then(|b| b.inner().event_counts());
    let seg_work = e.backend().and_then(|b| b.inner().segment_work());
    e.unload_now();
    Ok((
        out,
        hyps,
        json!({ "audio_s": audio, "cpu_s": cpu, "wall_s": wall, "cpu_per_audio_s": cpu / audio.max(1e-9), "private_mib_before": m0.private as f64 / sys::MIB, "private_mib_after_run": m1.private as f64 / sys::MIB, "working_set_mib_after_run": m1.working_set as f64 / sys::MIB, "segment_events": seg_events, "segment_work": seg_work.map(|w| json!({ "decode_calls": w.0, "audio_s_decoded": w.1 })) }),
    ))
}

#[derive(Clone, Debug)]
pub struct MultiResult {
    pub streams: usize,
    pub arrival: &'static str,
    pub batch: usize,
    pub source: String,
    pub audio_s_total: f64,
    pub audio_s_longest: f64,
    pub cpu_s: f64,
    pub wall_s: f64,
    pub cpu_per_audio_s: f64,
    pub machine_cpu_pct: f64,
    pub rtf: f64,
    pub private_before_mib: f64,
    pub private_loaded_mib: f64,
    pub private_peak_mib: f64,
    pub ws_peak_mib: f64,
    pub incremental_private_mib: f64,
    pub retained_private_mib: f64,
    pub threads_loaded: u32,
    pub load_s: f64,
    pub decode_calls: u64,
    pub decoded_streams: u64,
    pub dropped_samples: u64,
    pub first_partials: Vec<f64>,
    /// file id -> hypothesis
    pub hyps: Vec<(String, String)>,
    /// Pass 2 (benchmark-v1.1): run in its own worker process; private bytes of that
    /// process before it read anything; total machine CPU load sampled before the run;
    /// segment path work (decode calls, audio seconds decoded incl. re-decodes).
    pub isolated: bool,
    pub process_base_mib: f64,
    pub machine_load_pct: Option<f64>,
    pub seg_work: Option<(u64, f64)>,
}

struct Lane<'a> {
    files: Vec<&'a Item>,
    audio: Vec<Vec<f32>>,
    file: usize,
    pos: usize,
    tail_left: usize,
    start_tick: usize,
    trace: Trace,
    fed: usize,
    done: bool,
}

#[allow(clippy::too_many_arguments)]
/// N independent streams over `items` (stream k gets items with index ≡ k mod N).
pub fn multi(
    b: &Backend,
    o: Opts,
    items: &[Item],
    n: usize,
    arrival: &'static str,
    warm: &[f32],
    cer: bool,
    seen: &mut Observe,
) -> Result<MultiResult, String> {
    // Fixture audio is loaded first so it is not counted as engine memory.
    let mut lanes: Vec<Lane> = (0..n)
        .map(|k| {
            let files: Vec<&Item> = items
                .iter()
                .enumerate()
                .filter(|(i, _)| i % n == k)
                .map(|(_, x)| x)
                .collect();
            Lane {
                files,
                audio: Vec::new(),
                file: 0,
                pos: 0,
                tail_left: 0,
                start_tick: if arrival == "async" { k * 37 / 10 } else { 0 },
                trace: Trace::default(),
                fed: 0,
                done: false,
            }
        })
        .collect();
    for l in lanes.iter_mut() {
        l.audio = l
            .files
            .iter()
            .map(|f| wav::read_mono16k(&f.file))
            .collect::<Result<_, _>>()?;
        l.tail_left = (TAIL_S * 16_000.0) as usize;
    }
    let m0 = sys::mem();
    seen.ws_before = m0.working_set;
    let mut e = make_engine(b, o)?;
    let tl = Instant::now();
    // Warm-up on one session (not measured).
    e.add_session(SessionId(999_999), Generation(0))
        .map_err(|x| x.to_string())?;
    let load_s = tl.elapsed().as_secs_f64();
    let m_loaded = sys::mem();
    let threads_loaded = sys::threads();
    for c in warm.chunks(CHUNK) {
        e.push(SessionId(999_999), Generation(0), 0.0, c)
            .map_err(|x| x.to_string())?;
        e.step(Instant::now());
    }
    e.remove_session(SessionId(999_999));
    for k in 0..n {
        e.add_session(SessionId(k as u64 + 1), Generation(0))
            .map_err(|x| x.to_string())?;
    }
    let stats0 = e.stats;
    let c0 = sys::cpu_seconds();
    let t0 = Instant::now();
    let mut peak_private = sys::mem().private;
    let mut first_partials = Vec::new();
    let mut hyps = Vec::new();
    let mut tick = 0usize;
    let zeros = vec![0.0f32; CHUNK];
    while lanes.iter().any(|l| !l.done) {
        let mut finishing = Vec::new();
        for (k, l) in lanes.iter_mut().enumerate() {
            if l.done || tick < l.start_tick {
                continue;
            }
            let sid = SessionId(k as u64 + 1);
            let a = &l.audio[l.file];
            let chunk: &[f32] = if l.pos < a.len() {
                let c = &a[l.pos..(l.pos + CHUNK).min(a.len())];
                l.pos += c.len();
                c
            } else {
                let take = l.tail_left.min(CHUNK);
                l.tail_left -= take;
                &zeros[..take]
            };
            e.push(sid, Generation(0), l.fed as f64 / 16_000.0, chunk)
                .map_err(|x| x.to_string())?;
            l.fed += chunk.len();
            if l.pos >= a.len() && l.tail_left == 0 {
                e.finish(sid).map_err(|x| x.to_string())?;
                finishing.push(k);
            }
        }
        let ts = Instant::now();
        let ev = e.step(Instant::now());
        let wall = ts.elapsed().as_secs_f64();
        for x in ev {
            let l = &mut lanes[x.session.0 as usize - 1];
            let local = l.pos as f64 / 16_000.0
                + if l.pos >= l.audio[l.file].len() {
                    (TAIL_S * 16_000.0 - l.tail_left as f32) as f64 / 16_000.0
                } else {
                    0.0
                };
            l.trace
                .events
                .push((local, wall, x.kind == CueKind::Final, x.text));
        }
        for k in finishing {
            let l = &mut lanes[k];
            let it = l.files[l.file];
            if let Some(on) = it.speech.first().map(|s| s.0)
                && let Some(fp) = first_meaningful(&l.trace, &it.text, cer, on)
            {
                first_partials.push(fp - on);
            }
            seen.fixture(&it.id, &l.trace.events);
            hyps.push((it.id.clone(), l.trace.hyp()));
            l.trace = Trace::default();
            l.file += 1;
            l.pos = 0;
            l.tail_left = (TAIL_S * 16_000.0) as usize;
            if l.file == l.files.len() {
                l.done = true;
            }
        }
        if tick.is_multiple_of(50) {
            peak_private = peak_private.max(sys::mem().private);
        }
        tick += 1;
    }
    let cpu = sys::cpu_seconds() - c0;
    let wall = t0.elapsed().as_secs_f64();
    let m_peak = sys::mem();
    seen.ws_peak = m_peak.peak_working_set;
    seen.score(items, &hyps, cer);
    peak_private = peak_private.max(m_peak.private);
    let audio_total: f64 = lanes.iter().map(|l| l.fed as f64 / 16_000.0).sum();
    let longest = lanes
        .iter()
        .map(|l| l.fed as f64 / 16_000.0 + l.start_tick as f64 * 0.1)
        .fold(0.0, f64::max);
    let st = e.stats;
    let seg_work = e.backend().and_then(|b| b.inner().segment_work());
    let mut dropped = 0;
    for k in 0..n {
        if let Some((_, d)) = e.backlog(SessionId(k as u64 + 1)) {
            dropped += d;
        }
    }
    e.unload_now();
    drop(e);
    if seen.trim {
        seen.trim_s = Some(sys::trim_heaps());
    }
    std::thread::sleep(Duration::from_secs(2));
    let m_after = sys::mem();
    seen.after(b, o, m0)?;
    let cores = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(1) as f64;
    let cpa = cpu / audio_total.max(1e-9);
    let mib = |x: u64| x as f64 / sys::MIB;
    Ok(MultiResult {
        streams: n,
        arrival,
        batch: o.max_batch,
        source: items.first().map(|i| i.category.clone()).unwrap_or_default(),
        audio_s_total: audio_total,
        audio_s_longest: longest,
        cpu_s: cpu,
        wall_s: wall,
        cpu_per_audio_s: cpa,
        machine_cpu_pct: cpa * n as f64 / cores * 100.0,
        rtf: wall / longest.max(1e-9),
        private_before_mib: mib(m0.private),
        private_loaded_mib: mib(m_loaded.private),
        private_peak_mib: mib(peak_private),
        ws_peak_mib: mib(m_peak.peak_working_set),
        incremental_private_mib: mib(peak_private.saturating_sub(m0.private)),
        retained_private_mib: (m_after.private as f64 - m0.private as f64) / sys::MIB,
        threads_loaded,
        load_s,
        decode_calls: st.decode_calls - stats0.decode_calls,
        decoded_streams: st.decoded_streams - stats0.decoded_streams,
        dropped_samples: dropped,
        first_partials,
        hyps,
        isolated: false,
        process_base_mib: 0.0,
        machine_load_pct: None,
        seg_work,
    })
}
