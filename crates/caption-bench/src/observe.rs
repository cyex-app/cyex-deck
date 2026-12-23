//! What pass 6 reads from an isolated run besides the V1 result (`caption-bench worker
//! --observe FILE [--trim 1]`): a digest of every caption event, the working set, and what stays
//! after the last session, without or with the heap trim, and how long the next load takes.

use std::time::{Duration, Instant};

use cyex_captions::{Generation, SessionId};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::metrics::{self, Counts};
use crate::run::{self, Backend, Item, MultiResult, Opts};
use crate::sys;

#[derive(Default)]
pub struct Observe {
    /// Trim the process heaps once the model is dropped.
    pub trim: bool,
    pub trim_s: Option<f64>,
    pub ws_before: u64,
    pub ws_peak: u64,
    all: Sha256,
    /// Fixture id -> digest of its events.
    fixtures: Vec<(String, String)>,
    words: Counts,
    /// 5 s after the last session: private bytes and working set over the start.
    left: Option<(i64, i64)>,
    reload_s: f64,
}

/// One event: local audio time, wall time (not hashed), final, text.
type Event = (f64, f64, bool, String);

fn feed(h: &mut Sha256, id: &str, events: &[Event]) {
    h.update(id.as_bytes());
    for (t, _, last, text) in events {
        h.update(t.to_le_bytes());
        h.update([u8::from(*last)]);
        h.update(text.as_bytes());
        h.update([0]);
    }
}

fn hex(h: Sha256) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

impl Observe {
    pub fn fixture(&mut self, id: &str, events: &[Event]) {
        feed(&mut self.all, id, events);
        let mut one = Sha256::new();
        feed(&mut one, id, events);
        self.fixtures.push((id.to_owned(), hex(one)));
    }

    pub fn score(&mut self, items: &[Item], hyps: &[(String, String)], cer: bool) {
        for (id, hyp) in hyps {
            if let Some(i) = items.iter().find(|i| i.id == *id) {
                self.words.add(metrics::align(&run::tokens(&i.text, cer), &run::tokens(hyp, cer)).0);
            }
        }
    }

    /// Called 2 s after the model was dropped: reads what is left at 5 s, then times a new load.
    pub fn after(&mut self, b: &Backend, o: Opts, before: sys::Mem) -> Result<(), String> {
        std::thread::sleep(Duration::from_secs(3));
        let m = sys::mem();
        self.left = Some((
            m.private as i64 - before.private as i64,
            m.working_set as i64 - before.working_set as i64,
        ));
        let t = Instant::now();
        let mut e = run::make_engine(b, o)?;
        e.add_session(SessionId(1), Generation(0)).map_err(|x| x.to_string())?;
        self.reload_s = t.elapsed().as_secs_f64();
        Ok(())
    }

    pub fn json(&self, m: &MultiResult) -> Value {
        let mb = |b: f64| (b / 1e4).round() / 100.0;
        let n = m.streams as f64;
        let ws = self.ws_peak.saturating_sub(self.ws_before) as f64;
        let cores = std::thread::available_parallelism().map_or(1, |c| c.get()) as f64;
        json!({
            "streams": m.streams,
            "fixtures": self.fixtures.len(),
            "trace": hex(self.all.clone()),
            "wer": (self.words.rate() * 1e6).round() / 1e6,
            "dropped": m.dropped_samples,
            "ws_mb": mb(ws),
            "ws_mb_per_stream": mb(ws / n),
            "private_mb": mb(m.incremental_private_mib * sys::MIB),
            "cpu_pct_per_stream": m.cpu_per_audio_s / cores * 100.0,
            "cpu_s": m.cpu_s,
            "wall_s": m.wall_s,
            "load_s": m.load_s,
            "retained_2s_mib": m.retained_private_mib,
            "left_5s_private_mib": self.left.map(|l| l.0 as f64 / sys::MIB),
            "left_5s_ws_mib": self.left.map(|l| l.1 as f64 / sys::MIB),
            "trim_s": self.trim_s,
            "reload_s": self.reload_s,
            "per_fixture": self.fixtures.iter().cloned().collect::<std::collections::BTreeMap<_, _>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The digest covers time, kind and text, and not how long a step took.
    #[test]
    fn digest_covers_what_the_viewer_gets() {
        let one = |t: f64, wall: f64, last: bool, text: &str| {
            let mut o = Observe::default();
            o.fixture("a", &[(t, wall, last, text.to_owned())]);
            hex(o.all)
        };
        let base = one(1.0, 0.1, false, "hi");
        assert_eq!(base, one(1.0, 0.9, false, "hi"));
        for other in [one(1.1, 0.1, false, "hi"), one(1.0, 0.1, true, "hi"), one(1.0, 0.1, false, "ho")] {
            assert_ne!(base, other);
        }
    }
}
