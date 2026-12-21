//! Sample WebKit's main thread only while its page misses watchdog probes.
//! /proc/<pid>/schedstat gives execution and runnable queue time in nanoseconds.
use std::time::Instant;

#[derive(Default)]
pub(super) struct Sample {
    previous: Option<(u32, Instant, u64, u64)>,
    note: String,
}

impl Sample {
    pub(super) const fn new() -> Self {
        Self {
            previous: None,
            note: String::new(),
        }
    }
    pub(super) fn observe(&mut self, pid: u32, at: Instant, state: char, sched: &str) {
        let mut fields = sched
            .split_whitespace()
            .take(2)
            .filter_map(|s| s.parse::<u64>().ok());
        let (Some(cpu), Some(queue)) = (fields.next(), fields.next()) else {
            *self = Self::default();
            return;
        };
        self.note.clear();
        if let Some((prev, start, c, q)) = self.previous.replace((pid, at, cpu, queue)) {
            let wall = at.saturating_duration_since(start).as_millis();
            if prev == pid && (1..=6000).contains(&wall) && cpu >= c && queue >= q {
                self.note = format!(
                    ", WebKit main thread {state} over {wall} ms: CPU {} ms, runnable wait {} ms",
                    (cpu - c) / 1_000_000,
                    (queue - q) / 1_000_000
                );
            }
        }
    }

    pub(super) fn note(&self, at: Instant) -> &str {
        if self
            .previous
            .is_some_and(|(_, last, _, _)| at.saturating_duration_since(last).as_secs() < 6)
        {
            &self.note
        } else {
            ""
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn renderer_samples_ignore_restarts_missing_data_and_idle_gaps() {
        let mut s = Sample::new();
        let t = Instant::now();
        let later = t + Duration::from_secs(2);
        s.observe(1, t, 'R', "1000000 1000000 3");
        s.observe(1, later, 'S', "9000000 4000000 30");
        assert!(s.note(later).contains("CPU 8 ms, runnable wait 3 ms"));
        assert!(s.note(later + Duration::from_secs(10)).is_empty());
        s.observe(2, later, 'R', "10000000 9000000 1");
        assert!(s.note(later).is_empty());
        s.observe(2, later, 'R', "");
        assert!(s.note(later).is_empty());
    }
}
