//! Suspicious users (M3) in the mod view. V114-08 What Twitch says about a suspicious user's
//! ban evasion, in words, for their lines. V114-10's list of who is monitored or restricted
//! is `low_trust` (V114-09), the one record of it.

/// V114-08 What Twitch says about a suspicious user's ban evasion, short, or none when it
/// says nothing (`unknown`, no shared bans). `shared_bans`: channels that share their ban
/// list with this one and banned them.
pub fn evader_note(evasion: &str, shared_bans: usize) -> Option<String> {
    let likely = match evasion {
        "likely" => Some("Likely ban evader"),
        "possible" => Some("Possible ban evader"),
        _ => None,
    };
    let shared = match shared_bans {
        0 => None,
        1 => Some("banned in 1 shared channel".to_owned()),
        n => Some(format!("banned in {} shared channels", cyex_core::number::grouped(n as u64))),
    };
    match (likely, shared) {
        (Some(l), Some(s)) => Some(format!("{l}, {s}")),
        (Some(l), None) => Some(l.to_owned()),
        (None, Some(s)) => {
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect())
        }
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v114_08_evader_notes() {
        assert_eq!(evader_note("unknown", 0), None);
        assert_eq!(evader_note("", 0), None);
        assert_eq!(evader_note("likely", 0).as_deref(), Some("Likely ban evader"));
        assert_eq!(evader_note("possible", 2).as_deref(), Some("Possible ban evader, banned in 2 shared channels"));
        assert_eq!(evader_note("unknown", 1).as_deref(), Some("Banned in 1 shared channel"));
        assert_eq!(evader_note("unknown", 1200).as_deref(), Some("Banned in 1.200 shared channels"));
    }
}
