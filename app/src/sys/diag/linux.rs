//! The Linux side of `diag` (L158); the pure rules are in `mod.rs`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::{
    H264, NEEDED, element_line, failure_line, install_kind, loaded_line, never_loaded, not_loaded_line, playback_gaps, start_line,
};
use crate::sys::media;

/// The main page finished loading once: start-up worked; later panics get crash notes only.
static LOADED: AtomicBool = AtomicBool::new(false);
const LOG_CAP: u64 = 128 * 1024;
/// L158 How long the first page may take before the start log says it never came.
const FIRST_LOAD: Duration = Duration::from_secs(30);
/// The single-instance plugin's D-Bus name (the identifier plus `.SingleInstance`).
const INSTANCE_NAME: &str = "app.cyex.deck.SingleInstance";

/// `--diagnose` on the command line, or `CYEX_DIAG` set to anything but empty or `0`.
pub fn asked() -> bool {
    std::env::args().skip(1).any(|a| a == "--diagnose") || std::env::var("CYEX_DIAG").is_ok_and(|v| !matches!(v.trim(), "" | "0"))
}

/// `<local data>/logs`, worked out without Tauri (the same folders `paths` picks), so a start
/// that fails before any window still leaves its line.
pub fn logs_dir() -> Option<PathBuf> {
    let var = std::env::var_os;
    let bases = crate::paths::Bases::linux(
        var("XDG_CONFIG_HOME").as_deref(),
        var("XDG_DATA_HOME").as_deref(),
        var("XDG_CACHE_HOME").as_deref(),
        var("HOME").as_deref(),
    )
    .ok()?;
    let dirs = crate::paths::choose(var(crate::paths::DATA_DIR_VAR).as_deref(), &bases, crate::platform::Os::Linux).ok()?;
    Some(crate::crash::dir(&dirs.local))
}

/// One line to stderr and `logs/start.log` (the old half moves to `start.old.log`).
pub fn note(line: &str) {
    eprintln!("{line}");
    let Some(dir) = logs_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("start.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LOG_CAP) {
        let _ = std::fs::rename(&path, dir.join("start.old.log"));
    }
    let t = time::OffsetDateTime::now_utc();
    let stamp = format!(
        "{:04}/{:02}/{:02} {:02}:{:02}:{:02} UTC",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    );
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        use std::io::Write;
        let _ = writeln!(f, "{stamp} {line}");
    }
}

pub fn webkit_version() -> (u32, u32, u32) {
    unsafe extern "C" {
        fn webkit_get_major_version() -> std::ffi::c_uint;
        fn webkit_get_minor_version() -> std::ffi::c_uint;
        fn webkit_get_micro_version() -> std::ffi::c_uint;
    }
    // SAFETY: plain getters of the WebKitGTK library the app links; no arguments.
    unsafe { (webkit_get_major_version(), webkit_get_minor_version(), webkit_get_micro_version()) }
}

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_default()
}

fn session() -> String {
    let kind = std::env::var("XDG_SESSION_TYPE").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| {
        if crate::sys::workarea::on_wayland() { "wayland?".into() } else { "x11?".into() }
    });
    match std::env::var("XDG_CURRENT_DESKTOP") {
        Ok(d) if !d.is_empty() => format!("{kind} ({d})"),
        _ => kind,
    }
}

fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
}

/// L158 The start log's line for this start, and a panic hook that, until the main page has
/// loaded once, writes why the start failed and shows it in a box (release builds abort on a
/// panic; from a desktop launcher nothing would be seen). Top of `main`, one thread.
pub fn log_start() {
    let w = webkit_version();
    let kind = install_kind(std::env::var("APPIMAGE").ok().as_deref(), &exe());
    note(&start_line(env!("CARGO_PKG_VERSION"), kind, &session(), (w.0, w.1), std::process::id()));
    if let Some(line) = crate::sys::render::after_hang_line() {
        note(line);
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !LOADED.load(Ordering::Relaxed) {
            let what = info
                .payload()
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "a crash".into());
            let place = info.location().map(|l| format!(" ({}:{})", l.file(), l.line())).unwrap_or_default();
            show(&format!("{what}{place}"));
        }
        previous(info);
    }));
}

