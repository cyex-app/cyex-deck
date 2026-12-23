//! Pass 6: speech in, English out, through the real worker exe, paced like a live stream. Every
//! lane runs twice, once as it is and once in English, so the difference in arrival is what the
//! translation costs. Test tool only: never shipped.
//!
//! ```text
//! cargo run --release -p cyex-caption-worker --example english -- --worker <exe> --assets <dir>
//!     --pack es-fastconformer-1424 --lang es [--lanes 6] [--print 12] file.wav...
//! ```

#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::io::{BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cyex_captions::wire::{self, FromWorker, ToWorker, Translation};
use cyex_captions::{CaptionEvent, CueKind, Generation, SessionId};

/// Added to a lane's session id for its twin in English.
const ENGLISH: u64 = 1000;
const FRAME: usize = 2_400;

/// 16 kHz mono PCM16 or float32 WAV.
fn read_wav(p: &PathBuf) -> Vec<i16> {
    let b = std::fs::read(p).expect("wav");
    let (mut at, mut fmt, mut out) = (12usize, 1u16, Vec::new());
    while at + 8 <= b.len() {
        let len = u32::from_le_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = &b[at + 8..(at + 8 + len).min(b.len())];
        match &b[at..at + 4] {
            b"fmt " => fmt = u16::from_le_bytes([body[0], body[1]]),
            b"data" if fmt == 3 => {
                out = body.as_chunks::<4>().0.iter().map(|c| (f32::from_le_bytes(*c) * 32_767.0) as i16).collect();
            }
            b"data" => out = body.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect(),
            _ => {}
        }
        at += 8 + len + (len & 1);
    }
    out
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut worker, mut assets, mut pack, mut lang) = (None, None, String::new(), String::new());
    let (mut lanes, mut print, mut files) = (1usize, 12usize, Vec::new());
    while let Some(a) = args.next() {
        match a.as_str() {
            "--worker" => worker = args.next().map(PathBuf::from),
            "--assets" => assets = args.next().map(PathBuf::from),
            "--pack" => pack = args.next().unwrap_or_default(),
            "--lang" => lang = args.next().unwrap_or_default(),
            "--lanes" => lanes = args.next().and_then(|v| v.parse().ok()).unwrap_or(1),
            "--print" => print = args.next().and_then(|v| v.parse().ok()).unwrap_or(12),
            _ => files.push(PathBuf::from(a)),
        }
    }
    // Each lane: every n-th file, a second of silence between them.
    let audio: Vec<Vec<i16>> = (0..lanes)
        .map(|l| {
            let own = files.iter().skip(l).step_by(lanes);
            own.flat_map(|f| read_wav(f).into_iter().chain(std::iter::repeat_n(0, 16_000))).collect()
        })
        .collect();

    let mut child = Command::new(worker.expect("--worker"))
        .arg("--assets")
        .arg(assets.expect("--assets"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("worker");
    let mut stdin = BufWriter::new(child.stdin.take().unwrap());
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel::<(Instant, FromWorker)>();
    std::thread::spawn(move || {
        let (mut r, mut buf) = (BufReader::new(stdout), Vec::new());
        while let Ok(true) = wire::read_frame(&mut r, &mut buf) {
            let Ok(m) = FromWorker::decode(&buf) else { break };
            if tx.send((Instant::now(), m)).is_err() {
                break;
            }
        }
    });
    let mut buf = Vec::new();
    let mut send = |m: &ToWorker, w: &mut BufWriter<_>| {
        buf.clear();
        m.encode(&mut buf).unwrap();
        w.write_all(&buf).unwrap();
        w.flush().unwrap();
    };
    let asked = Instant::now();
    for l in 1..=lanes as u64 {
        for (id, translate) in [(l, false), (l + ENGLISH, true)] {
            let open = ToWorker::Open { session: SessionId(id), generation: Generation(1), pack: pack.clone(), lang: lang.clone(), translate };
            send(&open, &mut stdin);
        }
    }
    let mut ready = None;
    while ready.is_none() {
        let (at, m) = rx.recv_timeout(Duration::from_secs(60)).expect("ready");
        match m {
            FromWorker::Translation { state: Translation::Ready, .. } => ready = Some(at),
            FromWorker::Translation { state: Translation::Failed, .. } | FromWorker::Opened { result: Err(_), .. } => {
                panic!("{m:?}")
            }
            _ => {}
        }
    }
    println!("ready after {} ms", ready.unwrap().duration_since(asked).as_millis());

    let mut got: Vec<(Instant, bool, CaptionEvent)> = Vec::new();
    let began = Instant::now();
    let frames = audio.iter().map(|a| a.len().div_ceil(FRAME)).max().unwrap_or(0) + 14;
    for n in 0..frames {
        for (l, a) in audio.iter().enumerate() {
            let mut samples = a.get(n * FRAME..).map_or(Vec::new(), |r| r[..FRAME.min(r.len())].to_vec());
            samples.resize(FRAME, 0);
            for id in [l as u64 + 1, l as u64 + 1 + ENGLISH] {
                let m = ToWorker::Audio { session: SessionId(id), generation: Generation(1), media_time: n as f64 * 0.15, samples: samples.clone() };
                send(&m, &mut stdin);
            }
        }
        let next = began + Duration::from_millis(150) * (n as u32 + 1);
        while let Ok((at, m)) = rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
            match m {
                FromWorker::Event(e) => got.push((at, false, e)),
                FromWorker::Translated(e) => got.push((at, true, e)),
                _ => {}
            }
        }
    }
    drop(stdin);
    let _ = child.wait();

    let finals: BTreeMap<(u64, u64), (Instant, &str)> = got
        .iter()
        .filter(|(_, _, e)| e.session.0 < ENGLISH && e.kind == CueKind::Final && !e.text.trim().is_empty())
        .map(|(at, _, e)| ((e.session.0, e.cue), (*at, e.text.as_str())))
        .collect();
    let (mut waits, mut kept, mut shown, mut unknown) = (Vec::new(), 0, 0, 0);
    for (at, english, e) in got.iter().filter(|(_, _, e)| e.session.0 > ENGLISH && e.kind == CueKind::Final && !e.text.trim().is_empty()) {
        let Some((first, text)) = finals.get(&(e.session.0 - ENGLISH, e.cue)) else {
            unknown += 1;
            continue;
        };
        let ms = at.saturating_duration_since(*first).as_secs_f64() * 1000.0;
        waits.push(ms);
        kept += usize::from(!english);
        if shown < print {
            shown += 1;
            println!("{:>5.0} ms {} {text}\n            {}", ms, if *english { "EN" } else { "--" }, e.text);
        }
    }
    waits.sort_by(f64::total_cmp);
    let q = |p: f64| waits.get(((waits.len() as f64 * p).ceil() as usize).saturating_sub(1)).copied().unwrap_or(f64::NAN);
    let partials = |english: bool| got.iter().filter(|(_, t, e)| e.session.0 > ENGLISH && e.kind == CueKind::Partial && *t == english).count();
    println!(
        "sentences {} (missing {}, unmatched {unknown}), original kept {kept}, extra wait p50 {:.0} p95 {:.0} max {:.0} ms; unfinished lines in English {}, original {}",
        finals.len(),
        finals.len().saturating_sub(waits.len()),
        q(0.5),
        q(0.95),
        q(1.0),
        partials(true),
        partials(false)
    );
}
