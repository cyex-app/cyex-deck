//! Buffer logic for a non-streaming model run on speech segments (no FFI here).
//!
//! The gate feeds one speech segment (pre-roll + speech + hangover); at the gate's end the
//! engine calls input-finished and the segment is decoded once. Optional partials re-decode
//! the whole segment every `partial_every` new samples (costly: off by default). A segment
//! longer than `max_len` is decoded and cut (endpoint), so the buffer stays bounded.
//!
//! Pass 5: with `cut_search` set, the cut goes at the quietest 100 ms of the last `cut_search`
//! samples (a pause between words, not mid-word), and the audio after it starts the next
//! segment. A shorter `max_len` then costs little accuracy and bounds both the re-decode work
//! (quadratic in the segment length) and the runtime's working memory (set by the longest input).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegConfig {
    /// Re-decode for a partial every this many new samples; 0 = finals only.
    pub partial_every: usize,
    /// Longest segment in samples before a forced cut.
    pub max_len: usize,
    /// Search the last this many samples for the quietest point to cut at; 0 = cut at `max_len`
    /// exactly and drop nothing (pass 1-4 behaviour).
    pub cut_search: usize,
    /// Once a segment is this long, partials come every `partial_late` samples instead (each
    /// re-decode reads the whole segment, so late ones cost the most); 0 = never.
    pub late_from: usize,
    pub partial_late: usize,
}

impl Default for SegConfig {
    fn default() -> Self {
        Self {
            partial_every: 0,
            max_len: 20 * 16_000,
            cut_search: 0,
            late_from: 0,
            partial_late: 0,
        }
    }
}

impl SegConfig {
    /// New samples between partial re-decodes for a segment of `len` samples.
    fn interval(&self, len: usize) -> usize {
        if self.late_from > 0 && self.partial_late > 0 && len >= self.late_from {
            self.partial_late
        } else {
            self.partial_every
        }
    }
}

/// Window and step of the quiet-point search (100 ms, 20 ms at 16 kHz).
const QUIET_WIN: usize = 1_600;
const QUIET_STEP: usize = 320;

#[derive(Debug, Default)]
pub struct Segment {
    buf: Vec<f32>,
    finished: bool,
    decoded_len: Option<usize>,
    text: String,
    cut: bool,
    /// Where the last forced cut went: audio from here on starts the next segment.
    carry_from: Option<usize>,
}

impl Segment {
    pub fn accept(&mut self, samples: &[f32]) {
        if !self.finished {
            self.buf.extend_from_slice(samples);
        }
    }

    pub fn finish(&mut self) {
        self.finished = true;
    }

    pub fn final_ready(&self, c: &SegConfig) -> bool {
        (self.finished || self.buf.len() >= c.max_len) && self.decoded_len != Some(self.buf.len())
    }

    pub fn ready(&self, c: &SegConfig) -> bool {
        let len = self.buf.len();
        if self.decoded_len == Some(len) {
            return false;
        }
        if self.finished || len >= c.max_len {
            return true;
        }
        c.partial_every > 0 && len >= self.decoded_len.unwrap_or(0) + c.interval(len)
    }

    /// The audio the next decode reads: everything, or up to the cut when one is due.
    pub fn audio(&self, c: &SegConfig) -> &[f32] {
        &self.buf[..self.cut_point(c)]
    }

    /// Where a decode of the buffer as it is now ends: the whole buffer unless a forced cut is
    /// due and a quiet-point search is set.
    fn cut_point(&self, c: &SegConfig) -> usize {
        let len = self.buf.len();
        if self.finished || len < c.max_len || c.cut_search == 0 || len < QUIET_WIN * 2 {
            return len;
        }
        // Never search the first half: the cut keeps at least half the segment.
        let from = len.saturating_sub(c.cut_search.min(len / 2)).max(QUIET_WIN);
        let mut best = (f32::MAX, len);
        let mut i = from;
        while i + QUIET_WIN <= len {
            let e: f32 = self.buf[i..i + QUIET_WIN].iter().map(|s| s * s).sum();
            if e < best.0 {
                best = (e, i + QUIET_WIN / 2);
            }
            i += QUIET_STEP;
        }
        best.1
    }

