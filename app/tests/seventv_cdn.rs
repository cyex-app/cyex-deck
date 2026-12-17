//! V116-16 The 7TV picture host has one door per side: `crates/emotes/src/seventv/cdn.rs`
//! (Rust) and `ui/src/lib/sevenTvCdn.ts` (UI). T3: no other source names a picture host;
//! T9: the page's policy lists exactly the hosts it did before (images already allow `https:`).

use std::path::{Path, PathBuf};

const HOSTS: &[&str] = &["cdn.7tv.app", "cdn\\.7tv\\.app", "cdn.lilb.dev", "cdn\\.lilb\\.dev", "wsrv.nl", "weserv.nl"];

/// The two mappers, plus sources that name 7TV's CDN for another job, with the reason.
const ALLOWED: &[(&str, &str)] = &[
    ("crates/emotes/src/seventv/cdn.rs", "the Rust mapper"),
    ("ui/src/lib/sevenTvCdn.ts", "the UI mapper"),
    ("crates/chat/src/tokenize/embed.rs", "link cards: picture hosts allowed for links people post"),
    ("crates/emotes/src/fuzz_tests.rs", "tests only"),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_owned()
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if !matches!(name.as_str(), "node_modules" | "tests" | "fixtures" | "target") {
                walk(&p, out);
            }
        } else if name.ends_with(".rs") || name.ends_with(".svelte") || (name.ends_with(".ts") && !name.ends_with(".test.ts")) {
            out.push(p);
        }
    }
}

/// T3
#[test]
fn v116_16_only_the_mappers_name_a_picture_host() {
    let root = root();
    let mut files = Vec::new();
    walk(&root.join("app/src"), &mut files);
    walk(&root.join("ui/src"), &mut files);
    for c in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
        walk(&c.path().join("src"), &mut files);
    }
    assert!(files.len() > 200, "walked {} files", files.len());
    let mut found = Vec::new();
    for f in files {
        let rel = f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if ALLOWED.iter().any(|(a, _)| *a == rel) {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        // Rust unit tests sit at the end of a file, after `#[cfg(test)]`.
        let code = if rel.ends_with(".rs") { text.split("#[cfg(test)]").next().unwrap_or("") } else { &text };
        for (i, line) in code.lines().enumerate() {
            if HOSTS.iter().any(|h| line.contains(h)) {
                found.push(format!("{rel}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "a 7TV picture host outside the mappers:\n{}", found.join("\n"));
    for (a, _) in ALLOWED {
        assert!(root.join(a).exists(), "allow-list names a missing file: {a}");
    }
}

fn directive(csp: &str, name: &str) -> Vec<String> {
    let d = csp.split(';').map(str::trim).find(|d| d.split_whitespace().next() == Some(name)).unwrap();
    d.split_whitespace().skip(1).map(str::to_owned).collect()
}

/// T9 Exactly these sources: a picture host needs no new entry (`img-src` has `https:`), and
/// nothing fetches pictures with `fetch`, so `connect-src` stays without them.
#[test]
fn v116_16_the_policy_lists_exactly_the_expected_sources() {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let csp = conf["app"]["security"]["csp"].as_str().unwrap();
    // Linux: WebKitGTK serves the custom schemes as `<scheme>://localhost`, next to WebView2's `http://<scheme>.localhost`.
    assert_eq!(
        directive(csp, "img-src"),
        ["'self'", "data:", "blob:", "https:", "http://cyexhls.localhost", "cyexhls://localhost", "http://cyexpic.localhost", "cyexpic://localhost"]
    );
    assert_eq!(directive(csp, "media-src"), ["'self'", "blob:", "https:"]);
    assert_eq!(
        directive(csp, "connect-src"),
        ["'self'", "ipc:", "http://ipc.localhost", "ipc://localhost", "http://cyexhls.localhost", "cyexhls://localhost", "https://*.ttvnw.net"]
    );
    assert!(!csp.contains("lilb") && !csp.contains("7tv") && !csp.contains("wsrv"));
}
