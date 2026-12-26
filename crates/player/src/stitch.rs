//! The live media playlist the player sees (1.2). Segments come from whichever source is
//! clean right now, the stream or a backup without ads. One numbering that only goes up,
//! a discontinuity at every switch, and each moment of the stream only once: hls.js
//! plays across the switches as if it were one stream.

use std::collections::VecDeque;
use std::fmt::Write;

use time::OffsetDateTime;
use time::macros::format_description;

use crate::hls::media::{Prefetch, Segment};

/// Segments kept, about Twitch's own window (14 × 2 s).
const KEEP: usize = 15;

/// V108-LL5 The target duration listed with low latency on. hls.js syncs no closer than one
/// target duration from the listed end and Twitch lists 6, so a start and the Live jump
/// landed 6 s back and caught up at 1,05×; with 3 (liveSyncDuration 5, liveEdge.ts) 3 to 5 s.
const LOW_LATENCY_TARGET: u32 = 3;

/// V118-112 A stream that lost a segment isn't listed ahead for this many more (5 min).
const RAGGED: u64 = 150;
/// V118-112 The longest gap (ms) that counts as lost segments; a cut-out break is longer.
const LOST_MAX: i64 = 12_000;

/// Where segments came from: 0 is the stream, others are backups.
pub type Source = u8;

#[derive(Debug, Default)]
pub struct Stitcher {
    window: VecDeque<Out>,
    next_seq: u64,
    /// `EXT-X-DISCONTINUITY-SEQUENCE`: switches that left the window.
    gone_switches: u64,
    last: Option<Last>,
    target: u32,
    /// V118-61 The quality the stream's segments come from, and whether it just became another.
    encode: String,
    changed: bool,
    /// V118-112 `next_seq` when the stream last skipped a moment without a word.
    lost_at: Option<u64>,
}

#[derive(Debug)]
struct Out {
    seq: u64,
    segment: Segment,
    discontinuity: bool,
}

#[derive(Debug)]
struct Last {
    source: Source,
    seq: u64,
    time: Option<i64>,
    duration: f32,
}

impl Stitcher {
    /// V118-61 The quality the next segments come from (the variant's id and height). Another one than before
    /// (a restart without it) is another encode: the next segment gets a discontinuity.
    pub fn encode(&mut self, id: &str) {
        if self.encode != id {
            self.changed = !self.encode.is_empty();
            self.encode = id.to_owned();
        }
    }

