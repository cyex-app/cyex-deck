//! Streams' sound as they send it (AAC in ADTS frames), decoded here: on Linux the page can't
//! give the player's decoded sound, only the bytes hls.js put in the player.

use std::collections::HashMap;

use cyex_aac::{Block, Decoder};
use cyex_captions::{Generation, SessionId};

use crate::resample::{OUT_RATE, Resampler};

/// Samples per piece: what the page sends on Windows (150 ms). The speech gate decides per piece and
/// was tuned for this size.
const PIECE: usize = 2_400;
/// Sound that starts this far from where the last ended is a new piece, s.
const GAP: f64 = 0.05;

struct Lane {
    generation: Generation,
    decoder: Decoder,
    resampler: Option<Resampler>,
    /// Media time after the last sample.
    end: f64,
    /// Decoded, less than a piece yet.
    rest: Vec<i16>,
}

/// One decoder per session, from its first compressed frame to its close.
#[derive(Default)]
pub struct Lanes {
    lanes: HashMap<SessionId, Lane>,
    blocks: Vec<Block>,
}

impl Lanes {
    /// Decodes ADTS frames that start at `media_time`; `piece` gets each full piece of 16 kHz mono
    /// with the media time of its first sample.
    pub fn decode(&mut self, session: SessionId, generation: Generation, media_time: f64, adts: &[u8], mut piece: impl FnMut(f64, &[i16])) {
        let lane = self.lanes.entry(session).or_insert_with(|| Lane {
            generation,
            decoder: Decoder::new(),
            resampler: None,
            end: media_time,
            rest: Vec::new(),
        });
        if lane.generation != generation || (media_time - lane.end).abs() > GAP {
            lane.generation = generation;
            lane.decoder.reset();
            lane.resampler = None;
            lane.rest.clear();
        }
        self.blocks.clear();
        // What came before an error is good; nothing is played, so an error is only silence.
        let _ = lane.decoder.push(adts, 0, &mut self.blocks);
        let mut end = media_time;
        for b in self.blocks.drain(..) {
            let r = match &mut lane.resampler {
                Some(r) if r.rate() == b.rate => r,
                other => other.insert(Resampler::new(b.rate)),
            };
            let (stereo, _) = b.samples.as_chunks::<2>();
            end += stereo.len() as f64 / f64::from(b.rate.max(1));
            r.push(stereo.iter().map(|s| (s[0] + s[1]) / 2.0), &mut lane.rest);
            lane.decoder.recycle(b.samples);
        }
        lane.end = end;
        // The resampler holds back under 2 ms of the newest sound; the stamps count from the end.
        let start = end - lane.rest.len() as f64 / f64::from(OUT_RATE);
        let (pieces, _) = lane.rest.as_chunks::<PIECE>();
        for (i, p) in pieces.iter().enumerate() {
            piece((start + (i * PIECE) as f64 / f64::from(OUT_RATE)).max(0.0), p);
        }
        let used = pieces.len() * PIECE;
        lane.rest.drain(..used);
    }

    pub fn close(&mut self, session: SessionId) {
        self.lanes.remove(&session);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garbage_gives_nothing_and_a_session_goes_with_its_decoder() {
        let mut l = Lanes::default();
        l.decode(SessionId(1), Generation(1), 5.0, &[0xff; 300], |_, _| panic!("nothing in it"));
        assert_eq!(l.lanes.len(), 1);
        l.close(SessionId(1));
        assert!(l.lanes.is_empty());
    }

    /// ADTS frames of silence (48 kHz stereo, both channels zero).
    fn silence(frames: usize) -> Vec<u8> {
        // CPE, common window, long block, max_sfb 0, no stereo mask, two empty channels, end.
        let body = [0x21u8, 0x00, 0x49, 0x90, 0x02, 0x19, 0x00, 0x23, 0x80];
        let n = body.len() + 7;
        let head = [0xff, 0xf1, 0x4c, 0x80 | (n >> 11) as u8, (n >> 3) as u8, (n as u8 & 7) << 5 | 0x1f, 0xfc];
        [&head[..], &body[..]].concat().repeat(frames)
    }

    // However the frames come, the gate sees whole pieces one after the other.
    #[test]
    fn pieces_have_the_page_size_and_follow_each_other() {
        for per in [1, 7, 16] {
            let (mut l, mut got, mut frames) = (Lanes::default(), Vec::new(), 0);
            while frames < 480 {
                let t = 10.0 + frames as f64 * 1024.0 / 48_000.0;
                l.decode(SessionId(1), Generation(1), t, &silence(per), |t, p| got.push((t, p.len())));
                frames += per;
            }
            assert!(got.len() >= 67, "{per}: {}", got.len());
            for (i, (t, n)) in got.iter().enumerate() {
                assert_eq!(*n, PIECE);
                assert!((t - 10.0 - i as f64 * 0.15).abs() < 0.003, "{per}: piece {i} at {t}");
            }
            // A jump starts over: no piece spans it.
            let mut next = Vec::new();
            l.decode(SessionId(1), Generation(1), 90.0, &silence(8), |t, _| next.push(t));
            assert!(next.len() == 1 && (next[0] - 90.0).abs() < 0.003);
        }
    }
}
