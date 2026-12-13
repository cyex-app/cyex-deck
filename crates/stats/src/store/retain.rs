//! V115-ST14 "Keep for": month files older than the limit go (watch, streams, clips, chat).

use std::io;

use cyex_settings::schema::KeepFor;
use time::Date;

use super::files::{self, Paths};
use crate::clock::{month_of, prev_month};

/// The oldest month kept: the current one and the 12 x years - 1 before it.
pub fn oldest_kept(now_month: Date, keep: KeepFor) -> Option<String> {
    let years = keep.years()?;
    let mut m = now_month.replace_day(1).unwrap_or(now_month);
    for _ in 1..years * 12 {
        m = prev_month(m);
    }
    Some(month_of(m))
}

/// Removes month files before `oldest`. True when anything went.
pub fn apply(paths: &Paths, oldest: &str) -> io::Result<bool> {
    let mut gone = false;
    let mut drop = |path: std::path::PathBuf| -> io::Result<()> {
        files::remove_file(&path)?;
        gone = true;
        Ok(())
    };
    for m in paths.watch_months().into_iter().filter(|m| m.as_str() < oldest) {
        drop(paths.watch(&m))?;
    }
    for m in paths.streams_months().into_iter().filter(|m| m.as_str() < oldest) {
        drop(paths.streams(&m))?;
    }
    for m in paths.clips_months().into_iter().filter(|m| m.as_str() < oldest) {
        drop(paths.clips(&m))?;
    }
    for a in paths.chat_accounts() {
        for m in paths.chat_months(&a).into_iter().filter(|m| m.as_str() < oldest) {
            drop(paths.chat(&a, &m))?;
        }
    }
    Ok(gone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::parse_month;

    #[test]
    fn keep_for_limits() {
        let now = parse_month("2026-12").unwrap();
        assert_eq!(oldest_kept(now, KeepFor::Forever), None);
        assert_eq!(oldest_kept(now, KeepFor::Year1).as_deref(), Some("2026-01"));
        assert_eq!(oldest_kept(now, KeepFor::Years2).as_deref(), Some("2025-01"));
        assert_eq!(oldest_kept(now, KeepFor::Years5).as_deref(), Some("2022-01"));
    }
}