    /// Adds what's new in `segments` from `source`. A switch of source is marked.
    pub fn push<'a>(&mut self, source: Source, target: u32, segments: impl IntoIterator<Item = &'a Segment>) {
        self.target = self.target.max(target);
        for s in segments {
            if self.lost_before(source, s) {
                self.lost_at = Some(self.next_seq);
            }
            if !self.is_new(source, s) {
                continue;
            }
            // A switch, or a jump in time where a break was cut out: hls.js then lines the
            // next segment up again instead of shifting video and padding audio apart.
            let jump = std::mem::take(&mut self.changed) && self.last.is_some() || self.last.as_ref().is_some_and(|l| {
                l.source != source
                    || matches!((l.time, s.time), (Some(lt), Some(t)) if t > lt + (l.duration * 1000.0) as i64 + 1000)
            });
            self.window.push_back(Out {
                seq: self.next_seq,
                segment: s.clone(),
                discontinuity: jump || (s.discontinuity && self.last.is_some()),
            });
            self.next_seq += 1;
            self.last = Some(Last {
                source,
                seq: s.seq,
                time: s.time,
                duration: s.duration,
            });
            while self.window.len() > KEEP {
                if self.window.pop_front().is_some_and(|o| o.discontinuity) {
                    self.gone_switches += 1;
                }
            }
        }
    }

    /// V118-112 The stream skipped a moment right before `s`: a listed prefetch turns out to be later
    /// than it was timed, or the next segment starts late.
    fn lost_before(&self, source: Source, s: &Segment) -> bool {
        let Some(t) = s.time else { return false };
        let due = match self.window.iter().find(|o| o.segment.uri == s.uri) {
            Some(o) => o.segment.time,
            None => self.last.as_ref().filter(|l| l.source == source).and_then(|l| l.time.map(|lt| lt + (l.duration * 1000.0) as i64)),
        };
        due.is_some_and(|due| (1000..=LOST_MAX).contains(&(t - due)))
    }

    /// V118-112 The stream lost a segment lately, and may again: one listed ahead would come without
    /// its mark (the loss only shows afterwards), which the player meets as a hole.
    pub fn ragged(&self) -> bool {
        self.lost_at.is_some_and(|at| self.next_seq - at < RAGGED)
    }

    /// Later than the last segment added, by time when both have one.
    fn is_new(&self, source: Source, s: &Segment) -> bool {
        let Some(last) = &self.last else { return true };
        if self.window.iter().any(|o| o.segment.uri == s.uri) {
            return false;
        }
        match (last.time, s.time) {
            // Half a segment of slack: backups don't line up to the millisecond.
            (Some(lt), Some(t)) => t > lt + (last.duration * 500.0) as i64,
            _ => source == last.source && s.seq > last.seq,
        }
    }

    /// Next segments that are still being made (low latency): they're listed as normal
    /// ones, timed on from `after`, the last finished segment of the same playlist. The
    /// player's request waits until each is ready. Timed from that and not from the last
    /// one listed here: that's often last poll's prefetch, so each poll would put the
    /// stream 2 s further ahead and break it up at every segment (V103-03).
    ///
    /// h4 Also right after a switch, when the new source's finished segments were all
    /// listed already (the old source's prefetch ran ahead): its prefetch carries on by time
    /// with the switch marked, so the list keeps growing instead of standing still until the
    /// new source finishes one more segment.
    ///
    /// V118-106 Twitch marks a restart before the prefetch line already, with the new init segment
    /// where there is one: both are listed with it. Left out, the player met a new timeline it
    /// didn't expect and could stand still for 20 s.
    ///
    /// h4 A segment listed here can't take a discontinuity later: hls.js refuses a listed segment
    /// whose discontinuity count or address changes (`discontinuity sequence mismatch`), so the
    /// real one is dropped as a repeat. The caller lists no prefetch when one is foreseeable (an
    /// ad at or past the edge); one that comes unmarked the player catches when it parses the
    /// fragment (ui torn.ts).
    pub fn push_prefetch(&mut self, source: Source, after: Option<&Segment>, coming: &[Prefetch]) {
        let (Some(_), Some(after)) = (&self.last, after) else { return };
        let (mut time, duration, mut seq) = (after.time, after.duration.max(1.0), after.seq);
        let next: Vec<Segment> = coming
            .iter()
            .map(|p| {
                time = time.map(|t| t + (duration * 1000.0) as i64);
                seq += 1;
                Segment {
                    seq,
                    duration,
                    title: "live".into(),
                    uri: p.uri.clone(),
                    time,
                    discontinuity: p.discontinuity,
                    map: p.map.clone().or_else(|| after.map.clone()),
                }
            })
            .collect();
        self.push(source, 0, &next);
    }

    pub fn is_empty(&self) -> bool {
        self.window.is_empty()
    }

    /// V108-N24 The number the next segment gets: pass it to `since` after a push.
    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }

    /// V108-N24 Segments numbered `seq` or later, with their discontinuity mark.
    pub fn since(&self, seq: u64) -> impl Iterator<Item = (&Segment, bool)> {
        self.window.iter().filter(move |o| o.seq >= seq).map(|o| (&o.segment, o.discontinuity))
    }

    pub fn target(&self) -> u32 {
        self.target
    }

    /// V108-LL5 Low latency lists a shorter target duration, never under the longest
    /// segment listed (rounded, as the HLS spec counts it) nor over Twitch's own.
    fn listed_target(&self, low_latency: bool) -> u32 {
        let full = self.target.max(1);
        if !low_latency {
            return full;
        }
        let longest = self.window.iter().map(|o| o.segment.duration.round() as u32).max().unwrap_or(0);
        LOW_LATENCY_TARGET.max(longest).min(full)
    }

    pub fn render(&self, low_latency: bool) -> String {
        let fmp4 = self.window.iter().any(|o| o.segment.map.is_some());
        let first = self.window.front().map_or(self.next_seq, |o| o.seq);
        let mut out = String::from("#EXTM3U\n");
        let _ = write!(
            out,
            "#EXT-X-VERSION:{}\n#EXT-X-TARGETDURATION:{}\n#EXT-X-MEDIA-SEQUENCE:{first}\n\
             #EXT-X-DISCONTINUITY-SEQUENCE:{}\n",
            if fmp4 { 6 } else { 3 },
            self.listed_target(low_latency),
            self.gone_switches,
        );
        let mut map: Option<&str> = None;
        for o in &self.window {
            if o.discontinuity {
                out.push_str("#EXT-X-DISCONTINUITY\n");
            }
            let m = o.segment.map.as_deref();
            if m.is_some() && (m != map || o.discontinuity) {
                let _ = writeln!(out, "#EXT-X-MAP:URI=\"{}\"", m.unwrap_or_default());
            }
            map = m;
            if let Some(t) = o.segment.time.and_then(format_time) {
                let _ = writeln!(out, "#EXT-X-PROGRAM-DATE-TIME:{t}");
            }
            let _ = write!(out, "#EXTINF:{:.3},{}\n{}\n", o.segment.duration, o.segment.title, o.segment.uri);
        }
        out
    }
}

