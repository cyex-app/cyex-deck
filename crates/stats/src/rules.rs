//! V115-ST2 What a report may add: nothing while off, for an excluded channel or a kind that
//! isn't counted; a piece's wall time is clamped so sleep, late timers and clock jumps add
//! nothing.

use cyex_settings::schema::StatsSettings;

use crate::keys;
use crate::model::{WatchKind, WatchReport};
use crate::piece::Piece;

/// The page sends at least once a minute while a piece is open; more is a late timer.
pub const MAX_PIECE_MS: i64 = 180_000;
/// Any speed down to 0.25x: wall <= media x 4 + 2 s.
const SLOWEST: f64 = 4.0;
const SLACK_MS: i64 = 2_000;
/// Before this (2020) a time is a broken clock.
const EARLIEST_MS: i64 = 1_577_836_800_000;
/// A report may end at most this far past Rust's clock.
const FUTURE_MS: i64 = 120_000;

/// The piece a report adds, or `None`. Its stream key is the live, `v<id>` or `c<slug>`
/// key; the store resolves VOD links.
pub fn accept(r: &WatchReport, s: &StatsSettings, now_ms: i64) -> Option<Piece> {
    if !s.enabled || !s.watch_time {
        return None;
    }
    match r.kind {
        WatchKind::Vod if !s.count_vods => return None,
        WatchKind::Clip if !s.count_clips => return None,
        _ => {}
    }
    let id = r.channel.id.as_deref().filter(|i| !i.is_empty());
    if r.channel.login.trim().is_empty() && id.is_none() || s.excludes(id, &r.channel.login) {
        return None;
    }
    // A jumped clock: end before start, or times that can't be.
    if r.end_ms <= r.start_ms || r.start_ms < EARLIEST_MS || r.end_ms > now_ms + FUTURE_MS {
        return None;
    }
    let mut wall = r.end_ms - r.start_ms;
    let media = match (r.from_s, r.to_s) {
        (Some(a), Some(b)) if a.is_finite() && b.is_finite() && a >= 0.0 => Some((a, b)),
        _ => None,
    };
    let forward = media.filter(|(a, b)| b >= a);
    if let Some((a, b)) = forward {
        // Sleep or a frozen page: the media didn't move, so neither did the watching.
        let media_ms = ((b - a) * SLOWEST * 1000.0) as i64;
        wall = wall.min(media_ms + SLACK_MS);
    }
    if wall <= 0 {
        return None;
    }
    let channel = keys::channel_key(id, &r.channel.login);
    // V115-ST10 A live stream without a known start has no broadcast clock: no parts.
    let mut clocked = true;
    let stream = match r.kind {
        WatchKind::Live => {
            let st = r.started_at.as_deref().and_then(keys::rfc3339_secs).filter(|st| *st > 0).unwrap_or(0);
            clocked = st > 0;
            keys::live(&channel, st)
        }
        WatchKind::Vod => keys::vod(r.vod_id.as_deref().filter(|v| !v.is_empty())?),
        WatchKind::Clip => keys::clip(r.clip.as_ref().map(|c| c.slug.as_str()).filter(|c| !c.is_empty())?),
    };
    // A seek inside the piece (`to < from`): the time counts, the parts don't.
    let parts = forward.filter(|_| clocked && s.stream_parts);
    let piece = Piece {
        s: r.start_ms,
        e: r.start_ms + wall,
        k: r.kind,
        c: channel,
        g: r.category.clone().filter(|g| !g.trim().is_empty()),
        t: stream,
        a: parts.map(|p| p.0),
        b: parts.map(|p| p.1),
    };
    // A late timer: at most 180 s, and the media span shrinks with it, so the parts and the
    // resume point never pass what was counted.
    Some(if wall > MAX_PIECE_MS { piece.cut(r.start_ms, r.start_ms + MAX_PIECE_MS) } else { piece })
}

#[cfg(test)]
mod tests {
    use cyex_settings::schema::TabChannel;

    use super::*;
    use crate::model::{WatchChannel, WatchClip};

    pub const T0: i64 = 1_765_612_800_000;

    pub fn live(start: i64, end: i64, from: f64, to: f64) -> WatchReport {
        WatchReport {
            kind: WatchKind::Live,
            channel: WatchChannel { id: Some("1".into()), login: "xqc".into(), name: "xQc".into(), avatar: None },
            category: Some("Just Chatting".into()),
            start_ms: start,
            end_ms: end,
            from_s: Some(from),
            to_s: Some(to),
            started_at: Some("2026-12-13T07:00:00Z".into()),
            title: Some("t".into()),
            vod_id: None,
            vod: None,
            clip: None,
            uptime_s: None,
        }
    }

    fn on() -> StatsSettings {
        StatsSettings { enabled: true, ..StatsSettings::default() }
    }

