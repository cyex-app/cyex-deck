//! What ending the worker costs (`tests/captions/pass6-memory-plan.md`, LM6): each round starts the
//! worker, opens a session, feeds one WAV as fast as it goes, closes the session, waits 3 s and
//! closes the pipe like the app. Prints the start-to-open and start-to-first-text times and how
//! long the exit took. Test tool only: never shipped.
//!
//! ```text
//! cargo run --release -p cyex-caption-worker --example lifecycle -- <worker exe> <assets> <pack> <wav> [rounds]
//! ```

#![allow(clippy::print_stdout)]

use std::io::{BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use cyex_captions::wire::{self, FromWorker, ToWorker};
use cyex_captions::{Generation, SessionId};

#[allow(dead_code)]
#[path = "../../caption-bench/src/wav.rs"]
mod wav;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [exe, assets, pack, file, rest @ ..] = a.as_slice() else {
        println!("usage: lifecycle <worker exe> <assets> <pack> <wav> [rounds]");
        return;
    };
    let audio = wav::read_mono16k(Path::new(file)).expect("wav");
    let (id, g) = (SessionId(1), Generation(1));
    for _ in 0..rest.first().and_then(|r| r.parse().ok()).unwrap_or(3) {
        let t = Instant::now();
        let mut child = Command::new(exe)
            .args(["--assets", assets])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("worker");
        let mut stdin = child.stdin.take().expect("stdin");
        let mut out = BufReader::new(child.stdout.take().expect("stdout"));
        let mut send = |m: &ToWorker| {
            let mut b = Vec::new();
            m.encode(&mut b).expect("frame");
            stdin.write_all(&b).expect("pipe");
        };
        send(&ToWorker::Open { session: id, generation: g, pack: pack.clone(), lang: String::new(), translate: false });
        let mut buf = Vec::new();
        let mut next = || {
            assert!(wire::read_frame(&mut out, &mut buf).expect("pipe"), "the worker ended");
            FromWorker::decode(&buf).expect("frame")
        };
        while !matches!(next(), FromWorker::Opened { result: Ok(()), .. }) {}
        let open = t.elapsed();
        for (n, c) in audio.chunks(2_400).enumerate() {
            let samples = c.iter().map(|x| (x * 32_767.0) as i16).collect();
            send(&ToWorker::Audio { session: id, generation: g, media_time: n as f64 * 0.15, samples });
        }
        while !matches!(next(), FromWorker::Event(e) if !e.text.trim().is_empty()) {}
        let first = t.elapsed();
        send(&ToWorker::Close { session: id });
        std::thread::sleep(Duration::from_secs(3));
        let t = Instant::now();
        drop(stdin);
        let status = child.wait().expect("exit");
        println!(
            "{pack}: open {:.3} s, first text {:.3} s, exit {:.3} s after the pipe closed, clean {}",
            open.as_secs_f64(),
            first.as_secs_f64(),
            t.elapsed().as_secs_f64(),
            status.success()
        );
    }
}