pub(crate) fn format_time(ms: i64) -> Option<String> {
    let t = OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()?;
    t.format(format_description!(
        "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z"
    ))
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hls::media::{self, tests::LIVE};

    /// Live segments `from..to`, 2 s each, from a source whose clock is `offset_ms` off.
    fn segs(name: &str, from: u64, to: u64, offset_ms: i64) -> Vec<Segment> {
        (from..to)
            .map(|n| Segment {
                seq: n,
                duration: 2.0,
                title: "live".into(),
                uri: format!("https://{name}/{n}.ts"),
                time: Some(1_000_000 + n as i64 * 2000 + offset_ms),
                discontinuity: false,
                map: None,
            })
            .collect()
    }

    fn uris(s: &Stitcher) -> Vec<&str> {
        s.window.iter().map(|o| o.segment.uri.as_str()).collect()
    }

    #[test]
    fn a_lost_segment_is_noticed_and_forgotten() {
        // V118-112 Segment 13 never came; 14 was listed ahead at 13's time.
        let mut s = Stitcher::default();
        let all = segs("a", 10, 400, 0);
        s.push(0, 6, &all[..3]);
        let ahead = [Prefetch { uri: all[4].uri.clone(), discontinuity: false, map: None }];
        s.push_prefetch(0, Some(&all[2]), &ahead);
        assert!(!s.ragged());
        s.push(0, 6, &all[4..5]);
        assert!(s.ragged(), "14 came 2 s later than listed");
        // The one after gets its mark, and the stream is trusted again after RAGGED segments.
        s.push(0, 6, &all[5..6]);
        assert!(s.window.back().unwrap().discontinuity);
        s.push(0, 6, &all[6..154]);
        assert!(s.ragged());
        s.push(0, 6, &all[154..160]);
        assert!(!s.ragged());
    }

    #[test]
    fn only_the_streams_own_short_gaps_count_as_lost() {
        // V118-112 Not listed ahead: the next segment starts late.
        let mut s = Stitcher::default();
        s.push(0, 6, &segs("a", 10, 13, 0));
        s.push(0, 6, &segs("a", 14, 15, 0));
        assert!(s.ragged());
        // A break cut out, a backup off by a second and a half, small drift: not lost.
        let mut s = Stitcher::default();
        s.push(0, 6, &segs("a", 10, 13, 0));
        s.push(0, 6, &segs("a", 28, 30, 0));
        s.push(1, 6, &segs("b", 30, 32, 1500));
        s.push(1, 6, &segs("b", 32, 34, 2000));
        assert!(!s.ragged());
    }

    #[test]
    fn repeats_are_left_out_and_numbers_go_up() {
        let mut s = Stitcher::default();
        s.push(0, 6, &segs("a", 10, 13, 0));
        s.push(0, 6, &segs("a", 11, 15, 0));
        assert_eq!(uris(&s), ["https://a/10.ts", "https://a/11.ts", "https://a/12.ts", "https://a/13.ts", "https://a/14.ts"]);
        let text = s.render(false);
        assert!(text.contains("#EXT-X-MEDIA-SEQUENCE:0\n"));
        assert!(text.contains("#EXT-X-TARGETDURATION:6\n"));
        assert!(!text.contains("DISCONTINUITY\n"));
    }

    #[test]
    fn low_latency_lists_a_shorter_target() {
        let mut s = Stitcher::default();
        s.push(0, 6, &segs("a", 10, 13, 0));
        assert!(s.render(true).contains("#EXT-X-TARGETDURATION:3\n"));
        assert!(s.render(false).contains("#EXT-X-TARGETDURATION:6\n"));
        // Never under a longer segment, never over Twitch's own; the replay keeps Twitch's.
        let mut long = segs("a", 13, 15, 0);
        long[0].duration = 4.6;
        s.push(0, 6, &long);
        assert!(s.render(true).contains("#EXT-X-TARGETDURATION:5\n"));
        let mut longer = segs("a", 15, 16, 4000);
        longer[0].duration = 9.0;
        s.push(0, 6, &longer);
        assert!(s.render(true).contains("#EXT-X-TARGETDURATION:6\n"));
        assert_eq!(s.target(), 6);
    }

    #[test]
    fn v118_106_a_restart_twitch_marks_before_the_prefetch_is_listed_with_it() {
        // As on Twitch, 2026/12/25: the mark, the live sequence and the new init segment come before
        // the prefetch line; one poll later the same piece is a normal one with the same mark.
        let head = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-MEDIA-SEQUENCE:7\n#EXT-X-MAP:URI=\"old.mp4\"\n#EXT-X-PROGRAM-DATE-TIME:2026-10-09T12:00:00.000Z\n#EXTINF:2.000,live\na/7.mp4\n";
        let mark = "#EXT-X-DISCONTINUITY\n#EXT-X-TWITCH-LIVE-SEQUENCE:8\n#EXT-X-MAP:URI=\"new.mp4\"\n";
        let first = media::parse(&format!("{head}{mark}#EXT-X-TWITCH-PREFETCH:a/8.mp4\n#EXT-X-TWITCH-PREFETCH:a/9.mp4\n"));
        assert_eq!(first.prefetch.iter().map(|p| p.discontinuity).collect::<Vec<_>>(), [true, false]);
        let mut s = Stitcher::default();
        s.push(0, 6, &first.segments);
        s.push_prefetch(0, first.segments.last(), &first.prefetch);
        let was = s.render(true);
        assert!(was.contains("a/7.mp4\n#EXT-X-DISCONTINUITY\n#EXT-X-MAP:URI=\"new.mp4\"\n"), "{was}");
        assert_eq!(was.matches("DISCONTINUITY\n").count(), 1);
        assert!(!was.split("a/8.mp4").nth(1).unwrap().contains("MAP"), "the next one stays on it");
        // The finished one is a repeat: nothing listed changes.
        let then = media::parse(&format!("{head}{mark}#EXT-X-PROGRAM-DATE-TIME:2026-10-09T12:00:09.000Z\n#EXTINF:2.000,live\na/8.mp4\n#EXT-X-TWITCH-PREFETCH:a/9.mp4\n"));
        s.push(0, 6, &then.segments);
        assert_eq!(s.render(true), was);
    }

    #[test]
    fn switching_sources_picks_up_where_it_left_off() {
        let mut s = Stitcher::default();
        s.push(0, 6, &segs("main", 10, 13, 0));
        // The backup runs 300 ms behind and still lists what was already played.
        s.push(1, 6, &segs("backup", 8, 15, -300));
        assert_eq!(uris(&s)[3..], ["https://backup/13.ts", "https://backup/14.ts"]);
        assert!(s.window[3].discontinuity && !s.window[4].discontinuity);
        // Back to the stream: only what's after the backup's last segment.
        s.push(0, 6, &segs("main", 12, 17, 0));
        assert_eq!(uris(&s)[5..], ["https://main/15.ts", "https://main/16.ts"]);
        assert!(s.window[5].discontinuity);
        let text = s.render(false);
        assert_eq!(text.matches("#EXT-X-DISCONTINUITY\n").count(), 2);
    }

    #[test]
    fn switches_leaving_the_window_are_counted() {
        let mut s = Stitcher::default();
        s.push(0, 6, &segs("main", 0, 2, 0));
        s.push(1, 6, &segs("backup", 2, 4, 0));
        s.push(0, 6, &segs("main", 4, 4 + KEEP as u64, 0));
        let text = s.render(false);
        assert!(text.contains("#EXT-X-DISCONTINUITY-SEQUENCE:1\n"), "{text}");
        assert!(text.contains("#EXT-X-MEDIA-SEQUENCE:4\n"));
    }

    #[test]
    fn prefetched_segments_are_listed_once() {
        let mut s = Stitcher::default();
        let m = media::parse(LIVE);
        s.push(0, m.target_duration, &m.segments);
        s.push_prefetch(0, m.segments.last(), &m.prefetch);
        assert_eq!(s.window.len(), 4);
        assert_eq!(s.window[3].segment.time, Some(m.segments[1].time.unwrap() + 4000));
        // Next poll: the prefetched ones are real now, plus one new.
        let next = segs("edge.example/v1/segment", 102, 105, 0)
            .into_iter()
            .map(|mut x| {
                x.time = Some(m.segments[1].time.unwrap() + (x.seq as i64 - 101) * 2000);
                x
            })
            .collect::<Vec<_>>();
        s.push(0, 6, &next);
        assert_eq!(s.window.len(), 5);
        assert!(s.render(false).contains("#EXT-X-PROGRAM-DATE-TIME:2026-10-09T12:00:08.000Z\n#EXTINF:2.000,live\nhttps://edge.example/v1/segment/104.ts"));
    }

    #[test]
    fn prefetch_listed_again_keeps_the_stream_in_step() {
        // V103-03 Each poll lists the next two as prefetch; the second was prefetch last
        // time too. The stream stays 2 s a segment, in one piece.
        let mut s = Stitcher::default();
        let all = segs("edge", 0, 20, 0);
        let uri = |n: usize| all[n].uri.clone();
        for edge in 4..12 {
            s.push(0, 6, &all[edge - 4..=edge]);
            s.push_prefetch(0, Some(&all[edge]), &[uri(edge + 1), uri(edge + 2)].map(|uri| Prefetch { uri, discontinuity: false, map: None }));
        }
        let times: Vec<i64> = s.window.iter().filter_map(|o| o.segment.time).collect();
        assert!(times.windows(2).all(|w| w[1] - w[0] == 2000), "{times:?}");
        assert!(s.window.iter().all(|o| !o.discontinuity));
        assert_eq!(s.window.back().map(|o| o.segment.time), Some(all[13].time));
    }

    #[test]
    fn fmp4_init_segments_follow_switches() {
        let mut s = Stitcher::default();
        let mut a = segs("a", 0, 2, 0);
        for x in &mut a {
            x.map = Some("https://a/init.mp4".into());
        }
        let mut b = segs("b", 2, 3, 0);
        b[0].map = Some("https://b/init.mp4".into());
        s.push(0, 6, &a);
        s.push(1, 6, &b);
        let text = s.render(false);
        assert!(text.starts_with("#EXTM3U\n#EXT-X-VERSION:6\n"));
        assert_eq!(text.matches("#EXT-X-MAP:").count(), 2);
    }
}
