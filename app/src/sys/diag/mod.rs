//! L158 `cyex-deck --diagnose` (or `CYEX_DIAG=1`) on Linux: prints what playback and start-up
//! depend on (versions, session, GPU, the decoders GStreamer would pick, FUSE and user
//! namespaces, the switches the app set) and exits, so a report comes with facts. Also the
//! start log (`logs/start.log`): one line per start and every reason a start failed. Windows:
//! nothing (`asked` is false).

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{asked, first_load_done, log_start, run, single_instance, start_failed, watch_first_load};
/// V116-42 The `--diagnose` text for the debug report.
#[cfg(not(windows))]
pub use imp::{logs_dir, note, text, webkit_version};

/// V119-02 Prints the version and ends, before anything is opened: the updater starts a
/// downloaded AppImage with it before that replaces the working one.
#[cfg(any(not(windows), test))]
pub const VERSION_FLAG: &str = "--version";

/// V119-02 Whether `args` (without the program's name) ask for the version and nothing else.
#[cfg(any(not(windows), test))]
fn wants_version(args: &[String]) -> bool {
    matches!(args, [a] if a == VERSION_FLAG)
}

/// V119-02 Linux: asked for with `--version`. Windows, which has no console here: never.
pub fn version_asked() -> bool {
    #[cfg(windows)]
    {
        false
    }
    #[cfg(not(windows))]
    {
        wants_version(&std::env::args().skip(1).collect::<Vec<_>>())
    }
}

/// The elements video needs, in the order the report lists them; `true` when a missing one
/// breaks playback.
#[cfg(any(not(windows), test))]
pub const NEEDED: &[(&str, bool)] = &[
    ("appsrc", true),
    ("appsink", true),
    ("h264parse", true),
    ("qtdemux", true),
    ("tsdemux", false),
    ("aacparse", true),
    ("avdec_aac", false),
    ("faad", false),
    ("fdkaacdec", false),
    ("pulsesink", false),
    ("pipewiresink", false),
    ("alsasink", false),
    ("autoaudiosink", true),
    ("glimagesink", false),
];

/// H.264 decoders the report checks (the GPU ones from `media::GPU_DECODERS` too).
#[cfg(any(not(windows), test))]
pub const H264: &[&str] = &["avdec_h264", "openh264dec", "vah264dec", "vaapih264dec", "nvh264dec", "vulkanh264dec", "v4l2h264dec"];
/// AAC decoders, any one is enough.
#[cfg(any(not(windows), test))]
pub const AAC: &[&str] = &["avdec_aac", "faad", "fdkaacdec"];

/// How this copy was installed, from `$APPIMAGE` and the executable's path.
#[cfg(any(not(windows), test))]
pub fn install_kind(appimage: Option<&str>, exe: &str) -> &'static str {
    if appimage.is_some_and(|a| !a.trim().is_empty()) {
        "AppImage"
    } else if exe.starts_with("/nix/store/") {
        "Nix"
    } else if exe.starts_with("/usr/bin/") || exe.starts_with("/usr/lib/") {
        "package (.deb/.rpm)"
    } else {
        "other"
    }
}

/// One element's line: `name: rank N` or `name: missing` (`!` marks a missing one video needs).
#[cfg(any(not(windows), test))]
pub fn element_line(name: &str, rank: Option<u32>, needed: bool) -> String {
    match rank {
        Some(r) => format!("  {name}: rank {r}"),
        None if needed => format!("  {name}: MISSING (video needs it)"),
        None => format!("  {name}: missing"),
    }
}

/// What playback lacks, in plain words, from the elements found (`name`, rank). Empty when
/// nothing is missing.
#[cfg(any(not(windows), test))]
pub fn playback_gaps(found: &[(&str, Option<u32>)]) -> Vec<String> {
    let has = |n: &str| found.iter().any(|(name, r)| *name == n && r.is_some());
    let mut gaps = Vec::new();
    if !H264.iter().any(|d| has(d)) {
        gaps.push("no H.264 decoder: install gstreamer1.0-libav (Fedora: gstreamer1-libav or gstreamer1-plugin-openh264)".to_owned());
    }
    if !AAC.iter().any(|d| has(d)) {
        gaps.push("no AAC decoder: install gstreamer1.0-libav".to_owned());
    }
    for (name, needed) in NEEDED {
        if *needed && !has(name) {
            gaps.push(format!("{name} is missing: install gstreamer1.0-plugins-base, -good and -bad"));
        }
    }
    gaps
}

/// The start log's line for one start.
#[cfg(any(not(windows), test))]
pub fn start_line(version: &str, kind: &str, session: &str, webkit: (u32, u32), pid: u32) -> String {
    format!("start {version} ({kind}) pid {pid}, session {session}, WebKitGTK {}.{}", webkit.0, webkit.1)
}

/// L162 The start log's line once the main page loaded, per process.
#[cfg(any(not(windows), test))]
pub fn loaded_line(pid: u32) -> String {
    format!("main page loaded (pid {pid})")
}