fn show(what: &str) {
    let line = failure_line(what);
    note(&line);
    crate::sys::fatal::show("cyex deck", &line);
}

/// L158 A start that can't go on (the app couldn't be built): the reason to stderr, the start
/// log and a box.
pub fn start_failed(what: &str) {
    show(what);
}

/// L158 Whether another cyex deck already holds the single-instance name: that one shows its
/// window and this start ends at once (tauri-plugin-single-instance exits with 0 and says
/// nothing). Says so first. At most 2 s on the session bus.
///
/// L162 Returns whether to add the single-instance plugin: not without a session bus (the
/// plugin unwraps its bus builder in setup: no bus address at all ends the start in a panic); copies
/// may run side by side, which beats not starting. A box also comes when the running copy is
/// another kind (package vs AppImage vs Nix) or never showed its window (its start log says
/// so): this start would only wake a copy that can't show anything.
pub fn single_instance() -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let Ok(conn) = zbus::blocking::Connection::session() else {
            let _ = tx.send(None);
            return;
        };
        let owned = (|| {
            let proxy = zbus::blocking::fdo::DBusProxy::new(&conn).ok()?;
            let name = zbus::names::BusName::try_from(INSTANCE_NAME).ok()?;
            proxy.name_has_owner(name).ok()
        })();
        let _ = tx.send(Some(owned.unwrap_or(false)));
    });
    let running = match rx.recv_timeout(Duration::from_secs(2)) {
        Ok(Some(r)) => r,
        Ok(None) => {
            note("no D-Bus session bus: started without the one-copy check (tray and sign-in keyring may not work either)");
            return false;
        }
        // A bus that doesn't answer in 2 s: the plugin may still work; leave it on.
        Err(_) => false,
    };
    if running {
        let others = other_pids();
        let pids = if others.is_empty() { String::new() } else { format!(" (pid {})", others.join(", ")) };
        note(&format!("cyex deck is already running{pids}: showing that window. Quit it first to start this copy."));
        let mine = install_kind(std::env::var("APPIMAGE").ok().as_deref(), &exe());
        let log = logs_dir().and_then(|d| std::fs::read_to_string(d.join("start.log")).ok()).unwrap_or_default();
        let stuck: Vec<&String> = others.iter().filter(|p| p.parse().is_ok_and(|pid| never_loaded(&log, pid))).collect();
        let theirs: Vec<&str> = others.iter().map(|p| kind_of(p)).collect();
        if !stuck.is_empty() {
            let list = stuck.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ");
            let text = format!(
                "cyex deck is already running, but its window never opened, so this start can't show anything. End it (in a terminal: kill {list}), then start cyex deck again. If it happens again, run cyex-deck --diagnose."
            );
            note(&format!("pid {list} never showed its window: told the user to end it"));
            crate::sys::fatal::show("cyex deck", &text);
        } else if theirs.iter().any(|k| *k != mine) {
            // Another kind of copy (the .deb's while starting the AppImage, say): this one would
            // seem to do nothing, so it says so in a box too.
            let text = format!(
                "Another cyex deck is already running ({}), so this {mine} copy won't open. Quit the other one first (tray icon or its window), then start this one again.",
                theirs.join(", ")
            );
            crate::sys::fatal::show("cyex deck", &text);
        }
    }
    true
}

/// The install kind of process `pid` (its `APPIMAGE` and executable).
fn kind_of(pid: &str) -> &'static str {
    let environ = std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
    let appimage = environ
        .split(|b| *b == 0)
        .find_map(|kv| kv.strip_prefix(b"APPIMAGE="))
        .map(|v| String::from_utf8_lossy(v).into_owned());
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).map(|p| p.display().to_string()).unwrap_or_default();
    install_kind(appimage.as_deref(), &exe)
}

