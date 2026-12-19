//! V116-42 The report file: a short summary of what's inside first, then the system, the
//! recording, the logs' last lines, crash notes, connection health and the settings, all
//! through the redactor. One text file, nothing sent.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::redact::Redactor;

/// Lines kept from the end of each log.
pub const LOG_LINES: usize = 500;
/// Crash notes kept, newest first, and lines of each.
const CRASH_NOTES: usize = 3;
const CRASH_LINES: usize = 120;

/// What a report is made of; gathered by the app or by `--report`.
#[derive(Default)]
pub struct Inputs {
    pub version: String,
    pub made: String,
    pub build: String,
    /// System, graphics, web engine lines.
    pub system: String,
    pub screens: Vec<String>,
    pub recording: bool,
    pub logs: Option<PathBuf>,
    /// The recording's text (both files).
    pub diagnostics: String,
    pub health: Vec<String>,
    /// (partition, value) of every settings file.
    pub settings: Vec<(String, Value)>,
}

/// The report's text.
pub fn assemble(i: &Inputs, r: &Redactor) -> String {
    let logs = i.logs.as_deref().map(log_files).unwrap_or_default();
    let crashes = i.logs.as_deref().map(crash_notes).unwrap_or_default();
    let diag_lines = i.diagnostics.lines().count();
    let settings: Vec<(String, Value)> = i
        .settings
        .iter()
        .filter(|(p, _)| p != "accounts")
        .map(|(p, v)| (p.clone(), r.settings(p, v)))
        .collect();

    let mut out = String::new();
    let _ = writeln!(out, "cyex deck debug report");
    let _ = writeln!(out, "Made {} with cyex deck {} ({})", i.made, i.version, i.build);
    let _ = writeln!(out);
    let _ = writeln!(out, "What's inside");
    let _ = writeln!(out, "- System, graphics, web engine and screens");
    let _ = writeln!(
        out,
        "- Recorded diagnostics: {} (recording is {})",
        if diag_lines == 0 { "none".to_owned() } else { format!("{diag_lines} lines") },
        if i.recording { "on" } else { "off" }
    );
    if logs.is_empty() {
        let _ = writeln!(out, "- Logs: none");
    }
    for (name, lines) in &logs {
        let _ = writeln!(out, "- {name}: last {} lines", lines.len());
    }
    let _ = writeln!(out, "- Crash notes: {}", crashes.len());
    let _ = writeln!(out, "- Connection health: {} links", i.health.len());
    let _ = writeln!(out, "- Settings: {} files, without accounts and lists", settings.len());
    let _ = writeln!(
        out,
        "Left out: sign-ins, tokens, cookies, client ids, emails, IP addresses, your user folder, chat text and full web addresses. Names show as codes like #a1b2c3 that only match inside this report."
    );

    section(&mut out, "System");
    let _ = writeln!(out, "{}", r.text(i.system.trim_end()));
    for s in &i.screens {
        let _ = writeln!(out, "screen: {}", r.text(s));
    }

    section(&mut out, "Recorded diagnostics");
    if diag_lines == 0 {
        let _ = writeln!(out, "(nothing recorded: turn on Settings › About › Debug report › Record diagnostics)");
    } else {
        let _ = writeln!(out, "{}", r.text(i.diagnostics.trim_end()));
    }

    for (name, lines) in &logs {
        section(&mut out, &format!("Log {name}"));
        let _ = writeln!(out, "{}", r.text(&lines.join("\n")));
    }

    section(&mut out, "Crash notes");
    if crashes.is_empty() {
        let _ = writeln!(out, "(none)");
    }
    for (name, text) in &crashes {
        let _ = writeln!(out, "--- {name}");
        let _ = writeln!(out, "{}", r.text(text.trim_end()));
    }

    section(&mut out, "Connection health (last hour)");
    if i.health.is_empty() {
        let _ = writeln!(out, "(no reconnects)");
    }
    for h in &i.health {
        let _ = writeln!(out, "{}", r.text(h));
    }

    section(&mut out, "Settings");
    for (p, v) in &settings {
        let _ = writeln!(out, "{p}: {}", serde_json::to_string(v).unwrap_or_default());
    }
    out
}