/// L162 The start log's line when the main page didn't load in time.
#[cfg(any(not(windows), test))]
pub fn not_loaded_line(pid: u32) -> String {
    format!("pid {pid}: main page still not loaded 30 s after start: WebKit's web process didn't start or hangs. Run `cyex-deck --diagnose`.")
}

/// L162 Whether the start log says process `pid` never showed its window: the 30 s note came
/// and no load after it. A second start then would only wake a copy that can't show anything.
#[cfg(any(not(windows), test))]
pub fn never_loaded(log: &str, pid: u32) -> bool {
    let late = format!("pid {pid}: main page still not loaded");
    let ok = loaded_line(pid);
    let mut stuck = false;
    for l in log.lines() {
        if l.contains(&late) {
            stuck = true;
        } else if l.ends_with(&ok) {
            stuck = false;
        }
    }
    stuck
}

/// The text of a failed start: one line, what to run next.
#[cfg(any(not(windows), test))]
pub fn failure_line(what: &str) -> String {
    let what = what.trim().trim_end_matches(['.', '!']).replace('\n', " ");
    format!("cyex deck didn't start: {what}. Run `cyex-deck --diagnose` and send its output with logs/start.log.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v119_02_only_the_flag_alone_asks_for_the_version() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(wants_version(&args(&["--version"])));
        for other in [&[][..], &["--diagnose"], &["--version", "x"], &["x", "--version"], &["--versions"]] {
            assert!(!wants_version(&args(other)), "{other:?}");
        }
    }

    #[test]
    fn kinds() {
        assert_eq!(install_kind(Some("/home/u/a.AppImage"), "/tmp/.mount_x/usr/bin/cyex-deck"), "AppImage");
        assert_eq!(install_kind(Some(" "), "/usr/bin/cyex-deck"), "package (.deb/.rpm)");
        assert_eq!(install_kind(None, "/nix/store/abc-cyex-deck/bin/cyex-deck"), "Nix");
        assert_eq!(install_kind(None, "/home/u/src/target/release/cyex-deck"), "other");
    }

    #[test]
    fn element_lines() {
        assert_eq!(element_line("avdec_h264", Some(256), true), "  avdec_h264: rank 256");
        assert_eq!(element_line("appsink", None, true), "  appsink: MISSING (video needs it)");
        assert_eq!(element_line("faad", None, false), "  faad: missing");
    }

    #[test]
    fn gaps_name_the_package() {
        let all: Vec<(&str, Option<u32>)> = NEEDED.iter().map(|(n, _)| (*n, Some(256))).chain([("avdec_h264", Some(256))]).collect();
        assert!(playback_gaps(&all).is_empty());
        // No libav: no H.264 and (without faad or fdk) no AAC.
        let no_libav: Vec<(&str, Option<u32>)> = all.iter().filter(|(n, _)| !n.starts_with("avdec") && *n != "faad" && *n != "fdkaacdec").copied().collect();
        let g = playback_gaps(&no_libav);
        assert_eq!(g.len(), 2);
        assert!(g[0].starts_with("no H.264 decoder") && g[0].contains("gstreamer1.0-libav"));
        assert!(g[1].starts_with("no AAC decoder"));
        // openh264 alone is enough for H.264.
        let mut open: Vec<(&str, Option<u32>)> = no_libav.clone();
        open.push(("openh264dec", Some(64)));
        assert!(!playback_gaps(&open).iter().any(|g| g.contains("H.264")));
        // A missing base element.
        let no_appsink: Vec<(&str, Option<u32>)> = all.iter().map(|(n, r)| (*n, if *n == "appsink" { None } else { *r })).collect();
        assert_eq!(playback_gaps(&no_appsink), ["appsink is missing: install gstreamer1.0-plugins-base, -good and -bad"]);
    }

    #[test]
    fn l162_never_loaded_reads_the_start_log() {
        let log = [
            "2026/12/17 08:00:00 UTC start 0.1.15 (AppImage) pid 41, session x11 (X-Cinnamon), WebKitGTK 2.52",
            &format!("2026/12/17 08:00:01 UTC {}", loaded_line(41)),
            "2026/12/17 09:00:00 UTC start 0.1.15 (AppImage) pid 42, session x11 (X-Cinnamon), WebKitGTK 2.52",
            &format!("2026/12/17 09:00:30 UTC {}", not_loaded_line(42)),
        ]
        .join("\n");
        assert!(!never_loaded(&log, 41));
        assert!(never_loaded(&log, 42));
        // Loaded late after the note: fine. Pid 4 isn't pid 42.
        assert!(!never_loaded(&format!("{log}\n2026/12/17 09:01:00 UTC {}", loaded_line(42)), 42));
        assert!(!never_loaded(&log, 4));
        assert!(!never_loaded("", 42));
    }

    #[test]
    fn lines() {
        assert_eq!(
            start_line("0.1.14", "AppImage", "x11 (X-Cinnamon)", (2, 52), 42),
            "start 0.1.14 (AppImage) pid 42, session x11 (X-Cinnamon), WebKitGTK 2.52"
        );
        assert_eq!(
            failure_line("Failed to initialize gtk backend!\n"),
            "cyex deck didn't start: Failed to initialize gtk backend. Run `cyex-deck --diagnose` and send its output with logs/start.log."
        );
    }
}