    #[test]
    fn off_drops_everything() {
        let r = live(T0, T0 + 60_000, 0.0, 60.0);
        assert!(accept(&r, &StatsSettings::default(), T0 + 60_000).is_none());
        assert!(accept(&r, &StatsSettings { watch_time: false, ..on() }, T0 + 60_000).is_none());
        assert!(accept(&r, &on(), T0 + 60_000).is_some());
    }

    #[test]
    fn excluded_channel_dropped() {
        let r = live(T0, T0 + 60_000, 0.0, 60.0);
        let s = StatsSettings { excluded: vec![TabChannel { id: "1".into(), login: "x".into(), name: "x".into() }], ..on() };
        assert!(accept(&r, &s, T0 + 60_000).is_none());
    }

    #[test]
    fn kinds_off() {
        let mut v = live(T0, T0 + 60_000, 0.0, 60.0);
        v.kind = WatchKind::Vod;
        v.vod_id = Some("9".into());
        assert!(accept(&v, &StatsSettings { count_vods: false, ..on() }, T0 + 60_000).is_none());
        assert_eq!(accept(&v, &on(), T0 + 60_000).unwrap().t, "v9");
        let mut c = live(T0, T0 + 30_000, 0.0, 30.0);
        c.kind = WatchKind::Clip;
        c.clip = Some(WatchClip { slug: "Slug".into(), title: "t".into(), length_s: 30.0, play: true });
        assert!(accept(&c, &StatsSettings { count_clips: false, ..on() }, T0 + 60_000).is_none());
        assert_eq!(accept(&c, &on(), T0 + 60_000).unwrap().t, "cSlug");
    }

    #[test]
    fn stream_parts_off_omits_media() {
        let r = live(T0, T0 + 60_000, 0.0, 60.0);
        let p = accept(&r, &StatsSettings { stream_parts: false, ..on() }, T0 + 60_000).unwrap();
        assert_eq!((p.a, p.b), (None, None));
        let p = accept(&r, &on(), T0 + 60_000).unwrap();
        assert_eq!((p.a, p.b), (Some(0.0), Some(60.0)));
        assert_eq!(p.t, format!("1:{}", keys::rfc3339_secs("2026-12-13T07:00:00Z").unwrap()));
    }

    #[test]
    fn clamp_sleep_clock_and_speed() {
        // Sleep: 10 min of wall, 5 s of media.
        let p = accept(&live(T0, T0 + 600_000, 0.0, 5.0), &on(), T0 + 600_000).unwrap();
        assert_eq!(p.ms(), 5_000 * 4 + 2_000);
        // Late timer: never more than 180 s per piece.
        let p = accept(&live(T0, T0 + 400_000, 0.0, 400.0), &on(), T0 + 400_000).unwrap();
        assert_eq!(p.ms(), MAX_PIECE_MS);
        // Clock jumped back: end before start.
        assert!(accept(&live(T0, T0 - 1, 0.0, 1.0), &on(), T0).is_none());
        // From the future.
        assert!(accept(&live(T0, T0 + 60_000, 0.0, 60.0), &on(), T0 - 600_000).is_none());
        // Speed 2x: 60 s wall, 120 s media: wall counts.
        let p = accept(&live(T0, T0 + 60_000, 0.0, 120.0), &on(), T0 + 60_000).unwrap();
        assert_eq!(p.ms(), 60_000);
        assert_eq!((p.a, p.b), (Some(0.0), Some(120.0)));
        // A seek back inside: time kept, parts not.
        let p = accept(&live(T0, T0 + 30_000, 100.0, 10.0), &on(), T0 + 30_000).unwrap();
        assert_eq!((p.ms(), p.a), (30_000, None));
    }

    #[test]
    fn a_clamped_piece_keeps_only_the_media_it_counted() {
        // V115-ST2 400 s of a late timer count 180 s: the parts end 180 s in, not 400.
        let p = accept(&live(T0, T0 + 400_000, 1_000.0, 1_400.0), &on(), T0 + 400_000).unwrap();
        assert_eq!(p.ms(), MAX_PIECE_MS);
        assert_eq!((p.a, p.b), (Some(1_000.0), Some(1_180.0)));
    }

    #[test]
    fn a_live_stream_without_its_start_counts_without_parts() {
        // V115-ST10 No start: no broadcast clock, so no parts, but the time counts.
        let mut r = live(T0, T0 + 60_000, 0.0, 60.0);
        r.started_at = None;
        let p = accept(&r, &on(), T0 + 60_000).unwrap();
        assert_eq!((p.ms(), p.a, p.b, p.t.as_str()), (60_000, None, None, "1:0"));
        // No media at all (the page couldn't tell where it was): wall time only.
        r.from_s = None;
        r.to_s = None;
        assert_eq!(accept(&r, &on(), T0 + 60_000).unwrap().ms(), 60_000);
    }
}
