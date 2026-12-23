//! V119-02 Whether a downloaded program starts at all, before it replaces the one that works
//! (the AppImage updater): run once with `--version`, which ends before anything is opened, so
//! what is tried is the file itself, its own libraries and the system's (a newer glibc needed
//! than there is, no FUSE, a missing library). Linux only.

use std::io::{ErrorKind, Read};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How often a started program is looked at.
const STEP: Duration = Duration::from_millis(50);
/// How long a program that ran out of time gets to end by itself (an AppImage unmounts then).
const END: Duration = Duration::from_secs(2);
/// What is kept of the program's error output.
const KEEP: usize = 4096;

/// Runs `cmd` with `--version` for at most `limit`. `Err` says why it doesn't count as
/// starting. Nothing it started in its own process group is left when it ran out of time.
pub fn starts(mut cmd: Command, limit: Duration) -> Result<(), String> {
    // A socket pair rather than a pipe: it is read without waiting, so something the program
    // leaves running with its output open holds nobody up.
    let (mut ours, theirs) = UnixStream::pair().map_err(|e| e.to_string())?;
    ours.set_nonblocking(true).map_err(|e| e.to_string())?;
    cmd.arg(crate::sys::diag::VERSION_FLAG)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(OwnedFd::from(theirs))
        .process_group(0);
    let begun = Instant::now();
    let mut child = loop {
        match cmd.spawn() {
            Ok(c) => break c,
            // Another thread started a program while the file was being written: over in a moment.
            Err(e) if e.kind() == ErrorKind::ExecutableFileBusy && begun.elapsed() < limit => std::thread::sleep(STEP),
            Err(e) => return Err(e.to_string()),
        }
    };
    // Our copy of the program's end.
    drop(cmd);
    let mut said = Vec::new();
    loop {
        let ended = child.try_wait().map_err(|e| e.to_string())?;
        listen(&mut ours, &mut said);
        if let Some(status) = ended {
            if status.success() {
                return Ok(());
            }
            let how = match (status.code(), status.signal()) {
                (Some(c), _) => format!("exit code {c}"),
                (None, Some(s)) => format!("signal {s}"),
                _ => status.to_string(),
            };
            let said = String::from_utf8_lossy(&said);
            let said = said.trim();
            return Err(if said.is_empty() { how } else { format!("{how}: {}", said.replace('\n', " | ")) });
        }
        if begun.elapsed() >= limit {
            end(&mut child);
            return Err(format!("no end after {} s", limit.as_secs()));
        }
        std::thread::sleep(STEP);
    }
}

/// Takes what is there, keeping the first `KEEP` bytes.
fn listen(from: &mut UnixStream, said: &mut Vec<u8>) {
    let mut buf = [0u8; 4096];
    while let Ok(n) = from.read(&mut buf) {
        if n == 0 {
            return;
        }
        let room = KEEP.saturating_sub(said.len()).min(n);
        said.extend_from_slice(&buf[..room]);
    }
}

/// Ends the program and its group: asked first, then by force.
fn end(child: &mut Child) {
    let Ok(group) = libc::pid_t::try_from(child.id()) else { return };
    // SAFETY: killpg takes two numbers; the group is the child's own (`process_group(0)`), and
    // the child isn't waited for yet, so its number can't belong to anyone else.
    unsafe { libc::killpg(group, libc::SIGTERM) };
    // Not `try_wait` in between: once waited for, the number is free again.
    std::thread::sleep(END);
    // SAFETY: as above.
    unsafe { libc::killpg(group, libc::SIGKILL) };
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut c = Command::new("sh");
        c.args(["-c", script, "trial"]);
        c
    }

    #[test]
    fn v119_02_a_program_that_ends_well_starts() {
        // It is asked for its version, nothing else.
        assert_eq!(starts(sh("[ \"$#\" = 1 ] && [ \"$1\" = --version ]"), Duration::from_secs(10)), Ok(()));
    }

    #[test]
    fn v119_02_a_program_that_fails_says_why() {
        let e = starts(sh("echo 'version `GLIBC_2.99 not found' >&2; exit 1"), Duration::from_secs(10)).unwrap_err();
        assert!(e.contains("exit code 1") && e.contains("GLIBC_2.99"), "{e}");
        let e = starts(sh("kill -SEGV $$"), Duration::from_secs(10)).unwrap_err();
        assert!(e.contains("signal 11"), "{e}");
    }

    #[test]
    fn v119_02_a_file_that_is_no_program_doesnt_start() {
        assert!(starts(Command::new("/nonexistent/x"), Duration::from_secs(1)).is_err());
        assert!(starts(Command::new("/etc/passwd"), Duration::from_secs(1)).is_err());
    }

    #[test]
    fn v119_02_a_program_that_never_ends_is_ended_with_its_children() {
        let note = std::env::temp_dir().join(format!("cyex-trial-{}", std::process::id()));
        // Deaf to the polite signal, and so is its child.
        let script = format!("trap '' TERM; sleep 300 & echo $! > '{}'; wait", note.display());
        let t = Instant::now();
        let e = starts(sh(&script), Duration::from_millis(500)).unwrap_err();
        assert!(e.starts_with("no end after"), "{e}");
        assert!(t.elapsed() < Duration::from_secs(5));
        let pid = std::fs::read_to_string(&note).unwrap();
        let _ = std::fs::remove_file(&note);
        std::thread::sleep(Duration::from_millis(200));
        let state = std::fs::read_to_string(format!("/proc/{}/stat", pid.trim())).unwrap_or_default();
        assert!(state.is_empty() || state.contains(") Z "), "{state}");
    }

    #[test]
    fn v119_02_something_left_running_holds_nobody_up() {
        let t = Instant::now();
        assert_eq!(starts(sh("sleep 6 & exit 0"), Duration::from_secs(5)), Ok(()));
        assert!(t.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn v119_02_a_flood_of_errors_doesnt_block() {
        let e = starts(sh("head -c 2000000 /dev/zero | tr '\\0' x >&2; exit 3"), Duration::from_secs(20)).unwrap_err();
        assert!(e.starts_with("exit code 3") && e.len() < KEEP + 100);
    }
}