/// L158 Nobody saw the main page load within `FIRST_LOAD`: the start log says so (the web
/// process didn't start, or hangs). Call after the app is built.
pub fn watch_first_load() {
    std::thread::spawn(|| {
        std::thread::sleep(FIRST_LOAD);
        if !LOADED.load(Ordering::Relaxed) {
            note(&not_loaded_line(std::process::id()));
        }
    });
}

/// The main page loaded (first time only does anything).
pub fn first_load_done() {
    if !LOADED.swap(true, Ordering::Relaxed) {
        note(&loaded_line(std::process::id()));
    }
}

/// Other processes named cyex-deck.
fn other_pids() -> Vec<String> {
    let me = std::process::id().to_string();
    std::fs::read_dir("/proc")
        .map(|d| {
            d.flatten()
                .filter_map(|e| {
                    let pid = e.file_name().to_string_lossy().into_owned();
                    (pid.bytes().all(|b| b.is_ascii_digit()) && pid != me).then_some(pid)
                })
                .filter(|pid| std::fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|c| c.trim() == "cyex-deck"))
                .collect()
        })
        .unwrap_or_default()
}

fn os_release() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|v| v.trim_matches('"').to_owned()))
        })
        .unwrap_or_else(|| "unknown".into())
}

fn glibc() -> String {
    // SAFETY: returns a static C string.
    unsafe { std::ffi::CStr::from_ptr(libc::gnu_get_libc_version()) }.to_string_lossy().into_owned()
}

fn read(p: &str) -> String {
    std::fs::read_to_string(p).map(|s| s.trim().to_owned()).unwrap_or_else(|_| "-".into())
}

fn on_path(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")?.to_str()?.split(':').map(|d| Path::new(d).join(name)).find(|p| p.is_file())
}

/// A helper program's output, given up after `limit`; `None` when it isn't there or fails.
fn output(program: &str, args: &[&str], limit: Duration) -> Option<String> {
    let mut child = std::process::Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut s = String::new();
    use std::io::Read;
    child.stdout?.read_to_string(&mut s).ok()?;
    Some(s)
}

fn gpu(out: &mut String) {
    let _ = writeln!(out, "GPU:");
    if let Ok(dir) = std::fs::read_dir("/sys/class/drm") {
        let mut cards: Vec<_> = dir
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.strip_prefix("card").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())))
            .collect();
        cards.sort();
        for c in cards {
            let dev = format!("/sys/class/drm/{c}/device");
            let driver = std::fs::read_link(format!("{dev}/driver"))
                .ok()
                .and_then(|l| l.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "-".into());
            let _ = writeln!(out, "  {c}: vendor {} device {} driver {driver}", read(&format!("{dev}/vendor")), read(&format!("{dev}/device")));
        }
    }
    let nodes: Vec<String> = std::fs::read_dir("/dev/dri")
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with("renderD"))
                .map(|n| {
                    let c = std::ffi::CString::new(format!("/dev/dri/{n}")).unwrap_or_default();
                    // SAFETY: a valid C string; access only checks permissions.
                    let ok = unsafe { libc::access(c.as_ptr(), libc::R_OK | libc::W_OK) } == 0;
                    format!("{n} ({})", if ok { "usable" } else { "no access" })
                })
                .collect()
        })
        .unwrap_or_default();
    let _ = writeln!(out, "  render nodes: {}", if nodes.is_empty() { "none (software drawing)".into() } else { nodes.join(", ") });
    let va: Vec<String> = ["/usr/lib/x86_64-linux-gnu/dri", "/usr/lib64/dri", "/usr/lib/dri"]
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()))
        .filter(|n| n.ends_with("_drv_video.so"))
        .collect();
    let _ = writeln!(out, "  VA drivers: {}  LIBVA_DRIVER_NAME={}", if va.is_empty() { "none".into() } else { va.join(" ") }, env("LIBVA_DRIVER_NAME"));
    match output("glxinfo", &["-B"], Duration::from_secs(4)) {
        Some(g) => {
            for l in g.lines().filter(|l| l.contains("OpenGL renderer") || l.contains("OpenGL core profile version") || l.contains("direct rendering")) {
                let _ = writeln!(out, "  {}", l.trim());
            }
        }
        None => {
            let _ = writeln!(out, "  glxinfo: not installed (mesa-utils gives the GL renderer)");
        }
    }
}

