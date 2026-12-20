//! V116-42 Failed web requests for the debug report (Settings › About › Debug report). The
//! HTTP code calls `failed` where a request ends badly; while the report's recording is off
//! that is one atomic load and nothing else. Only a host category goes on, never a URL.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(false);
/// The app's recorder: host category, status, ms, detail.
pub type Sink = fn(&'static str, u16, u64, Option<Detail>);

static SINK: OnceLock<Sink> = OnceLock::new();

/// V117-03 More about a Helix 429: which kind, and Twitch's short message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detail {
    /// `bucket` (no points left) or `cap` (points left: an EventSub cost cap); None: Twitch sent no limit headers.
    pub kind: Option<&'static str>,
    /// Twitch's own message, cut to 120 characters. The report redacts it like other text.
    pub msg: String,
}

/// The longest message kept.
const MSG_MAX: usize = 120;

impl Detail {
    pub fn new(kind: Option<&'static str>, msg: &str) -> Self {
        Self { kind, msg: msg.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MSG_MAX).collect() }
    }
}

/// Where failures go (the app's recorder). Set once.
pub fn set_sink(f: Sink) {
    let _ = SINK.set(f);
}

/// Recording on or off.
pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// A request to `host` failed with `status` (0: no answer) after `ms`.
pub fn failed(host: &str, status: u16, ms: u64) {
    failed_with(host, status, ms, None);
}

/// [`failed`] with what is known about it (V117-03). Build the detail only when `is_on()`.
pub fn failed_with(host: &str, status: u16, ms: u64, detail: Option<Detail>) {
    if !is_on() {
        return;
    }
    if let Some(f) = SINK.get() {
        f(category(host), status, ms, detail);
    }
}

/// The kind of service a host is, so a report says where without saying what.
pub fn category(host: &str) -> &'static str {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let is = |d: &str| h == d || h.ends_with(&format!(".{d}"));
    if is("gql.twitch.tv") {
        "twitch-gql"
    } else if is("api.twitch.tv") || is("id.twitch.tv") {
        "twitch-api"
    } else if h.starts_with("usher.") || is("ttvnw.net") || is("live-video.net") {
        "hls"
    } else if is("twitch.tv") || is("jtvnw.net") {
        "twitch"
    } else if is("7tv.io") || is("7tv.app") {
        "7tv"
    } else if is("betterttv.net") {
        "bttv"
    } else if is("frankerfacez.com") {
        "ffz"
    } else if is("cyex.app") || is("cyex.tv") || h.contains("cyex") {
        "cyex"
    } else if is("github.com") || is("githubusercontent.com") {
        "github"
    } else if h == "localhost" || h.starts_with("127.") || h == "[::1]" || h == "::1" {
        "local"
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_become_categories() {
        assert_eq!(category("gql.twitch.tv"), "twitch-gql");
        assert_eq!(category("api.twitch.tv"), "twitch-api");
        assert_eq!(category("usher.ttvnw.net"), "hls");
        assert_eq!(category("video-weaver.fra05.hls.ttvnw.net"), "hls");
        assert_eq!(category("static-cdn.jtvnw.net"), "twitch");
        assert_eq!(category("7tv.io"), "7tv");
        assert_eq!(category("cdn.7tv.app"), "7tv");
        assert_eq!(category("api.betterttv.net"), "bttv");
        assert_eq!(category("api.cyex.app"), "cyex");
        assert_eq!(category("127.0.0.1"), "local");
        assert_eq!(category("example.com"), "other");
        // Look-alikes aren't Twitch.
        assert_eq!(category("gql.twitch.tv.evil.com"), "other");
    }

    #[test]
    fn v117_03_a_detail_message_is_flattened_and_cut() {
        let d = Detail::new(Some("cap"), &format!("too   many\nrequests {}", "x".repeat(300)));
        assert_eq!(d.kind, Some("cap"));
        assert!(d.msg.starts_with("too many requests x"));
        assert_eq!(d.msg.chars().count(), 120);
    }

    #[test]
    fn off_sends_nothing() {
        use std::sync::atomic::AtomicU32;
        static N: AtomicU32 = AtomicU32::new(0);
        fn sink(_: &'static str, _: u16, _: u64, _: Option<Detail>) {
            N.fetch_add(1, Ordering::Relaxed);
        }
        set_sink(sink);
        set_on(false);
        failed("gql.twitch.tv", 500, 10);
        assert_eq!(N.load(Ordering::Relaxed), 0);
        set_on(true);
        failed("gql.twitch.tv", 500, 10);
        set_on(false);
        assert_eq!(N.load(Ordering::Relaxed), 1);
    }
}
