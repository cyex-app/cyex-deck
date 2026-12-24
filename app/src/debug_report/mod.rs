//! V116-42 Debug report (Settings › About › Debug report). Off by default. While "Record
//! diagnostics" is on, the app writes its own activity to `logs\diagnostics.jsonl` (50 MB at
//! most, rotated): every 10 s the CPU and memory of its own processes, UI stutters, player
//! and sound events, failed requests (host category and status; for a Twitch API 429 its kind and short message, redacted), panics and window
//! visibility. Off: no sampling, no file, one atomic load where an event would go.
//! "Save report" (or `cyex-deck --report`) writes one text file to Downloads with the
//! system facts, the recording, the logs' last lines and the settings, all redacted.
//! Nothing is sent anywhere; the user chooses whether to send the file.

mod recording;
mod redact;
mod report;
mod rolling;
mod system;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use cyex_settings::Partition;
use cyex_settings::schema::General;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use time::OffsetDateTime;
use ts_rs::TS;

use crate::settings::Settings;

const FILE: &str = "diagnostics.jsonl";
const EVERY: Duration = Duration::from_secs(10);
/// Longest event the page may send (bytes of JSON).
const MAX_EVENT: usize = 2048;
/// Kinds the page may record.
const PAGE_KINDS: &[&str] = &["ui", "player", "quality", "first-frame", "player-error", "media-error", "sound", "audio-devices", "visibility", "net"];

static ON: AtomicBool = AtomicBool::new(false);
/// Bumped on every switch-on, so an old sampler stops even when switched off and on quickly.
static RUN: AtomicU64 = AtomicU64::new(0);

/// At start, after settings: the switch's saved state.
pub fn init(app: &AppHandle) {
    cyex_core::netlog::set_sink(net_failed);
    on_settings(app);
}

/// Settings › General changed: start or stop recording.
pub fn on_settings(app: &AppHandle) {
    let on = app.state::<Settings>().read::<General>(Partition::General).diagnostics;
    set(on);
}

fn set(on: bool) {
    if ON.load(Ordering::Relaxed) == on {
        return;
    }
    if !on {
        record("off", json!({}));
    }
    ON.store(on, Ordering::Relaxed);
    cyex_core::netlog::set_on(on);
    if on {
        record("on", json!({ "version": env!("CARGO_PKG_VERSION"), "build": system::build() }));
        let run = RUN.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = std::thread::Builder::new().name("diagnostics".into()).spawn(move || sample_loop(run));
    }
}

pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

fn path() -> Option<PathBuf> {
    crate::crash::logs_dir().map(|d| d.join(FILE))
}

/// One line in the recording; nothing while it is off.
pub fn record(kind: &str, data: Value) {
    if !is_on() {
        return;
    }
    let Some(path) = path() else { return };
    let mut line = json!({ "t": stamp(OffsetDateTime::now_utc(), true), "k": kind });
    if let (Some(l), Value::Object(d)) = (line.as_object_mut(), data) {
        l.extend(d);
    }
    let _ = rolling::append(&path, &line.to_string(), rolling::CAP);
}

/// `2026/12/19 15:30:12.123` (UTC), or `2026-12-19-153012` for a file name.
fn stamp(t: OffsetDateTime, line: bool) -> String {
    if line {
        format!(
            "{:04}/{:02}/{:02} {:02}:{:02}:{:02}.{:03}",
            t.year(),
            u8::from(t.month()),
            t.day(),
            t.hour(),
            t.minute(),
            t.second(),
            t.millisecond()
        )
    } else {
        format!("{:04}-{:02}-{:02}-{:02}{:02}{:02}", t.year(), u8::from(t.month()), t.day(), t.hour(), t.minute(), t.second())
    }
}

fn net_failed(host: &'static str, status: u16, ms: u64, detail: Option<cyex_core::netlog::Detail>) {
    record("net", net_line(host, status, ms, detail));
}

/// V117-03 A failed request's line: a Helix 429 also says which kind and Twitch's message
/// (the report's text pass redacts it like the rest).
fn net_line(host: &str, status: u16, ms: u64, detail: Option<cyex_core::netlog::Detail>) -> Value {
    let mut v = json!({ "host": host, "status": status, "ms": ms });
    if let (Some(d), Some(m)) = (detail, v.as_object_mut()) {
        if let Some(kind) = d.kind {
            m.insert("kind".into(), kind.into());
        }
        if !d.msg.is_empty() {
            m.insert("msg".into(), d.msg.into());
        }
    }
    v
}

