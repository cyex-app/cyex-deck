//! V116-42 The recording in a report: a summary over every line (streamed, the files can be
//! 50 MB) and only the newest lines in full, so the report stays small enough to read.

use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::Value;

/// Newest lines shown in full, and their most bytes together.
pub const TAIL_LINES: usize = 1500;
pub const TAIL_BYTES: usize = 512 * 1024;
/// A segment load this slow counts as a slow one in a stall.
const SLOW_LOAD_MS: f64 = 2000.0;

/// The recording as the report shows it.
#[derive(Default)]
pub struct Recording {
    pub total: usize,
    pub tail: Vec<String>,
    sum: Summary,
}

#[derive(Default)]
struct Summary {
    first: Option<String>,
    last: Option<String>,
    stalls: usize,
    stall_ms: f64,
    stall_max: f64,
    stalls_slow: usize,
    ui_tasks: u64,
    ui_longest: f64,
    cpu: Vec<f64>,
    mem: Vec<f64>,
    net: BTreeMap<String, usize>,
    version: String,
    limits: BTreeMap<String, usize>,
    player_errors: BTreeMap<String, usize>,
    quality: usize,
    sound: usize,
    devices: usize,
    panics: usize,
}

impl Recording {
    /// Both files (`.old` first), line by line.
    pub fn read(path: &Path) -> Self {
        let files = [super::rolling::old(path), path.to_path_buf()];
        let lines = files.into_iter().filter_map(|p| File::open(p).ok()).flat_map(|f| BufReader::new(f).lines().map_while(Result::ok));
        Self::from_lines(lines)
    }

    pub fn from_lines(lines: impl IntoIterator<Item = String>) -> Self {
        let mut r = Self::default();
        let mut tail: VecDeque<String> = VecDeque::new();
        let mut bytes = 0;
        for l in lines {
            if l.trim().is_empty() {
                continue;
            }
            r.total += 1;
            r.sum.add(&l);
            bytes += l.len() + 1;
            tail.push_back(l);
            while tail.len() > TAIL_LINES || (bytes > TAIL_BYTES && tail.len() > 1) {
                bytes -= tail.pop_front().map_or(0, |l| l.len() + 1);
            }
        }
        r.tail = tail.into();
        r
    }

    pub fn left_out(&self) -> usize {
        self.total - self.tail.len()
    }

    /// The summary's lines (no names in them: counts, times and host categories only).
    pub fn summary(&self) -> Vec<String> {
        let s = &self.sum;
        let mut out = Vec::new();
        if self.total == 0 {
            return out;
        }
        out.push(format!("Recorded: {} to {} UTC", s.first.as_deref().unwrap_or("?"), s.last.as_deref().unwrap_or("?")));
        out.push(if s.stalls == 0 {
            "Stalls: none".into()
        } else {
            format!(
                "Stalls: {}, {:.1} s in all, longest {:.1} s, {} with a segment load over 2 s",
                s.stalls,
                s.stall_ms / 1000.0,
                s.stall_max / 1000.0,
                s.stalls_slow
            )
        });
        out.push(format!("UI long tasks: {}, longest {} ms", s.ui_tasks, s.ui_longest.round()));
        if s.cpu.is_empty() {
            out.push("CPU and memory: no samples".into());
        } else {
            let avg = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
            let max = |v: &[f64]| v.iter().copied().fold(f64::MIN, f64::max);
            let min = |v: &[f64]| v.iter().copied().fold(f64::MAX, f64::min);
            out.push(format!("CPU (% of the machine): avg {:.1}, max {:.1} ({} samples)", avg(&s.cpu), max(&s.cpu), s.cpu.len()));
            if !s.mem.is_empty() {
                out.push(format!("Memory (MB): min {:.0}, avg {:.0}, max {:.0}", min(&s.mem), avg(&s.mem), max(&s.mem)));
            }
        }
        out.push(format!("Failed requests: {}", counts(&s.net)));
        if !s.limits.is_empty() {
            out.push(format!("Twitch API 429 by recorded version: {}", counts(&s.limits)));
        }
        out.push(format!("Player errors: {}", counts(&s.player_errors)));
        out.push(format!("Quality switches: {}", s.quality));
        out.push(format!("Sound changes: {} mute/unmute, {} output device changes", s.sound, s.devices));
        out.push(format!("Crashes (panics): {}", s.panics));
        out
    }
}

fn counts(m: &BTreeMap<String, usize>) -> String {
    if m.is_empty() {
        return "none".into();
    }
    m.iter().map(|(k, n)| format!("{k} ×{n}")).collect::<Vec<_>>().join(", ")
}

/// Only word characters, dashes and dots: host categories and hls.js detail names.
fn tag(v: &Value) -> String {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Null => "?".into(),
        other => other.to_string(),
    };
    s.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')).take(32).collect()
}

