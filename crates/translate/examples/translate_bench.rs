//! Time and memory of one pack: `translate_bench <spa-eng.pack|fra-eng.pack> [lines]`.
//! Run it with `--release`.

use std::path::Path;
use std::process::{Command, ExitCode};
use std::time::Instant;

use cyex_translate::{Kernel, Limits, Pack, Translator};

const SPANISH: &str = "Si llegamos al castillo antes de que termine la ronda, podemos esperar junto al \
    puente y proteger a nuestros amigos mientras buscan la última llave.";
const FRENCH: &str = "Si nous arrivons au château avant la fin du tour, nous pouvons attendre près du \
    pont et protéger nos amis pendant leur recherche de clés.";

/// The resident memory of this process in MB, asked from outside to stay in safe code.
fn resident() -> f64 {
    if cfg!(windows) {
        let ask = format!("(Get-Process -Id {}).WorkingSet64", std::process::id());
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ask])
            .output();
        let bytes = out
            .ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok());
        return bytes.unwrap_or(f64::NAN) / 1e6;
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|l| l.strip_prefix("VmRSS:"));
    let kb = line.and_then(|l| l.split_whitespace().next()?.parse::<f64>().ok());
    kb.unwrap_or(f64::NAN) * 1024.0 / 1e6
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("translate_bench <pack> [lines]");
        return ExitCode::FAILURE;
    };
    let lines = args.next().and_then(|n| n.parse().ok()).unwrap_or(100).max(1);
    let text = if path.contains("fra-eng") { FRENCH } else { SPANISH };
    println!("kernel {:?}, {:.1} MB before", Kernel::best(), resident());

    let start = Instant::now();
    let pack = match Pack::open(Path::new(&path)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let mut translator = Translator::new(pack);
    println!("load {:.1} ms", start.elapsed().as_secs_f64() * 1e3);
    println!("{:.1} MB after load", resident());

    let mut times = Vec::with_capacity(lines);
    for i in 0..lines {
        let start = Instant::now();
        match translator.translate(text, &Limits::default()) {
            Ok(out) if i == 0 => println!("{out}"),
            Ok(_) => {}
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        }
        times.push(start.elapsed().as_secs_f64() * 1e3);
    }
    println!("{:.1} MB after {lines} lines", resident());
    println!("first line {:.2} ms", times[0]);
    times.sort_by(f64::total_cmp);
    println!(
        "25 words: median {:.2} ms, 95 % {:.2} ms",
        times[lines / 2],
        times[(lines * 95 / 100).min(lines - 1)]
    );
    ExitCode::SUCCESS
}
