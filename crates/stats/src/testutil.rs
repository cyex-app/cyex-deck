//! Test helpers: a temp folder, a store on a settable clock, reports.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use cyex_settings::schema::StatsSettings;

use crate::model::{WatchChannel, WatchClip, WatchKind, WatchReport, WatchVod};
use crate::store::Store;

/// 2026-12-13 08:00 UTC, a Sunday.
pub const T0: i64 = 1_797_148_800_000;
pub const MIN: i64 = 60_000;
pub const HOUR: i64 = 3_600_000;

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        static N: AtomicI64 = AtomicI64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("cyex-stats-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A store in `dir\stats` at UTC with a clock tests move.
pub fn store(dir: &TempDir) -> (Store, Arc<AtomicI64>) {
    store_at(dir, 0)
}

pub fn store_at(dir: &TempDir, offset_s: i32) -> (Store, Arc<AtomicI64>) {
    let clock = Arc::new(AtomicI64::new(T0 + HOUR));
    let c = clock.clone();
    let s = Store::new(dir.path().join("stats"), Box::new(move |_| offset_s), Box::new(move || c.load(Ordering::Relaxed)));
    (s, clock)
}

pub fn on() -> StatsSettings {
    StatsSettings { enabled: true, ..StatsSettings::default() }
}

pub fn chan(id: &str, login: &str) -> WatchChannel {
    WatchChannel { id: (!id.is_empty()).then(|| id.to_owned()), login: login.into(), name: login.to_uppercase(), avatar: Some(format!("https://a/{login}.png")) }
}

/// Live, stream started at T0 - 1 h; media seconds follow wall time.
pub fn live(id: &str, start: i64, end: i64) -> WatchReport {
    let started = T0 - HOUR;
    WatchReport {
        kind: WatchKind::Live,
        channel: chan(id, &format!("c{id}")),
        category: Some("Just Chatting".into()),
        start_ms: start,
        end_ms: end,
        from_s: Some((start - started) as f64 / 1000.0),
        to_s: Some((end - started) as f64 / 1000.0),
        started_at: Some(crate::keys::iso(started)),
        title: Some("Stream".into()),
        vod_id: None,
        vod: None,
        clip: None,
        uptime_s: Some((end - started) as f64 / 1000.0),
    }
}

pub fn vod(id: &str, vod_id: &str, kind: &str, published: i64, start: i64, end: i64, from: f64) -> WatchReport {
    WatchReport {
        kind: WatchKind::Vod,
        channel: chan(id, &format!("c{id}")),
        category: Some("Just Chatting".into()),
        start_ms: start,
        end_ms: end,
        from_s: Some(from),
        to_s: Some(from + (end - start) as f64 / 1000.0),
        started_at: None,
        title: None,
        vod_id: Some(vod_id.into()),
        vod: Some(WatchVod { kind: kind.into(), published_at: crate::keys::iso(published), length_s: 7_200, title: "Vod".into() }),
        clip: None,
        uptime_s: None,
    }
}

pub fn clip(login: &str, slug: &str, start: i64, end: i64, play: bool) -> WatchReport {
    WatchReport {
        kind: WatchKind::Clip,
        channel: chan("", login),
        category: Some("Chess".into()),
        start_ms: start,
        end_ms: end,
        from_s: Some(0.0),
        to_s: Some((end - start) as f64 / 1000.0),
        started_at: None,
        title: None,
        vod_id: None,
        vod: None,
        clip: Some(WatchClip { slug: slug.into(), title: "Clip".into(), length_s: 30.0, play }),
        uptime_s: None,
    }
}

/// Sends `[start, end)` in pieces of a minute, like a window would.
pub fn watch_minutes(s: &mut Store, make: impl Fn(i64, i64) -> WatchReport, start: i64, end: i64) {
    let mut t = start;
    while t < end {
        let e = (t + MIN).min(end);
        s.watch(&[make(t, e)], &on()).unwrap();
        t = e;
    }
}
