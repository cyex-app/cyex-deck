use std::collections::HashMap;
use std::sync::atomic::Ordering;

use crate::model::{WatchKind, WatchRange};
use crate::testutil::*;

#[test]
fn overview_buckets_local_hours_and_days() {
    let dir = TempDir::new("q-overview");
    // UTC+1: T0 (08:00 UTC Sunday) is 09:00 local.
    let (mut s, clock) = store_at(&dir, 3600);
    clock.store(T0 + 3 * HOUR, Ordering::Relaxed);
    watch_minutes(&mut s, |a, b| live("1", a, b), T0, T0 + 30 * MIN);
    watch_minutes(&mut s, |a, b| live("2", a, b), T0 + HOUR, T0 + 2 * HOUR);
    let o = s.overview(&WatchRange::Days7);
    assert_eq!(o.range_secs, 90 * 60);
    assert_eq!(o.heat.len(), 168);
    // Sunday is row 6.
    assert_eq!(o.heat[6 * 24 + 9], 30 * 60);
    assert_eq!(o.heat[6 * 24 + 10], 60 * 60);
    assert_eq!(o.channels[0].key, "2");
    assert_eq!(o.channels[0].days, 1);
    assert_eq!(o.categories[0].name.as_deref(), Some("Just Chatting"));
    assert_eq!(o.categories[0].channels, 2);
    assert_eq!(o.days.len(), 1);
    assert_eq!((o.days[0].day.as_str(), o.days[0].channels.len(), o.days[0].more), ("2026-12-13", 2, 0));
    assert_eq!(o.totals.today, 90 * 60);
    assert_eq!(o.totals.all, 90 * 60);
}

#[test]
fn a_piece_over_local_midnight_splits_between_days() {
    let dir = TempDir::new("q-midnight");
    let (mut s, clock) = store(&dir);
    let night = T0 + 15 * HOUR + 50 * MIN; // 23:50 UTC
    clock.store(night + 2 * HOUR, Ordering::Relaxed);
    watch_minutes(&mut s, |a, b| live("1", a, b), night, night + 20 * MIN);
    let h = s.history("2026-12");
    assert_eq!(h.iter().map(|d| (d.day.as_str(), d.secs)).collect::<Vec<_>>(), vec![("2026-12-14", 600), ("2026-12-13", 600)]);
    let day = s.day("2026-12-14").unwrap();
    assert_eq!(day.secs, 600);
    assert_eq!(day.groups[0].secs, 600);
    assert!(s.day("2026-12-01").is_none());
    assert!(s.history("2026-11").is_empty());
}

#[test]
fn channel_page_adds_up_kinds_months_and_stretches() {
    let dir = TempDir::new("q-channel");
    let (mut s, clock) = store(&dir);
    clock.store(T0 + 5 * HOUR, Ordering::Relaxed);
    watch_minutes(&mut s, |a, b| live("1", a, b), T0, T0 + HOUR);
    watch_minutes(&mut s, |a, b| vod("1", "77", "upload", T0, a, b, 0.0), T0 + 2 * HOUR, T0 + 2 * HOUR + 10 * MIN);
    s.chat_sent("55", "1", &[]);
    let logins: HashMap<String, String> = [("55".to_owned(), "me".to_owned())].into_iter().collect();
    let p = s.channel("1", &WatchRange::Days30, &logins).unwrap();
    assert_eq!((p.all_secs, p.range_secs, p.live_secs, p.vod_secs, p.clip_secs), (4_200, 4_200, 3_600, 600, 0));
    assert_eq!(p.longest.unwrap().secs, 3_600);
    assert_eq!(p.first_day.as_deref(), Some("2026-12-13"));
    assert_eq!(p.months.len(), 12);
    assert_eq!(p.months.last().unwrap().secs, 4_200);
    assert_eq!(p.streams.len(), 2);
    assert_eq!(p.chat[0].messages, 1);
    assert_eq!(p.row.name, "C1");
    assert!(s.channel("999", &WatchRange::All, &logins).is_none());
}

#[test]
fn category_page_and_no_category() {
    let dir = TempDir::new("q-category");
    let (mut s, _) = store(&dir);
    watch_minutes(&mut s, |a, b| live("1", a, b), T0, T0 + 10 * MIN);
    let mut r = live("2", T0, T0 + MIN);
    r.category = None;
    s.watch(&[r], &on()).unwrap();
    let rows = s.categories(&WatchRange::Today);
    assert_eq!(rows.len(), 2);
    let c = s.category(Some("Just Chatting"), &WatchRange::Today).unwrap();
    assert_eq!((c.all_secs, c.row.secs, c.channels.len()), (600, 600, 1));
    let none = s.category(None, &WatchRange::Today).unwrap();
    assert_eq!(none.row.secs, 60);
    assert!(s.category(Some("Chess"), &WatchRange::Today).is_none());
}

#[test]
fn ranges_cover_their_local_days() {
    let dir = TempDir::new("q-ranges");
    let (mut s, clock) = store(&dir);
    let old = T0 - 10 * 24 * HOUR;
    clock.store(T0 + HOUR, Ordering::Relaxed);
    s.watch(&[live("1", old, old + MIN)], &on()).unwrap();
    s.watch(&[live("1", T0, T0 + MIN)], &on()).unwrap();
    assert_eq!(s.overview(&WatchRange::Days7).range_secs, 60);
    assert_eq!(s.overview(&WatchRange::Days30).range_secs, 120);
    let o = s.overview(&WatchRange::Days { from: "2026-12-03".into(), to: "2026-12-03".into() });
    assert_eq!(o.range_secs, 60);
    assert_eq!((o.totals.days7, o.totals.days30, o.totals.year), (60, 120, 120));
    let page = s.streams(Some("1"), crate::model::WatchStreamSort::MostWatched, 0, 1);
    assert_eq!((page.total, page.rows.len()), (1, 1));
    let day = s.day("2026-12-13").unwrap();
    assert_eq!(day.pieces[0].kind, WatchKind::Live);
}
