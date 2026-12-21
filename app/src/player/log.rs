//! L159 The player log: stderr and `logs/player.log` in the local data folder. The live player
//! writes each stall step there (what it tried, the element's error, hls.js's last error), so a
//! "Stream stalled" report comes with the reason.

const LOG_CAP: u64 = 256 * 1024;
/// A line from the page is cut here (it's built by stallLadder.ts, well under this).
const LINE_MAX: usize = 800;

/// The line as written: one line, at most `LINE_MAX` characters.
pub fn clean(line: &str) -> String {
    line.chars().map(|c| if c.is_control() { ' ' } else { c }).take(LINE_MAX).collect()
}

/// One line to stderr and `logs/player.log` (the old half moves to `player.old.log`).
pub fn write(line: &str) {
    let line = clean(line);
    eprintln!("player: {line}");
    let Some(dir) = crate::crash::logs_dir() else { return };
    let path = dir.join("player.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LOG_CAP) {
        let _ = std::fs::rename(&path, dir.join("player.old.log"));
    }
    let _ = std::fs::create_dir_all(dir);
    let t = time::OffsetDateTime::now_utc();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        use std::io::Write;
        let _ = writeln!(
            f,
            "{:04}/{:02}/{:02} {:02}:{:02}:{:02} UTC {line}",
            t.year(),
            u8::from(t.month()),
            t.day(),
            t.hour(),
            t.minute(),
            t.second()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn one_line_and_capped() {
        assert_eq!(clean("stall seek\ntry=0\r"), "stall seek try=0 ");
        assert_eq!(clean(&"x".repeat(5000)).chars().count(), 800);
    }
}