fn section(out: &mut String, title: &str) {
    let _ = writeln!(out, "\n== {title} ==");
}

/// Every `*.log` in the logs folder with its last `LOG_LINES` lines (from `.old` too).
fn log_files(dir: &Path) -> Vec<(String, Vec<String>)> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".log"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|n| {
            let mut text = fs::read_to_string(dir.join(format!("{n}.old"))).unwrap_or_default();
            text.push_str(&fs::read_to_string(dir.join(&n)).unwrap_or_default());
            (n, last_lines(&text, LOG_LINES))
        })
        .collect()
}

pub fn last_lines(text: &str, n: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|l| (*l).to_owned()).collect()
}

/// The newest crash notes, newest first.
fn crash_notes(dir: &Path) -> Vec<(String, String)> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("crash-") && n.ends_with(".txt"))
        .collect();
    names.sort();
    names
        .into_iter()
        .rev()
        .take(CRASH_NOTES)
        .map(|n| {
            let text = fs::read_to_string(dir.join(&n)).unwrap_or_default();
            let lines: Vec<&str> = text.lines().take(CRASH_LINES).collect();
            (n, lines.join("\n"))
        })
        .collect()
}

/// The saved settings files in `<config>\settings`, accounts left out.
pub fn settings_files(config: &Path) -> Vec<(String, Value)> {
    let dir = config.join("settings");
    cyex_settings::Partition::ALL
        .iter()
        .filter(|p| p.key() != "accounts")
        .filter_map(|p| {
            let text = fs::read_to_string(dir.join(p.file_name())).ok()?;
            Some((p.key().to_owned(), serde_json::from_str(&text).ok()?))
        })
        .collect()
}

/// `cyex-deck-report-2026-12-19-153012.txt` in `dir`.
pub fn file_name(stamp: &str) -> String {
    format!("cyex-deck-report-{stamp}.txt")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn summary_first_then_sections_without_secrets() {
        let dir = std::env::temp_dir().join(format!("cyex-report-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let long: String = (0..700).map(|i| format!("line {i} login=streamerlogin\n")).collect();
        fs::write(dir.join("player.log"), long).unwrap();
        fs::write(dir.join("crash-2026-12-19-120000.txt"), "Message: oauth:abcdefghijklmnopqrstuvwxyz0123\n").unwrap();
        let i = Inputs {
            version: "0.1.15".into(),
            made: "2026/12/19 15:30".into(),
            build: "release".into(),
            system: "system: Windows 11\ngpu: Test GPU, driver 32.0.15.6094".into(),
            screens: vec!["2560x1440 at 150 %".into()],
            recording: true,
            logs: Some(dir.clone()),
            diagnostics: "{\"k\":\"usage\",\"cpu\":1.2}\n{\"k\":\"net\",\"host\":\"twitch-gql\",\"status\":502}\n".into(),
            health: vec!["IRC streamerlogin: 2 reconnects".into()],
            settings: vec![
                ("general".into(), json!({"chatFontSize": 15, "recentSearches": ["mychannel"]})),
                ("accounts".into(), json!({"list": [{"login": "streamerlogin"}]})),
            ],
        };
        let r = Redactor::new(["streamerlogin".to_owned()]);
        let out = assemble(&i, &r);
        let summary = out.find("What's inside").unwrap();
        assert!(summary < out.find("== System ==").unwrap());
        assert!(out.contains("- Recorded diagnostics: 2 lines (recording is on)"));
        assert!(out.contains("- player.log: last 500 lines"));
        assert!(out.contains("line 699 login=#"));
        assert!(!out.contains("line 199 "), "only the last 500");
        assert!(out.contains("- Crash notes: 1"));
        assert!(out.contains("Settings: 1 files"));
        assert!(out.contains("gpu: Test GPU, driver 32.0.15.6094"));
        for gone in ["streamerlogin", "mychannel", "abcdefghijklmnopqrstuvwxyz0123"] {
            assert!(!out.contains(gone), "{gone} left in");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
