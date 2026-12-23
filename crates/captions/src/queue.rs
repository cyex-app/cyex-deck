//! Bounded per-session audio queue between the capture side and the worker.
//!
//! When the worker falls behind, the oldest chunks are dropped (last resort, spec
//! 10.9) and counted, so the backlog can never grow without limit.

use std::collections::VecDeque;

#[derive(Debug)]
pub struct Chunk {
    pub samples: Vec<f32>,
    /// Media time of the first sample (s), as the capture side reported it.
    pub media_time: f64,
}

#[derive(Debug)]
pub struct BoundedQueue {
    chunks: VecDeque<Chunk>,
    len: usize,
    cap: usize,
    pub dropped_samples: u64,
}

impl BoundedQueue {
    /// `cap` in samples.
    pub fn new(cap: usize) -> Self {
        Self {
            chunks: VecDeque::new(),
            len: 0,
            cap,
            dropped_samples: 0,
        }
    }

    pub fn push(&mut self, c: Chunk) {
        self.len += c.samples.len();
        self.chunks.push_back(c);
        while self.len > self.cap {
            match self.chunks.pop_front() {
                Some(old) => {
                    self.len -= old.samples.len();
                    self.dropped_samples += old.samples.len() as u64;
                }
                None => break,
            }
        }
    }

    pub fn pop(&mut self) -> Option<Chunk> {
        let c = self.chunks.pop_front()?;
        self.len -= c.samples.len();
        Some(c)
    }

    /// Queued samples.
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    pub fn clear(&mut self) {
        self.chunks.clear();
        self.len = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(n: usize, t: f64) -> Chunk {
        Chunk {
            samples: vec![0.0; n],
            media_time: t,
        }
    }

    #[test]
    fn push_beyond_capacity_drops_oldest_and_counts() {
        let mut q = BoundedQueue::new(250);
        for i in 0..10 {
            q.push(c(100, f64::from(i)));
            assert!(q.len() <= 250);
        }
        assert_eq!(q.len(), 200);
        assert_eq!(q.dropped_samples, 800);
        assert_eq!(q.pop().unwrap().media_time, 8.0);
    }

    #[test]
    fn pop_is_fifo() {
        let mut q = BoundedQueue::new(1_000);
        q.push(c(1, 1.0));
        q.push(c(1, 2.0));
        assert_eq!(q.pop().unwrap().media_time, 1.0);
        assert_eq!(q.pop().unwrap().media_time, 2.0);
        assert!(q.pop().is_none());
    }
}
