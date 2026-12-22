//! V117-02 Lines to stdout and stderr that never panic. `println!` and `eprintln!` panic when
//! the stream is gone (a launcher or terminal that closed its end: "Broken pipe"), and release
//! builds abort on a panic. Every crate that prints at runtime shadows both macros at its root
//! with ones that call these, so a closed stream only loses the line.

use std::fmt::Arguments;
use std::io::Write;

/// One line to stderr; a failed write is dropped.
pub fn err_line(args: Arguments<'_>) {
    line(&mut std::io::stderr().lock(), args);
}

/// One line to stdout; a failed write is dropped.
pub fn out_line(args: Arguments<'_>) {
    line(&mut std::io::stdout().lock(), args);
}

/// Writes `args` and a newline in one write, ignoring any error.
pub fn line(w: &mut impl Write, args: Arguments<'_>) {
    let _ = writeln!(w, "{args}");
}

#[cfg(test)]
mod tests {
    use std::io::{self, Write};

    use super::*;

    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
    }

    #[test]
    fn v117_02_a_broken_pipe_is_ignored() {
        line(&mut Closed, format_args!("lost {}", 1));
        let mut buf = Vec::new();
        line(&mut buf, format_args!("kept {}", 2));
        assert_eq!(buf, b"kept 2\n");
    }

    const CHILD: &str = "CYEX_V117_02_CHILD";

    /// The real stderr, read end closed: the process writes on and exits cleanly. With
    /// `eprintln!` in place of `err_line` this child panics ("failed printing to stderr").
    #[test]
    fn v117_02_a_closed_stderr_never_panics() {
        if std::env::var_os(CHILD).is_some() {
            for i in 0..200 {
                err_line(format_args!("line {i}"));
                out_line(format_args!("line {i}"));
            }
            return;
        }
        let exe = std::env::current_exe().unwrap();
        let mut child = std::process::Command::new(exe)
            .args(["v117_02_a_closed_stderr_never_panics", "--test-threads=1", "--nocapture"])
            .env(CHILD, "1")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // The read end closed (the test runner itself writes to stdout, so that one stays).
        drop(child.stderr.take());
        let status = child.wait().unwrap();
        assert!(status.success(), "child failed: {status:?}");
    }
}
