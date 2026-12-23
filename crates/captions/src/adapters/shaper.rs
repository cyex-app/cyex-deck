//! Stream-start shaping around any backend.
//!
//! A fresh (or reset) recognition stream has no left context. Two optional treatments:
//! a primer of `primer_samples` digital-silence samples fed once when the stream starts,
//! and a linear fade-in over the first `fade_samples` samples of real audio (so a pre-roll
//! that starts mid-noise does not begin with a click). Both 0 = exact passthrough.

use crate::backend::{BackendError, RecognitionBackend, SpeechDetector};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShapeConfig {
    pub primer_samples: usize,
    pub fade_samples: usize,
}

pub struct Shaped<B> {
    inner: B,
    cfg: ShapeConfig,
    zeros: Vec<f32>,
}

pub struct ShapedStream<S> {
    inner: S,
    /// Samples of real audio already faded in since the stream (re)started.
    faded: usize,
}

/// Applies the fade-in to `v`, where `done` samples of the fade already passed. Sample k
/// of the fade gets gain (k + 1) / n. Returns the new `done`.
pub fn fade_in(v: &mut [f32], done: usize, n: usize) -> usize {
    let mut k = done;
    for s in v.iter_mut() {
        if k >= n {
            break;
        }
        *s *= (k + 1) as f32 / n as f32;
        k += 1;
    }
    k.max(done)
}

impl<B: RecognitionBackend> Shaped<B> {
    pub fn new(inner: B, cfg: ShapeConfig) -> Self {
        Self {
            zeros: vec![0.0; cfg.primer_samples],
            inner,
            cfg,
        }
    }

    pub fn inner(&self) -> &B {
        &self.inner
    }

    fn prime(&self, s: &mut B::Stream) {
        if !self.zeros.is_empty() {
            self.inner.accept(s, &self.zeros);
        }
    }
}

impl<B: RecognitionBackend> RecognitionBackend for Shaped<B> {
    type Stream = ShapedStream<B::Stream>;

    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    fn new_stream(&self) -> Result<Self::Stream, BackendError> {
        let mut inner = self.inner.new_stream()?;
        self.prime(&mut inner);
        Ok(ShapedStream { inner, faded: 0 })
    }

    fn accept(&self, st: &mut Self::Stream, samples: &[f32]) {
        let n = self.cfg.fade_samples;
        if st.faded < n && !samples.is_empty() {
            let mut v = samples.to_vec();
            st.faded = fade_in(&mut v, st.faded, n);
            self.inner.accept(&mut st.inner, &v);
        } else {
            self.inner.accept(&mut st.inner, samples);
        }
    }

    fn input_finished(&self, st: &mut Self::Stream) {
        self.inner.input_finished(&mut st.inner);
    }

    fn is_ready(&self, st: &Self::Stream) -> bool {
        self.inner.is_ready(&st.inner)
    }

    fn decode(&self, streams: &mut [&mut Self::Stream]) {
        let mut v: Vec<&mut B::Stream> = streams.iter_mut().map(|s| &mut s.inner).collect();
        self.inner.decode(&mut v);
    }

    fn text(&self, st: &Self::Stream) -> String {
        self.inner.text(&st.inner)
    }

    fn is_endpoint(&self, st: &Self::Stream) -> bool {
        self.inner.is_endpoint(&st.inner)
    }

    fn reset(&self, st: &mut Self::Stream) {
        self.inner.reset(&mut st.inner);
        st.faded = 0;
        self.prime(&mut st.inner);
    }

    fn speech_detector(&self) -> Result<Box<dyn SpeechDetector>, BackendError> {
        self.inner.speech_detector()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records every accept call per stream.
    #[derive(Default)]
    struct Rec {
        log: RefCell<Vec<(u32, Vec<f32>)>>,
        next: RefCell<u32>,
    }
    struct St(u32);

    impl RecognitionBackend for Rec {
        type Stream = St;
        fn sample_rate(&self) -> u32 {
            16_000
        }
        fn new_stream(&self) -> Result<St, BackendError> {
            let mut n = self.next.borrow_mut();
            *n += 1;
            Ok(St(*n))
        }
        fn accept(&self, s: &mut St, v: &[f32]) {
            self.log.borrow_mut().push((s.0, v.to_vec()));
        }
        fn input_finished(&self, _: &mut St) {}
        fn is_ready(&self, _: &St) -> bool {
            false
        }
        fn decode(&self, _: &mut [&mut St]) {}
        fn text(&self, _: &St) -> String {
            String::new()
        }
        fn is_endpoint(&self, _: &St) -> bool {
            false
        }
        fn reset(&self, _: &mut St) {}
        fn speech_detector(&self) -> Result<Box<dyn SpeechDetector>, BackendError> {
            Err(BackendError::Stream)
        }
    }

    fn shaped(primer: usize, fade: usize) -> Shaped<Rec> {
        Shaped::new(
            Rec::default(),
            ShapeConfig {
                primer_samples: primer,
                fade_samples: fade,
            },
        )
    }

    /// S1: the primer is fed once per new stream and once per reset, before any audio.
    #[test]
    fn s1_primer_once_per_start_and_reset() {
        let b = shaped(5, 0);
        let mut s = b.new_stream().unwrap();
        b.accept(&mut s, &[1.0; 3]);
        b.reset(&mut s);
        b.accept(&mut s, &[1.0; 3]);
        let log = b.inner().log.borrow();
        let lens: Vec<(usize, f32)> = log.iter().map(|(_, v)| (v.len(), v[0])).collect();
        assert_eq!(lens, vec![(5, 0.0), (3, 1.0), (5, 0.0), (3, 1.0)]);
    }

    /// S2: the fade ramps (k+1)/n over n samples, then audio passes untouched.
    #[test]
    fn s2_fade_ramps_then_passes() {
        let b = shaped(0, 4);
        let mut s = b.new_stream().unwrap();
        b.accept(&mut s, &[1.0; 6]);
        b.accept(&mut s, &[1.0; 2]);
        let log = b.inner().log.borrow();
        assert_eq!(log[0].1, vec![0.25, 0.5, 0.75, 1.0, 1.0, 1.0]);
        assert_eq!(log[1].1, vec![1.0, 1.0]);
    }

    /// S3: primer 0 and fade 0 are an exact passthrough.
    #[test]
    fn s3_zero_config_is_passthrough() {
        let b = shaped(0, 0);
        let mut s = b.new_stream().unwrap();
        let x = [0.3, -0.2, 0.9];
        b.accept(&mut s, &x);
        b.reset(&mut s);
        b.accept(&mut s, &x);
        let log = b.inner().log.borrow();
        assert_eq!(log.len(), 2);
        assert!(log.iter().all(|(_, v)| v == &x));
    }

    /// S4: the fade continues across chunk boundaries and restarts after a reset.
    #[test]
    fn s4_fade_spans_chunks_and_restarts() {
        let b = shaped(0, 4);
        let mut s = b.new_stream().unwrap();
        b.accept(&mut s, &[1.0; 2]);
        b.accept(&mut s, &[1.0; 3]);
        b.reset(&mut s);
        b.accept(&mut s, &[1.0; 1]);
        let log = b.inner().log.borrow();
        assert_eq!(log[0].1, vec![0.25, 0.5]);
        assert_eq!(log[1].1, vec![0.75, 1.0, 1.0]);
        assert_eq!(log[2].1, vec![0.25]);
    }
}
