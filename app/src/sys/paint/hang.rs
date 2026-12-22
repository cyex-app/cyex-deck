//! Sample the main threads of WebKit's web processes only while a page misses watchdog probes.
//! /proc/<pid>/schedstat gives execution and runnable queue time in nanoseconds.
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// A sample older than this says nothing about the hang going on now.
const FRESH: Duration = Duration::from_secs(6);

#[derive(Default)]
pub(super) struct Sample {
    /// By process: windows may run in several, and any of them may be the stuck one.
    processes: BTreeMap<u32, Process>,
}

struct Process {
    at: Instant,
    cpu: u64,
    queue: u64,
    note: String,
}

impl Sample {
    pub(super) const fn new() -> Self {
        Self {
            processes: BTreeMap::new(),
        }
    }
    pub(super) fn observe(&mut self, pid: u32, at: Instant, state: char, sched: &str) {
        let mut fields = sched
            .split_whitespace()
            .take(2)
            .filter_map(|s| s.parse::<u64>().ok());
        let (Some(cpu), Some(queue)) = (fields.next(), fields.next()) else {
            self.processes.remove(&pid);
            return;
        };
        self.processes.retain(|_, p| at.saturating_duration_since(p.at) <= FRESH);
        let note = self.processes.get(&pid).and_then(|p| {
            let wall = at.saturating_duration_since(p.at).as_millis();
            (wall > 0 && cpu >= p.cpu && queue >= p.queue).then(|| {
                format!(
                    ", WebKit main thread {state} over {wall} ms: CPU {} ms, runnable wait {} ms",
                    (cpu - p.cpu) / 1_000_000,
                    (queue - p.queue) / 1_000_000
                )
            })
        });
        self.processes.insert(pid, Process { at, cpu, queue, note: note.unwrap_or_default() });
    }

    pub(super) fn note(&self, at: Instant) -> String {
        let fresh = self.processes.values().filter(|p| at.saturating_duration_since(p.at) < FRESH);
        fresh.map(|p| p.note.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renderer_samples_ignore_restarts_missing_data_and_idle_gaps() {
        let mut s = Sample::new();
        let t = Instant::now();
        let later = t + Duration::from_secs(2);
        s.observe(1, t, 'R', "1000000 1000000 3");
        s.observe(1, later, 'S', "9000000 4000000 30");
        assert!(s.note(later).contains("CPU 8 ms, runnable wait 3 ms"));
        assert!(s.note(later + Duration::from_secs(10)).is_empty());
        // A new process has nothing to compare with yet, and one without numbers is dropped.
        let much_later = later + Duration::from_secs(10);
        s.observe(2, much_later, 'R', "10000000 9000000 1");
        assert!(s.note(much_later).is_empty());
        s.observe(2, much_later, 'R', "");
        assert!(s.note(much_later).is_empty() && s.processes.is_empty());
    }

    #[test]
    fn two_web_processes_sampled_in_turn_both_show() {
        let mut s = Sample::new();
        let t = Instant::now();
        let later = t + Duration::from_secs(1);
        s.observe(1, t, 'S', "1000000 0 1");
        s.observe(2, t, 'R', "1000000 0 1");
        s.observe(1, later, 'S', "2000000 0 2");
        s.observe(2, later, 'R', "991000000 5000000 2");
        let note = s.note(later);
        assert!(note.contains("S over 1000 ms: CPU 1 ms"), "{note}");
        assert!(note.contains("R over 1000 ms: CPU 990 ms, runnable wait 5 ms"), "{note}");
    }
}