/// Every 10 s while on: CPU (% of the whole machine and of one core) and private memory of
/// the app and its web engine processes. Ends when switched off.
fn sample_loop(run: u64) {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
    let mut last: HashMap<u32, f64> = HashMap::new();
    let mut at = Instant::now();
    let mut held = 0;
    let mut round_no = 0_u32;
    loop {
        std::thread::sleep(EVERY);
        round_no = round_no.wrapping_add(1);
        if !is_on() || RUN.load(Ordering::Relaxed) != run {
            return;
        }
        let pids = crate::sys::usage::own_pids();
        let now = crate::sys::usage::read(&pids);
        let wall = at.elapsed().as_secs_f64().max(0.001);
        at = Instant::now();
        let used: f64 = now.iter().filter_map(|(pid, u)| last.get(pid).map(|was| (u.cpu_s - was).max(0.0))).sum();
        let mem: u64 = now.iter().map(|(_, u)| u.private).sum();
        // V117-26 The largest process alone (on Linux the web process, which grew before a
        // tester's hangs while the sum hid where).
        let top = now.iter().map(|(_, u)| u.private).max().unwrap_or(0);
        // V118-26 The same per process, so a report says which one grows or works (Linux):
        // [role, private MB, shared MB, % of a core].
        let each: Vec<Value> = crate::sys::usage::roles(&pids)
            .into_iter()
            .filter_map(|(pid, role, shared)| {
                let u = now.iter().find(|(p, _)| *p == pid)?.1;
                let cpu = last.get(&pid).map_or(0.0, |was| (u.cpu_s - was).max(0.0));
                Some(json!([role, u.private / 1_048_576, shared / 1_048_576, (cpu / wall * 100.0).round()]))
            })
            .collect();
        let first = last.is_empty();
        if let Some(mb) = jumped(held, mem).filter(|_| !first) {
            record("grew", json!({ "mb": mb, "steps": crate::windows::paint::steps::last() }));
        }
        held = mem;
        last = now.iter().map(|(pid, u)| (*pid, u.cpu_s)).collect();
        if first || now.is_empty() {
            continue;
        }
        let mut sample = json!({
            "cpu": round(used / wall / cores * 100.0),
            "cpuCore": round(used / wall * 100.0),
            "memMB": round(mem as f64 / 1_048_576.0),
            "topMB": round(top as f64 / 1_048_576.0),
            "procs": now.len(),
        });
        // V118-19 Linux only.
        if let Some(files) = crate::sys::usage::most_open_files(&pids) {
            sample["topFiles"] = json!(files);
        }
        // V118-43 Linux only, once a minute: each open file is looked at.
        if round_no.is_multiple_of(6) && let Some(fences) = crate::sys::usage::most_fences(&pids) {
            sample["fences"] = json!(fences);
        }
        if !each.is_empty() {
            sample["each"] = json!(each);
        }
        record("usage", sample);
        // V118-74 Linux only, in the first minute and every 10 min: what the web process's memory is.
        #[cfg(target_os = "linux")]
        if round_no % WEBMEM_EVERY == 6
            && let Some(kinds) = crate::sys::webmem::look(&pids)
        {
            record("webmem", kinds);
        }
    }
}

/// V118-74 Samples (10 s each) between two looks at the web process's memory: it reads all its mappings.
#[cfg(target_os = "linux")]
const WEBMEM_EVERY: u32 = 60;

/// V118-59 Memory that jumps this much between two samples (MB) is recorded with the page's last steps:
/// a tester's page took 280 and 570 MB within 10 s, and nothing said what had been opened.
const JUMP_MB: u64 = 100;

fn jumped(before: u64, now: u64) -> Option<u64> {
    now.checked_sub(before).map(|b| b / 1_048_576).filter(|mb| *mb >= JUMP_MB)
}

