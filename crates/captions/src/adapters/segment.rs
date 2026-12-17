//! Buffer logic for a non-streaming model run on speech segments (no FFI here).
//!
//! The gate feeds one speech segment (pre-roll + speech + hangover); at the gate's end the
//! engine calls input-finished and the segment is decoded once. Optional partials re-decode
//! the whole segment every `partial_every` new samples (costly: off by default). A segment
//! longer than `max_len` is decoded and cut (endpoint), so the buffer stays bounded.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegConfig {
    /// Re-decode for a partial every this many new samples; 0 = finals only.
    pub partial_every: usize,
    /// Longest segment in samples before a forced cut.
    pub max_len: usize,
}

impl Default for SegConfig {
    fn default() -> Self {
        Self {
            partial_every: 0,
            max_len: 20 * 16_000,
        }
    }
}

#[derive(Debug, Default)]
pub struct Segment {
    buf: Vec<f32>,
    finished: bool,
    decoded_len: Option<usize>,
    text: String,
    cut: bool,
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

    pub fn ready(&self, c: &SegConfig) -> bool {
        let len = self.buf.len();
        if self.decoded_len == Some(len) {
            return false;
        }
        if self.finished || len >= c.max_len {
            return true;
        }
        c.partial_every > 0 && len >= self.decoded_len.unwrap_or(0) + c.partial_every
    }

    pub fn audio(&self) -> &[f32] {
        &self.buf
    }

    /// Stores the text of a decode over the whole buffer.
    pub fn set_text(&mut self, text: String, c: &SegConfig) {
        self.decoded_len = Some(self.buf.len());
        if self.buf.len() >= c.max_len {
            self.cut = true;
        }
        self.text = text;
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn endpoint(&self) -> bool {
        self.cut
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(partial_every: usize, max_len: usize) -> SegConfig {
        SegConfig {
            partial_every,
            max_len,
        }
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
        assert_eq!(s.audio().len(), 300, "no audio after finish");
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
        assert!(s.audio().is_empty());
        assert_eq!(s.text(), "");
        assert!(!s.endpoint());
        assert!(!s.ready(&c));
    }
}
