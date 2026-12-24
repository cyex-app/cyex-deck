//! L143 The open-files limit on Linux. Many distros start apps with a soft limit of 1.024,
//! which a web process hit before (L123's leaking frames, L126's decoder threads); the web
//! processes inherit ours. Raised at the top of `main`, before any thread. Windows: nothing.

/// The most the soft limit is raised to, whatever the hard limit allows.
#[cfg(any(not(windows), test))]
const CAP: u64 = 65_536;

/// The soft limit to set, or `None` to leave it: the hard limit, capped at `CAP`, when that is
/// more than the soft limit now.
#[cfg(any(not(windows), test))]
fn raised(soft: u64, hard: u64) -> Option<u64> {
    let want = hard.min(CAP);
    (want > soft).then_some(want)
}

/// Raises the soft open-files limit (see `raised`). Logs only a failure.
#[cfg(not(windows))]
pub fn raise_open_files() {
    let mut lim = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: getrlimit writes into the struct we own; nothing else is touched.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) } != 0 {
        eprintln!("limits: open files: {}", std::io::Error::last_os_error());
        return;
    }
    let Some(want) = raised(lim.rlim_cur, lim.rlim_max) else { return };
    let new = libc::rlimit { rlim_cur: want, rlim_max: lim.rlim_max };
    // SAFETY: setrlimit reads the struct we own; the soft limit stays at or under the hard one.
    if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &new) } != 0 {
        eprintln!("limits: open files to {want}: {}", std::io::Error::last_os_error());
    }
}

/// V118-43 The limit this app runs with, `soft, hard`, for `--diagnose` (the web process has the same).
#[cfg(not(windows))]
pub fn open_files() -> String {
    let mut lim = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: as in `raise_open_files`.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) } != 0 {
        return "?".into();
    }
    format!("{}, {}", lim.rlim_cur, lim.rlim_max)
}

#[cfg(windows)]
pub fn raise_open_files() {}

#[cfg(test)]
mod tests {
    use super::{CAP, raised};

    #[test]
    fn l143_soft_limit_goes_up_to_the_hard_one_capped() {
        assert_eq!(raised(1_024, 4_096), Some(4_096));
        assert_eq!(raised(1_024, 524_288), Some(CAP));
        assert_eq!(raised(1_024, u64::MAX), Some(CAP));
    }

    #[test]
    fn l143_a_limit_already_high_enough_stays() {
        assert_eq!(raised(4_096, 4_096), None);
        assert_eq!(raised(CAP, 524_288), None);
        assert_eq!(raised(100_000, 524_288), None);
    }
}
