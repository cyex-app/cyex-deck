fn main() {
    // V116-10 (from V108-N26) The Discord app ID (public, but kept out of the code like a
    // secret): the environment's DISCORD_CLIENT_ID, else the same line in the repo's .env.
    // Missing or not all digits: nothing is set, and Discord activity is greyed out in this build.
    println!("cargo:rerun-if-env-changed=DISCORD_CLIENT_ID");
    // A missing path would rerun this script on every build. A .env added later needs
    // `cargo clean -p cyex-deck` (or DISCORD_CLIENT_ID in the environment).
    if std::path::Path::new("../.env").exists() {
        println!("cargo:rerun-if-changed=../.env");
    }
    if let Some(id) = discord_client_id() {
        println!("cargo:rustc-env=DISCORD_CLIENT_ID={id}");
    }

    report_vocab();

    // V107-R2 Tauri's manifest (common controls) plus the segment heap.
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("windows-app-manifest.xml"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("tauri build script failed");
}

/// V116-42 Words the debug report may show in settings as they are: every field name and
/// string literal (enum value) in the generated TypeScript bindings. Anything else in a
/// settings string or key is coded. No bindings folder: an empty list (everything coded).
fn report_vocab() {
    let dir = std::path::Path::new("../ui/src/ipc/bindings");
    if dir.exists() {
        println!("cargo:rerun-if-changed=../ui/src/ipc/bindings");
    }
    let mut words = std::collections::BTreeSet::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
        let b = text.as_bytes();
        let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'"' {
                let end = text[i + 1..].find('"').map_or(b.len(), |e| i + 1 + e);
                let lit = &text[i + 1..end];
                if !lit.is_empty() && lit.len() <= 40 && lit.bytes().all(|c| ident(c) || c == b'-') {
                    words.insert(lit.to_owned());
                }
                i = end + 1;
            } else if ident(b[i]) {
                let start = i;
                while i < b.len() && ident(b[i]) {
                    i += 1;
                }
                let j = if i < b.len() && b[i] == b'?' { i + 1 } else { i };
                if j < b.len() && b[j] == b':' && !b[start].is_ascii_digit() {
                    words.insert(text[start..i].to_owned());
                }
            } else {
                i += 1;
            }
        }
    }
    let body: String = words.iter().map(|w| format!("{w:?},")).collect();
    let out = std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("report_vocab.rs");
    std::fs::write(out, format!("&[{body}]")).expect("report vocab");
}

fn discord_client_id() -> Option<String> {
    let from_env = std::env::var("DISCORD_CLIENT_ID").ok();
    let from_file = || {
        let text = std::fs::read_to_string("../.env").ok()?;
        text.lines().find_map(|l| l.trim().strip_prefix("DISCORD_CLIENT_ID=").map(|v| v.trim().trim_matches('"').to_owned()))
    };
    from_env
        .filter(|v| !v.trim().is_empty())
        .or_else(from_file)
        .map(|v| v.trim().to_owned())
        .filter(|v| (15..=21).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit()))
}
