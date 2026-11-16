//! L11 Reading /proc: the pure parts, tested with Linux-shaped fixtures.

/// (parent pid, comm) from a `/proc/<pid>/stat` line. The name sits in parentheses and may
/// hold spaces and parentheses itself, so it runs to the LAST `)`; the state letter and the
/// parent pid (field 4) follow.
pub fn parse_stat(stat: &str) -> Option<(u32, String)> {
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    if close <= open {
        return None;
    }
    let comm = stat[open + 1..close].to_owned();
    let mut rest = stat[close + 1..].split_whitespace();
    rest.next()?; // state
    let ppid = rest.next()?.parse().ok()?;
    Some((ppid, comm))
}

/// The start time (field 22, clock ticks since boot) from a `/proc/<pid>/stat` line.
#[cfg(any(target_os = "linux", test))]
pub fn start_time(stat: &str) -> Option<u64> {
    let close = stat.rfind(')')?;
    // After the name: state is field 3, so field 22 is the 20th word.
    stat[close + 1..].split_whitespace().nth(19)?.parse().ok()
}

/// The program's name: the basename of the `exe` link (a replaced binary reads
/// `/usr/bin/x (deleted)`), else the kernel's `comm` (15 characters at most).
pub fn exe_name(link: Option<&str>, comm: &str) -> String {
    link.map(|l| l.strip_suffix(" (deleted)").unwrap_or(l))
        .and_then(|l| l.rsplit('/').next())
        .filter(|n| !n.is_empty())
        .unwrap_or(comm)
        .to_owned()
}

/// WebKitGTK's helper processes (the name is cut at 15 characters in `comm`).
#[cfg_attr(not(test), allow(dead_code))] // L48 See `webview_tree`.
pub fn is_webkit_helper(exe: &str) -> bool {
    ["WebKitWebProces", "WebKitNetworkP", "WebKitGPUProces"]
        .iter()
        .any(|p| exe.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &str = "4242 (obs) S 1 4242 4242 0 -1 4194560 1000 0 0 0 5 3 0 0 20 0 9 0 123456 1 2 18446744073709551615 0 0 0 0 0 0 0 0 0 0 0 0 17 0 0 0 0 0 0";

    #[test]
    fn stat_fields() {
        assert_eq!(parse_stat(STAT), Some((1, "obs".into())));
        assert_eq!(start_time(STAT), Some(123_456));
    }

    #[test]
    fn names_with_spaces_and_parens() {
        let s = "77 (Web Content (x) y) R 5 77 77 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 999 1 2";
        assert_eq!(parse_stat(s), Some((5, "Web Content (x) y".into())));
        assert_eq!(start_time(s), Some(999));
    }

    #[test]
    fn broken_lines_are_none() {
        assert_eq!(parse_stat(""), None);
        assert_eq!(parse_stat("1 (a"), None);
        assert_eq!(parse_stat("1 (a) S"), None);
        assert_eq!(parse_stat("1 (a) S x"), None);
        assert_eq!(start_time("1 (a) S 1 2"), None);
    }

    #[test]
    fn exe_wins_over_comm() {
        assert_eq!(exe_name(Some("/usr/bin/obs"), "obs"), "obs");
        assert_eq!(exe_name(Some("/opt/Streamlabs Desktop/streamlabs-desktop (deleted)"), "streamlabs-des"), "streamlabs-desktop");
        assert_eq!(exe_name(None, "kworker/0:1"), "kworker/0:1");
        assert_eq!(exe_name(Some(""), "x"), "x");
    }

    #[test]
    fn webkit_helpers() {
        assert!(is_webkit_helper("WebKitWebProcess"));
        assert!(is_webkit_helper("WebKitWebProces"));
        assert!(is_webkit_helper("WebKitNetworkProcess"));
        assert!(is_webkit_helper("WebKitGPUProcess"));
        assert!(!is_webkit_helper("firefox"));
        assert!(!is_webkit_helper("cyex-deck"));
    }
}