fn round(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// The page's events (stutters, player, sound, visibility). Unknown kinds and big ones are dropped.
#[tauri::command]
pub fn debug_record(window: tauri::Window, kind: String, data: Value) {
    if !is_on() || !PAGE_KINDS.contains(&kind.as_str()) || !data.is_object() || data.to_string().len() > MAX_EVENT {
        return;
    }
    let mut data = data;
    if let Some(m) = data.as_object_mut() {
        m.insert("win".into(), Value::String(window.label().chars().take(40).collect()));
    }
    record(&kind, data);
}

/// What the About page shows under the switch.
#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DebugStatus {
    pub on: bool,
    /// Size of the recording now (bytes).
    #[ts(type = "number")]
    pub bytes: u64,
}

#[tauri::command]
pub fn debug_status() -> DebugStatus {
    DebugStatus { on: is_on(), bytes: path().map(|p| rolling::size(&p)).unwrap_or(0) }
}

/// "Save report": the file in Downloads, shown in its folder. Returns its path.
#[tauri::command]
pub async fn debug_save_report(app: AppHandle) -> Result<String, String> {
    let config = crate::paths::config(&app).map_err(|e| e.to_string())?;
    let downloads = app.path().download_dir().ok();
    let screens: Vec<String> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let s = m.size();
            let p = m.position();
            format!("{}x{} at {:.0} %, at {},{}", s.width, s.height, m.scale_factor() * 100.0, p.x, p.y)
        })
        .collect();
    let health = crate::connections::health()
        .into_iter()
        .map(|h| format!("{}: {} reconnects, last error {}", h.label, h.count, if h.last_error.is_empty() { "-" } else { &h.last_error }))
        .collect();
    let path = tauri::async_runtime::spawn_blocking(move || write_report(&config, downloads, screens, health, is_on()))
        .await
        .map_err(|e| e.to_string())??;
    record("report", json!({}));
    let _ = tauri_plugin_opener::reveal_item_in_dir(&path);
    Ok(path.display().to_string())
}

/// Gathers and writes the report; `downloads` None or missing: the logs folder.
/// `recording`: the switch (the app's own state; `--report` reads the saved setting).
fn write_report(config: &Path, downloads: Option<PathBuf>, screens: Vec<String>, health: Vec<String>, recording: bool) -> Result<PathBuf, String> {
    let now = OffsetDateTime::now_utc();
    let logs = crate::crash::logs_dir().map(Path::to_path_buf);
    let mut sys = system::platform();
    match tauri::webview_version() {
        Ok(v) => sys.push_str(&format!("web engine: {} {v}\n", if cfg!(windows) { "WebView2" } else { "WebKitGTK" })),
        Err(_) => sys.push_str("web engine: version not available\n"),
    }
    let inputs = report::Inputs {
        version: env!("CARGO_PKG_VERSION").into(),
        made: format!("{} UTC", &stamp(now, true)[..16]),
        build: system::build(),
        system: sys,
        screens,
        recording,
        diagnostics: path().map(|p| recording::Recording::read(&p)).unwrap_or_default(),
        logs: logs.clone(),
        health,
        settings: report::settings_files(config),
    };
    let r = redact::Redactor::new(names(config));
    let text = report::assemble(&inputs, &r);
    let dir = downloads.filter(|d| d.is_dir()).or(logs).ok_or("No folder to save the report in.")?;
    let file = dir.join(report::file_name(&stamp(now, false)));
    std::fs::write(&file, text).map_err(|e| crate::paths::why(&file, &e))?;
    Ok(file)
}

/// Names the report codes wherever they stand: the accounts' logins and display names, the
/// PC's user and computer name.
fn names(config: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let file = config.join("settings").join(Partition::Accounts.file_name());
    if let Some(v) = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        collect_names(&v, &mut out);
    }
    for var in ["USERNAME", "USER", "COMPUTERNAME", "HOSTNAME"] {
        if let Ok(v) = std::env::var(var) {
            out.push(v);
        }
    }
    out
}

fn collect_names(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                let k = k.to_ascii_lowercase();
                match v {
                    Value::String(s) if k.contains("login") || k.contains("name") => out.push(s.clone()),
                    _ => collect_names(v, out),
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|v| collect_names(v, out)),
        _ => {}
    }
}

