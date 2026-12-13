//! V115-ST15 The stats never leave this PC: the crate may only depend on what can't reach
//! the network, and its code names no network or logging call.

const ALLOWED: [&str; 6] = ["cyex-core", "cyex-settings", "serde", "serde_json", "time", "ts-rs"];

#[test]
fn dependencies_are_only_from_the_allow_list() {
    let manifest = include_str!("../Cargo.toml");
    let mut in_deps = false;
    let mut found = Vec::new();
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_deps = line.contains("dependencies");
            continue;
        }
        if in_deps && let Some((name, _)) = line.split_once(['=', '.']) {
            let name = name.trim();
            if !name.is_empty() && !name.starts_with('#') {
                found.push(name.to_owned());
            }
        }
    }
    assert!(!found.is_empty());
    for d in &found {
        assert!(ALLOWED.contains(&d.as_str()), "stats may not depend on {d}");
    }
}

#[test]
fn no_network_or_logging_in_the_code() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![dir];
    let mut files = 0;
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.file_name().is_some_and(|n| n == "guard_tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            files += 1;
            for bad in ["reqwest", "cyex_twitch", "cyex_auth", "TcpStream", "UdpSocket", "println!", "eprintln!", "dbg!"] {
                assert!(!text.contains(bad), "{} uses {bad}", path.display());
            }
        }
    }
    assert!(files > 10);
}