fn gstreamer(out: &mut String) {
    let mut names: Vec<&str> = H264.to_vec();
    for d in media::GPU_DECODERS {
        if !names.contains(d) {
            names.push(d);
        }
    }
    let first_needed = names.len();
    names.extend(NEEDED.iter().map(|(n, _)| *n));
    let Some((version, ranks)) = media::element_ranks(&names) else {
        let _ = writeln!(out, "GStreamer: doesn't load or start (video can't play). Install gstreamer1.0-plugins-base.");
        return;
    };
    let _ = writeln!(out, "{version}");
    let _ = writeln!(out, "  low latency: {}", if media::low_latency_works() { "on (GStreamer 1.24+, WebKitGTK 2.52+)" } else { "off (older stack)" });
    let _ = writeln!(out, "  video decoders (rank after the app's ranks):");
    let found: Vec<(&str, Option<u32>)> = names.iter().copied().zip(ranks.iter().copied()).collect();
    for (n, r) in found[..first_needed].iter().filter(|(n, r)| r.is_some() || H264.contains(n)) {
        let _ = writeln!(out, "{}", element_line(n, *r, false));
    }
    let present: Vec<(&str, u32)> = found[..first_needed].iter().filter_map(|(n, r)| r.map(|r| (*n, r))).filter(|(n, _)| n.contains("264")).collect();
    let _ = writeln!(out, "  H.264 plays with: {}", media::autoplugged(&present).unwrap_or("nothing"));
    let _ = writeln!(out, "  other elements:");
    for ((n, needed), (_, r)) in NEEDED.iter().zip(&found[first_needed..]) {
        let _ = writeln!(out, "{}", element_line(n, *r, *needed));
    }
    let gaps = playback_gaps(&found);
    if gaps.is_empty() {
        let _ = writeln!(out, "  video: every element it needs is there");
    }
    for g in gaps {
        let _ = writeln!(out, "  PROBLEM: {g}");
    }
}

/// Prints the report to stdout. `main` exits after it.
pub fn run() {
    print!("{}", text());
}