    /// Stores the text of a decode of `audio(c)`.
    pub fn set_text(&mut self, text: String, c: &SegConfig) {
        self.decoded_len = Some(self.buf.len());
        if self.buf.len() >= c.max_len {
            self.cut = true;
            self.carry_from = Some(self.cut_point(c)).filter(|&p| p < self.buf.len());
        }
        self.text = text;
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn endpoint(&self) -> bool {
        self.cut
    }

    /// Clears everything; after a quiet-point cut the audio past the cut stays as the start of
    /// the next segment.
    pub fn reset(&mut self) {
        let mut buf = std::mem::take(&mut self.buf);
        match self.carry_from.take() {
            Some(p) if self.cut => {
                buf.drain(..p);
            }
            _ => buf.clear(),
        }
        *self = Self { buf, ..Self::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(partial_every: usize, max_len: usize) -> SegConfig {
        SegConfig {
            partial_every,
            max_len,
            cut_search: 0,
            late_from: 0,
            partial_late: 0,
        }
    }

    /// G9 (pass 5): partials every `partial_every` until the segment reaches `late_from`, then
    /// every `partial_late`.
    #[test]
    fn g9_late_partials() {
        let c = SegConfig {
            partial_every: 100,
            max_len: 10_000,
            cut_search: 0,
            late_from: 400,
            partial_late: 200,
        };
        let mut s = Segment::default();
        let mut at = Vec::new();
        for i in 1..=10 {
            s.accept(&[0.1; 100]);
            if s.ready(&c) {
                s.set_text(String::new(), &c);
                at.push(i * 100);
            }
        }
        assert_eq!(at, [100, 200, 300, 500, 700, 900]);
    }

    /// G8 (pass 5): a forced cut with a quiet-point search goes at the pause, decodes only the
    /// audio before it, and the audio after it starts the next segment.
    #[test]
    fn g8_quiet_point_cut() {
        let c = SegConfig {
            partial_every: 0,
            max_len: 20_000,
            cut_search: 8_000,
            late_from: 0,
            partial_late: 0,
        };
        let mut s = Segment::default();
        // 15.000 loud, 2.000 quiet (the pause, centre 16.000), 3.000 loud.
        s.accept(&[0.5; 15_000]);
        s.accept(&[0.0001; 2_000]);
        assert!(!s.ready(&c));
        s.accept(&[0.5; 3_000]);
        assert!(s.ready(&c));
        let cut = s.audio(&c).len();
        assert!((15_000..=17_000).contains(&cut), "cut in the pause, got {cut}");
        s.set_text("head".into(), &c);
        assert!(s.endpoint());
        s.reset();
        assert_eq!(s.audio(&c).len(), 20_000 - cut, "the tail starts the next segment");
        assert!(!s.endpoint());
        assert_eq!(s.text(), "");
        // Finished input is never cut: everything is decoded.
        let mut f = Segment::default();
        f.accept(&[0.5; 21_000]);
        f.finish();
        assert_eq!(f.audio(&c).len(), 21_000);
        // No search: cut exactly at the end, nothing carried (pass 1-4 behaviour).
        let h = cfg(0, 20_000);
        let mut g = Segment::default();
        g.accept(&[0.5; 15_000]);
        g.accept(&[0.0001; 2_000]);
        g.accept(&[0.5; 3_000]);
        assert_eq!(g.audio(&h).len(), 20_000);
        g.set_text("all".into(), &h);
        g.reset();
        assert!(g.audio(&h).is_empty());
    }

    /// G1: with partials off nothing is ready before input-finished.
    #[test]
    fn g1_not_ready_before_finish() {
        let c = cfg(0, 1_000);
        let mut s = Segment::default();
        for _ in 0..9 {
            s.accept(&[0.1; 100]);
            assert!(!s.ready(&c));
        }
    }

    /// G2: input-finished makes exactly one decode; the text stays until reset.
    #[test]
    fn g2_one_decode_after_finish() {
        let c = cfg(0, 1_000);
        let mut s = Segment::default();
        s.accept(&[0.1; 300]);
        s.finish();
        s.accept(&[0.1; 300]);
        assert_eq!(s.audio(&c).len(), 300, "no audio after finish");
        assert!(s.ready(&c));
        s.set_text("hi".into(), &c);
        assert!(!s.ready(&c));
        assert_eq!(s.text(), "hi");
        assert!(!s.endpoint());
    }

    /// G3: partials every N new samples, never twice for the same length.
    #[test]
    fn g3_partial_interval() {
        let c = cfg(250, 10_000);
        let mut s = Segment::default();
        s.accept(&[0.1; 200]);
        assert!(!s.ready(&c));
        s.accept(&[0.1; 100]);
        assert!(s.ready(&c));
        s.set_text("a".into(), &c);
        assert!(!s.ready(&c));
        s.accept(&[0.1; 200]);
        assert!(!s.ready(&c));
        s.accept(&[0.1; 100]);
        assert!(s.ready(&c));
    }

    #[test]
    fn hidden_segments_wait_for_silence_or_a_forced_cut() {
        let c = cfg(100, 500);
        let mut s = Segment::default();
        s.accept(&[0.1; 100]);
        assert!(s.ready(&c));
        assert!(!s.final_ready(&c));
        s.finish();
        assert!(s.final_ready(&c));
        s.set_text("final".into(), &c);
        assert!(!s.final_ready(&c));
        s.reset();
        s.accept(&[0.1; 500]);
        assert!(s.final_ready(&c));
    }

    /// G4: a segment reaching max length is decoded and marked as an endpoint.
    #[test]
    fn g4_forced_cut() {
        let c = cfg(0, 500);
        let mut s = Segment::default();
        s.accept(&[0.1; 499]);
        assert!(!s.ready(&c));
        s.accept(&[0.1; 1]);
        assert!(s.ready(&c));
        s.set_text("long".into(), &c);
        assert!(s.endpoint());
    }

    /// G5: reset clears buffer, text and flags.
    #[test]
    fn g5_reset() {
        let c = cfg(0, 500);
        let mut s = Segment::default();
        s.accept(&[0.1; 600]);
        s.finish();
        s.set_text("x".into(), &c);
        s.reset();
        assert!(s.audio(&c).is_empty());
        assert_eq!(s.text(), "");
        assert!(!s.endpoint());
        assert!(!s.ready(&c));
    }
}
