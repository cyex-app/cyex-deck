//! Captions pass 4 (test N2): feeds WAV files through the real worker exe (wire protocol, packs,
//! AGC, gate, recogniser) and prints what comes back. Optional remix: clean speech over the V1
//! A09 game bed (`synth::game(9, 60 s)`, the frozen bench code) at a chosen SNR, scaled to an
//! overall level. Test tool only: never shipped.
//!
//! ```text
//! cargo run -p cyex-caption-worker --example feed -- --worker <exe> --assets <dir>
//!     --pack en-fastconformer-480 --lang en [--snr 0] [--level -45] [--speed 3] file.wav...
//! ```
//! A `.aac` file (ADTS) goes in as it is, for the worker to decode (Linux). `--streams 6`: that
//! many copies of it at once. `--text`: prints every final
//! as `start<TAB>end<TAB>text` instead.
//! Output: one JSON line per file (finals, partials, final text length, first final s).

#![allow(clippy::print_stdout)]

use std::io::{BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cyex_captions::wire::{self, FromWorker, ToWorker};
use cyex_captions::{CueKind, Generation, SessionId};

#[allow(dead_code)]
#[path = "../../caption-bench/src/synth.rs"]
mod synth;

/// 16 kHz mono PCM16 or float32 WAV, as f32.
fn read_wav(p: &PathBuf) -> Vec<f32> {
    let b = std::fs::read(p).expect("wav");
    let (mut at, mut fmt, mut out) = (12usize, 1u16, Vec::new());
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let len = u32::from_le_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = &b[at + 8..(at + 8 + len).min(b.len())];
        if id == b"fmt " {
            fmt = u16::from_le_bytes([body[0], body[1]]);
        } else if id == b"data" {
            out = if fmt == 3 {
                body.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()
            } else {
                body.as_chunks::<2>().0.iter().map(|c| f32::from(i16::from_le_bytes(*c)) / 32_768.0).collect()
            };
        }
        at += 8 + len + (len & 1);
    }
    out
}