/// `cyex-deck --report`: the same file without the app (for when it won't start). Prints
/// the path and returns the exit code.
pub fn cli() -> i32 {
    crate::sys::usage::attach_console();
    let dirs = match cli_dirs() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("cyex deck: {e}");
            return 1;
        }
    };
    crate::crash::install(&dirs.local);
    let downloads = home().map(|h| h.join("Downloads"));
    match write_report(&dirs.config, downloads, Vec::new(), Vec::new(), saved_switch(&dirs.config)) {
        Ok(p) => {
            println!("{}", p.display());
            let _ = tauri_plugin_opener::reveal_item_in_dir(&p);
            0
        }
        Err(e) => {
            eprintln!("cyex deck: report not written: {e}");
            1
        }
    }
}

/// V117-28 The "Record diagnostics" switch as saved, for `--report`: it runs without the app,
/// so the recording state isn't loaded and the report said "recording is off" even when it was on.
fn saved_switch(config: &Path) -> bool {
    let file = config.join("settings").join(Partition::General.file_name());
    std::fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str::<General>(&t).ok())
        .is_some_and(|g| g.diagnostics)
}

pub fn asked() -> bool {
    std::env::args().skip(1).any(|a| a == "--report")
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// The folders the app would use, from the environment (no Tauri).
fn cli_dirs() -> Result<crate::paths::Dirs, String> {
    crate::paths::env_dirs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v118_59_only_a_big_jump_of_memory_is_recorded() {
        let mb = |n: u64| n * 1_048_576;
        assert_eq!(jumped(mb(720), mb(1002)), Some(282));
        assert_eq!(jumped(mb(720), mb(819)), None);
        assert_eq!(jumped(mb(1318), mb(717)), None);
    }

    #[test]
    fn v117_03_a_429_line_has_its_kind_and_a_redacted_message() {
        use cyex_core::netlog::Detail;
        let line = net_line("twitch-api", 429, 90, Some(Detail::new(Some("bucket"), "Too many requests for saraname")));
        assert_eq!(line["kind"], "bucket");
        let text = redact::Redactor::new(["saraname".to_owned()]).text(&line.to_string());
        assert!(text.contains("Too many requests for"), "{text}");
        assert!(!text.contains("saraname"), "{text}");
        // No detail, no extra fields.
        let plain = net_line("twitch-gql", 502, 5, None);
        assert!(plain.get("kind").is_none() && plain.get("msg").is_none());
    }

    #[test]
    fn off_records_nothing() {
        // No logs folder in unit tests: `record` must return before it needs one either way.
        assert!(!is_on());
        record("usage", json!({ "cpu": 1 }));
        assert!(path().is_none_or(|p| !p.exists()));
    }

    #[test]
    fn v117_28_the_cli_report_reads_the_saved_switch() {
        let dir = std::env::temp_dir().join(format!("cyex-report-switch-{}", std::process::id()));
        let settings = dir.join("settings");
        std::fs::create_dir_all(&settings).unwrap();
        let file = settings.join(Partition::General.file_name());
        // Nothing saved: off.
        assert!(!saved_switch(&dir));
        std::fs::write(&file, r#"{"diagnostics":true}"#).unwrap();
        assert!(saved_switch(&dir));
        std::fs::write(&file, r#"{"diagnostics":false}"#).unwrap();
        assert!(!saved_switch(&dir));
        // A broken file: off, no panic.
        std::fs::write(&file, "{not json").unwrap();
        assert!(!saved_switch(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn page_kinds_are_a_short_list() {
        assert!(PAGE_KINDS.contains(&"ui"));
        assert!(!PAGE_KINDS.contains(&"usage"));
    }

    #[test]
    fn stamps() {
        let t = time::macros::datetime!(2026-12-19 15:30:12.123 UTC);
        assert_eq!(stamp(t, true), "2026/12/19 15:30:12.123");
        assert_eq!(stamp(t, false), "2026-12-19-153012");
    }

    #[test]
    fn account_names_are_found() {
        let mut out = Vec::new();
        collect_names(&json!({"list": [{"login": "abc", "displayName": "Abc", "userId": "1"}]}), &mut out);
        out.sort();
        assert_eq!(out, ["Abc", "abc"]);
    }
}
