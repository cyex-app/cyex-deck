//! V115-ST10 Keys. Twitch's live data has no stream id, so a stream is its channel and start:
//! `<channel>:<startedAt unix s>`. A VOD of type archive belongs to its stream when the live
//! player saw its id, or when its channel matches and it was published within 5 min of the
//! start; otherwise it is `v<id>`. Clips are `c<slug>`. A channel is its id, or `@login`.

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// How far a VOD's `publishedAt` may be from the stream's start.
pub const MATCH_SECS: i64 = 300;

pub fn channel_key(id: Option<&str>, login: &str) -> String {
    match id.map(str::trim).filter(|i| !i.is_empty()) {
        Some(id) => id.to_owned(),
        None => format!("@{}", login.trim().to_ascii_lowercase()),
    }
}

/// `@login` keys name no id yet.
pub fn login_of_key(key: &str) -> Option<&str> {
    key.strip_prefix('@')
}

pub fn rfc3339_secs(s: &str) -> Option<i64> {
    OffsetDateTime::parse(s.trim(), &Rfc3339).ok().map(OffsetDateTime::unix_timestamp)
}

pub fn iso(ms: i64) -> String {
    OffsetDateTime::from_unix_timestamp(ms.div_euclid(1000))
        .ok()
        .and_then(|t| t.format(&Rfc3339).ok())
        .unwrap_or_default()
}

pub fn live(channel: &str, started_secs: i64) -> String {
    format!("{channel}:{started_secs}")
}

pub fn vod(id: &str) -> String {
    format!("v{id}")
}

pub fn clip(slug: &str) -> String {
    format!("c{slug}")
}

/// What a stream key is.
#[derive(Debug, PartialEq, Eq)]
pub enum Stream<'a> {
    Live { channel: &'a str, started: i64 },
    Vod(&'a str),
    Clip(&'a str),
}

pub fn parse(key: &str) -> Option<Stream<'_>> {
    if let Some((ch, st)) = key.rsplit_once(':') {
        return Some(Stream::Live { channel: ch, started: st.parse().ok()? });
    }
    if let Some(id) = key.strip_prefix('v') {
        return Some(Stream::Vod(id));
    }
    key.strip_prefix('c').map(Stream::Clip)
}

/// The recorded stream an archive VOD belongs to, by channel and start (best effort). The
/// closest start wins.
pub fn match_vod<'a>(
    streams: impl IntoIterator<Item = (&'a str, &'a str, i64)>,
    channel: &str,
    vod_kind: &str,
    published_secs: i64,
) -> Option<String> {
    if vod_kind != "archive" {
        return None;
    }
    streams
        .into_iter()
        .filter(|(key, ch, st)| *ch == channel && matches!(parse(key), Some(Stream::Live { .. })) && (st - published_secs).abs() <= MATCH_SECS)
        .min_by_key(|(_, _, st)| (st - published_secs).abs())
        .map(|(key, _, _)| key.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_keys() {
        assert_eq!(channel_key(Some("71092938"), "xqc"), "71092938");
        assert_eq!(channel_key(Some(""), "XQC"), "@xqc");
        assert_eq!(channel_key(None, "xqc"), "@xqc");
        assert_eq!(login_of_key("@xqc"), Some("xqc"));
    }

    #[test]
    fn stream_keys_parse() {
        let st = rfc3339_secs("2026-12-13T08:00:00Z").unwrap();
        let k = live("71092938", st);
        assert_eq!(parse(&k), Some(Stream::Live { channel: "71092938", started: st }));
        assert_eq!(parse("v2345"), Some(Stream::Vod("2345")));
        assert_eq!(parse("cSlug-abc"), Some(Stream::Clip("Slug-abc")));
        assert_eq!(iso(st * 1000), "2026-12-13T08:00:00Z");
    }

    #[test]
    fn vod_links_by_start_within_5_min_same_channel_archive_only() {
        let s1 = live("1", 1_000_000);
        let s2 = live("2", 1_000_000);
        let rows = [(s1.as_str(), "1", 1_000_000), (s2.as_str(), "2", 1_000_000)];
        assert_eq!(match_vod(rows, "1", "archive", 1_000_120), Some(s1.clone()));
        // Not across channels.
        assert_eq!(match_vod(rows, "3", "archive", 1_000_000), None);
        // Not past 5 min.
        assert_eq!(match_vod(rows, "1", "archive", 1_000_301), None);
        // Never highlights or uploads.
        assert_eq!(match_vod(rows, "1", "highlight", 1_000_000), None);
        assert_eq!(match_vod(rows, "1", "upload", 1_000_000), None);
    }
}
