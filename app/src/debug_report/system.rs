//! V116-42 The machine facts a report starts with: system, graphics and driver, the web
//! engine and screens. Read once per report, never while recording.

#[cfg(windows)]
use std::fmt::Write as _;
use std::time::Duration;

/// Windows: one PowerShell call reads the system and graphics from WMI (about a second).
#[cfg(windows)]
pub fn platform() -> String {
    const SCRIPT: &str = "$o=Get-CimInstance Win32_OperatingSystem; \
        \"system: $($o.Caption) $($o.Version) build $($o.BuildNumber) $($o.OSArchitecture)\"; \
        Get-CimInstance Win32_VideoController | ForEach-Object { \
        $m = if ($_.CurrentHorizontalResolution) { \", $($_.CurrentHorizontalResolution)x$($_.CurrentVerticalResolution) at $($_.CurrentRefreshRate) Hz\" } else { ', no screen' }; \
        \"gpu: $($_.Name), driver $($_.DriverVersion) ($($_.DriverDate.ToString('yyyy/MM/dd')))$m\" }";
    let mut out = String::new();
    match output("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", SCRIPT], Duration::from_secs(15)) {
        Some(text) => {
            for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
                let _ = writeln!(out, "{l}");
            }
        }
        None => {
            let _ = writeln!(out, "system: Windows (details not available)");
        }
    }
    out
}

/// Linux: the `--diagnose` text (versions, session X11/Wayland, WebKitGTK, GStreamer and its
/// decoders, GPU, sound server, switches).
#[cfg(not(windows))]
pub fn platform() -> String {
    crate::sys::diag::text()
}

/// A program's output, or None if it fails or takes longer than `limit`.
#[cfg_attr(not(windows), allow(dead_code))]
fn output(program: &str, args: &[&str], limit: Duration) -> Option<String> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashing up.
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < limit => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut text).ok()?;
    Some(text)
}

/// What the build is: release or test (mocks), and the target.
pub fn build() -> String {
    let kind = if cfg!(feature = "mocks") { "test build (mocks)" } else if cfg!(debug_assertions) { "debug" } else { "release" };
    format!("{kind}, {} {}", std::env::consts::OS, std::env::consts::ARCH)
}