/// V116-42 The report's text, also the debug report's system part.
pub fn text() -> String {
    let mut out = String::new();
    let w = webkit_version();
    let kind = install_kind(std::env::var("APPIMAGE").ok().as_deref(), &exe());
    let _ = writeln!(out, "cyex deck {} diagnose", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(out, "install: {kind}  exe {}  APPIMAGE={}", exe(), env("APPIMAGE"));
    let _ = writeln!(out, "system: {}  kernel {}  glibc {}", os_release(), read("/proc/sys/kernel/osrelease"), glibc());
    let _ = writeln!(
        out,
        "session: {}  WAYLAND_DISPLAY={}  DISPLAY={}  GDK_BACKEND={}",
        session(),
        env("WAYLAND_DISPLAY"),
        env("DISPLAY"),
        env("GDK_BACKEND")
    );
    let _ = writeln!(out, "WebKitGTK {}.{}.{} (the web engine's own sandbox is off in cyex deck)", w.0, w.1, w.2);
    // V118-43 With NVIDIA's fence leak this is how long a page lives.
    let _ = writeln!(out, "open files allowed (soft, hard): {}", crate::sys::limits::open_files());
    gstreamer(&mut out);
    gpu(&mut out);
    let sound = match crate::sys::audio::probe_sound_server() {
        Some(crate::sound::server::Probe::Ok) => "answers",
        Some(crate::sound::server::Probe::Stalled) => "STALLED (connected, no answer in 1 s)",
        Some(crate::sound::server::Probe::Full) => "STALLED (not accepting, its queue is full)",
        Some(crate::sound::server::Probe::Gone) => "none (no socket or refused)",
        None => "not checked (tcp server)",
    };
    let _ = writeln!(out, "sound server (PulseAudio / pipewire-pulse): {sound}");
    // V117-21 Whether pop-ups have a desktop daemon to go through, or show as in-app cards.
    let _ = writeln!(out, "{}", crate::sys::notify::status_line());
    let path_of = |n: &str| on_path(n).map(|p| p.display().to_string()).unwrap_or_else(|| "not found".into());
    let libfuse2 = ["/lib/x86_64-linux-gnu/libfuse.so.2", "/usr/lib/x86_64-linux-gnu/libfuse.so.2", "/usr/lib64/libfuse.so.2", "/usr/lib/libfuse.so.2"]
        .iter()
        .any(|p| Path::new(p).exists());
    let _ = writeln!(
        out,
        "FUSE: /dev/fuse {}  fusermount3 {}  fusermount {}  libfuse.so.2 {} (the AppImage doesn't need it)  APPIMAGE_EXTRACT_AND_RUN={}",
        if Path::new("/dev/fuse").exists() { "yes" } else { "NO" },
        path_of("fusermount3"),
        path_of("fusermount"),
        if libfuse2 { "yes" } else { "no" },
        env("APPIMAGE_EXTRACT_AND_RUN")
    );
    let _ = writeln!(
        out,
        "user namespaces: apparmor_restrict_unprivileged_userns {}  unprivileged_userns_clone {}  max_user_namespaces {}  bwrap {}",
        read("/proc/sys/kernel/apparmor_restrict_unprivileged_userns"),
        read("/proc/sys/kernel/unprivileged_userns_clone"),
        read("/proc/sys/user/max_user_namespaces"),
        path_of("bwrap")
    );
    let _ = writeln!(out, "switches:");
    for k in [
        "WEBKIT_DISABLE_DMABUF_RENDERER",
        "WEBKIT_DISABLE_COMPOSITING_MODE",
        "WEBKIT_GST_DISABLE_GL_SINK",
        "WEBKIT_GST_DMABUF_SINK_DISABLED",
        crate::sys::render::CPU_PAINT,
        "GST_DISABLE_UDMABUF",
        "__NV_DISABLE_EXPLICIT_SYNC",
        media::HW_DECODE_VAR,
        "GST_PLUGIN_FEATURE_RANK",
        "GST_REGISTRY_1_0",
        "GST_PLUGIN_SYSTEM_PATH_1_0",
        "GTK_MODULES",
        "MALLOC_ARENA_MAX",
    ] {
        if let Ok(v) = std::env::var(k) {
            let v = if v.chars().count() > 160 { format!("{}…", v.chars().take(160).collect::<String>()) } else { v };
            let _ = writeln!(out, "  {k}={v}");
        }
    }
    // V117-01 Which of these the app set itself, in words (the report hides long names), and
    // whether GStreamer 1.28's glupload can hand frames on as udmabuf (the green-picture path).
    let _ = writeln!(out, "{}", crate::sys::render::workarounds());
    if let Some(line) = crate::sys::render::after_hang_line() {
        let _ = writeln!(out, "{line}");
    }
    let udmabuf = match std::fs::OpenOptions::new().read(true).write(true).open("/dev/udmabuf") {
        Ok(_) => "usable",
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "missing",
        Err(_) => "no access",
    };
    let _ = writeln!(out, "udmabuf: {udmabuf}");
    let others = other_pids();
    let _ = writeln!(out, "other cyex deck processes: {}", if others.is_empty() { "none".into() } else { others.join(", ") });
    let _ = writeln!(out, "logs: {}", logs_dir().map(|d| d.display().to_string()).unwrap_or_else(|| "-".into()));
    out
}