/// ADTS frames of a file, 16 at a time, with the media time of each group.
fn read_adts(p: &PathBuf) -> Vec<(f64, Vec<u8>)> {
    const RATES: [f64; 13] = [96e3, 88.2e3, 64e3, 48e3, 44.1e3, 32e3, 24e3, 22.05e3, 16e3, 12e3, 11.025e3, 8e3, 7.35e3];
    let b = std::fs::read(p).expect("aac");
    let (mut at, mut time, mut out) = (0, 0.0, Vec::<(f64, Vec<u8>)>::new());
    let mut n = 0;
    while at + 7 <= b.len() {
        let size = usize::from(b[at + 3] & 3) << 11 | usize::from(b[at + 4]) << 3 | usize::from(b[at + 5] >> 5);
        let frame = &b[at..(at + size.max(7)).min(b.len())];
        if n % 16 == 0 {
            out.push((time, Vec::new()));
        }
        out.last_mut().unwrap().1.extend_from_slice(frame);
        time += 1024.0 / RATES[usize::from(b[at + 2] >> 2 & 15).min(12)];
        (at, n) = (at + frame.len(), n + 1);
    }
    out
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut worker, mut assets, mut pack, mut lang) = (None, None, String::new(), String::new());
    let (mut snr, mut level, mut speed) = (None::<f32>, None::<f32>, 3.0f32);
    let (mut files, mut text) = (Vec::new(), false);
    let mut streams = 1usize;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--worker" => worker = args.next().map(PathBuf::from),
            "--assets" => assets = args.next().map(PathBuf::from),
            "--pack" => pack = args.next().unwrap_or_default(),
            "--lang" => lang = args.next().unwrap_or_default(),
            "--snr" => snr = args.next().and_then(|v| v.parse().ok()),
            "--level" => level = args.next().and_then(|v| v.parse().ok()),
            "--speed" => speed = args.next().and_then(|v| v.parse().ok()).unwrap_or(3.0),
            "--text" => text = true,
            "--streams" => streams = args.next().and_then(|v| v.parse().ok()).unwrap_or(1),
            _ => files.push(PathBuf::from(a)),
        }
    }
    let mut child = Command::new(worker.expect("--worker"))
        .arg("--assets")
        .arg(assets.expect("--assets"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("worker");
    let mut stdin = BufWriter::new(child.stdin.take().unwrap());
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel::<FromWorker>();
    std::thread::spawn(move || {
        let mut r = BufReader::new(stdout);
        let mut buf = Vec::new();
        while let Ok(true) = wire::read_frame(&mut r, &mut buf) {
            if let Ok(m) = FromWorker::decode(&buf)
                && tx.send(m).is_err()
            {
                break;
            }
        }
    });
    let game = synth::game(9, 60.0);
    let mut buf = Vec::new();
    let mut send = |m: &ToWorker, w: &mut BufWriter<_>| {
        buf.clear();
        m.encode(&mut buf).unwrap();
        w.write_all(&buf).unwrap();
        w.flush().unwrap();
    };
    for (i, f) in files.iter().enumerate() {
        let adts = if f.extension().is_some_and(|e| e == "aac") { read_adts(f) } else { Vec::new() };
        let mut v = if adts.is_empty() { read_wav(f) } else { Vec::new() };
        if let Some(s) = snr {
            v = synth::mix_at_snr(&v, &game, s);
        }
        if let Some(l) = level {
            let r = synth::rms(&v).max(1e-9);
            let g = synth::db(l) / r;
            v.iter_mut().for_each(|x| *x = (*x * g).clamp(-1.0, 1.0));
        }
        // 2 s of the bed's level of silence after: endpoints and the gate's hangover finish.
        v.extend(std::iter::repeat_n(0.0, 32_000));
        let id = SessionId(i as u64 + 1);
        let g = Generation(1);
        send(&ToWorker::Open { session: id, generation: g, pack: pack.clone(), lang: lang.clone(), translate: false }, &mut stdin);
        // Wait for the open (the first one loads the model) so no frame waits behind the load.
        let opened = Instant::now();
        while let Ok(m) = rx.recv_timeout(Duration::from_secs(60)) {
            if matches!(m, FromWorker::Opened { session, .. } if session == id) {
                break;
            }
        }
        let open_s = opened.elapsed().as_secs_f32();
        let t0 = Instant::now();
        let (mut finals, mut partials, mut chars, mut first) = (0, 0, 0, None);
        let mut drain = |deadline: Duration| {
            while let Ok(m) = rx.recv_timeout(deadline) {
                if let FromWorker::Event(e) = m
                    && e.session == id
                {
                    match e.kind {
                        CueKind::Final if !e.text.trim().is_empty() => {
                            if text {
                                println!("{:.2}\t{:.2}\t{}", e.start, e.end, e.text);
                            }
                            finals += 1;
                            chars += e.text.len();
                            first.get_or_insert(e.end);
                        }
                        CueKind::Partial => partials += 1,
                        CueKind::Final => {}
                    }
                }
            }
        };
        // Copies of the stream beside it to load the worker like as many tiles.
        let more: Vec<SessionId> = (1..streams).map(|k| SessionId(1_000 * k as u64 + i as u64)).collect();
        for s in &more {
            send(&ToWorker::Open { session: *s, generation: g, pack: pack.clone(), lang: lang.clone(), translate: false }, &mut stdin);
        }
        for (t, a) in &adts {
            for s in std::iter::once(&id).chain(&more) {
                send(&ToWorker::Aac { session: *s, generation: g, media_time: *t, adts: a.clone() }, &mut stdin);
            }
            drain(Duration::from_secs_f32(0.34 / speed));
        }
        for (n, c) in v.chunks(2_400).enumerate() {
            let pcm: Vec<i16> = c.iter().map(|x| (x * 32_767.0) as i16).collect();
            send(&ToWorker::Audio { session: id, generation: g, media_time: n as f64 * 0.15, samples: pcm }, &mut stdin);
            drain(Duration::from_secs_f32(0.15 / speed));
        }
        drain(Duration::from_millis(1_500));
        for s in std::iter::once(&id).chain(&more) {
            send(&ToWorker::Close { session: *s }, &mut stdin);
        }
        if text {
            continue;
        }
        println!(
            "{{\"file\":{:?},\"secs\":{:.1},\"finals\":{finals},\"partials\":{partials},\"chars\":{chars},\"firstFinal\":{},\"wall\":{:.1},\"open\":{open_s:.2}}}",
            f.file_name().unwrap_or_default(),
            v.len() as f32 / 16_000.0,
            first.map_or("null".into(), |t: f64| format!("{t:.2}")),
            t0.elapsed().as_secs_f32()
        );
    }
    drop(stdin);
    let _ = child.wait();
}