impl Summary {
    fn add(&mut self, line: &str) {
        let Ok(Value::Object(m)) = serde_json::from_str::<Value>(line) else { return };
        if let Some(t) = m.get("t").and_then(Value::as_str) {
            let t: String = t.chars().take(19).collect();
            self.first.get_or_insert_with(|| t.clone());
            self.last = Some(t);
        }
        let num = |k: &str| m.get(k).and_then(Value::as_f64);
        match m.get("k").and_then(Value::as_str).unwrap_or("") {
            "on" => self.version = m.get("version").map(tag).unwrap_or_default(),
            "stall" => {
                let text = m.get("line").and_then(Value::as_str).unwrap_or("");
                self.stalls += 1;
                let ms = field(text, "ms").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
                self.stall_ms += ms;
                self.stall_max = self.stall_max.max(ms);
                // frags=sn:ttfb/load,sn:ttfb/load
                let slow = field(text, "frags").is_some_and(|f| {
                    f.split(',').any(|x| x.rsplit('/').next().and_then(|l| l.parse::<f64>().ok()).is_some_and(|l| l > SLOW_LOAD_MS))
                });
                if slow {
                    self.stalls_slow += 1;
                }
            }
            "ui" => {
                self.ui_tasks += num("longTasks").unwrap_or(0.0) as u64;
                self.ui_longest = self.ui_longest.max(num("longestMs").unwrap_or(0.0));
            }
            "usage" => {
                if let Some(c) = num("cpu") {
                    self.cpu.push(c);
                }
                if let Some(mb) = num("memMB") {
                    self.mem.push(mb);
                }
            }
            "net" => {
                let mut key = format!("{} {}", tag(m.get("host").unwrap_or(&Value::Null)), tag(m.get("status").unwrap_or(&Value::Null)));
                if key == "twitch-api 429" {
                    let version = if self.version.is_empty() { "unknown" } else { self.version.as_str() };
                    let reason = m.get("kind").map(tag).unwrap_or_else(|| "unclassified".into());
                    *self.limits.entry(format!("{version} {reason}")).or_default() += 1;
                }
                // V117-03 A Helix 429: bucket or cap.
                if let Some(kind) = m.get("kind") {
                    key = format!("{key} {}", tag(kind));
                }
                *self.net.entry(key).or_default() += 1;
            }
            "player-error" | "media-error" => {
                let what = m.get("details").or_else(|| m.get("code")).unwrap_or(&Value::Null);
                *self.player_errors.entry(tag(what)).or_default() += 1;
            }
            "quality" => self.quality += 1,
            "sound" => self.sound += 1,
            "audio-devices" => self.devices += 1,
            "panic" => self.panics += 1,
            _ => {}
        }
    }
}

/// `value` of ` name=value` in a stall line.
fn field<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.split_whitespace().find_map(|w| w.strip_prefix(name).and_then(|r| r.strip_prefix('=')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_counts_and_tail() {
        let lines: Vec<String> = [
            r#"{"t":"2026/12/19 10:00:00.000","k":"on"}"#,
            r#"{"t":"2026/12/19 10:00:10.000","k":"usage","cpu":1.0,"memMB":300}"#,
            r#"{"t":"2026/12/19 10:00:20.000","k":"usage","cpu":3.0,"memMB":500}"#,
            r#"{"t":"2026/12/19 10:01:00.000","k":"stall","line":"stall login=#abc123 ms=800 buf=0.1 frags=1:50/300,2:60/2500 pl=adv"}"#,
            r#"{"t":"2026/12/19 10:02:00.000","k":"stall","line":"stall login=#abc123 ms=1200 frags=3:50/300"}"#,
            r#"{"t":"2026/12/19 10:03:00.000","k":"ui","longTasks":3,"longestMs":240}"#,
            r#"{"t":"2026/12/19 10:04:00.000","k":"net","host":"twitch-gql","status":502,"ms":800}"#,
            r#"{"t":"2026/12/19 10:04:01.000","k":"net","host":"twitch-gql","status":502,"ms":800}"#,
            r#"{"t":"2026/12/19 10:04:02.000","k":"net","host":"twitch-api","status":429,"ms":90,"kind":"bucket","msg":"Too many requests"}"#,
            r#"{"t":"2026/12/19 10:05:00.000","k":"quality","to":"720p60","auto":true}"#,
            r#"{"t":"2026/12/19 10:06:00.000","k":"panic","place":"x"}"#,
        ]
        .map(str::to_owned)
        .to_vec();
        let r = Recording::from_lines(lines);
        let s = r.summary().join("\n");
        assert!(s.contains("Recorded: 2026/12/19 10:00:00 to 2026/12/19 10:06:00 UTC"), "{s}");
        assert!(s.contains("Stalls: 2, 2.0 s in all, longest 1.2 s, 1 with a segment load over 2 s"), "{s}");
        assert!(s.contains("UI long tasks: 3, longest 240 ms"), "{s}");
        assert!(s.contains("CPU (% of the machine): avg 2.0, max 3.0 (2 samples)"), "{s}");
        assert!(s.contains("Memory (MB): min 300, avg 400, max 500"), "{s}");
        assert!(s.contains("Failed requests: twitch-api 429 bucket ×1, twitch-gql 502 ×2"), "{s}");
        assert!(s.contains("Quality switches: 1"));
        assert!(s.contains("Crashes (panics): 1"));
        assert_eq!(r.left_out(), 0);
    }

    #[test]
    fn mixed_version_rate_limits() {
        let r = Recording::from_lines([
            r#"{"k":"net","host":"twitch-api","status":429}"#,
            r#"{"k":"on","version":"0.1.16"}"#,
            r#"{"k":"net","host":"twitch-api","status":429,"kind":"cap"}"#,
            r#"{"k":"net","host":"other","status":429}"#,
        ].into_iter().map(str::to_owned));
        assert!(r.summary().join(" ").contains("0.1.16 cap ×1, unknown unclassified ×1"));
    }

    #[test]
    fn tail_is_capped() {
        let r = Recording::from_lines((0..5000).map(|i| format!(r#"{{"t":"2026/12/19 10:00:00.000","k":"usage","cpu":{i}}}"#)));
        assert_eq!(r.total, 5000);
        assert_eq!(r.tail.len(), TAIL_LINES);
        assert_eq!(r.left_out(), 3500);
        assert!(r.tail.last().unwrap().contains("4999"));
        let big = Recording::from_lines((0..2000).map(|i| format!("{i} {}", "x".repeat(1000))));
        assert!(big.tail.iter().map(|l| l.len() + 1).sum::<usize>() <= TAIL_BYTES);
    }
}
