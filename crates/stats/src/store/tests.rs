use std::fs;
use std::sync::atomic::Ordering;

use cyex_settings::schema::KeepFor;

use super::*;
use crate::model::{WatchDelete, WatchRange, WatchStreamSort};
use crate::testutil::*;

fn watch_file(s: &Store, month: &str) -> String {
    fs::read_to_string(s.paths.watch(month)).unwrap_or_default()
}

#[test]
fn round_trip_with_header_and_version() {
    let dir = TempDir::new("roundtrip");
    let (mut s, _) = store(&dir);
    s.watch(&[live("1", T0, T0 + MIN)], &on()).unwrap();
    s.flush().unwrap();
    let text = watch_file(&s, "2026-12");
    let first = text.lines().next().unwrap();
    assert_eq!(first, r#"{"cyex":"stats-watch","v":1,"month":"2026-12"}"#);
    assert_eq!(text.lines().count(), 2);
    let meta = fs::read_to_string(s.paths.file(files::META)).unwrap();
    assert_eq!(meta, r#"{"v":1,"since":"2026-12-13","last":"2026-12"}"#);
    // A fresh run reads the same.
    let (mut again, _) = store(&dir);
    assert_eq!(again.overview(&WatchRange::Today).totals.all, 60);
    assert_eq!(again.channels(&WatchRange::All)[0].name, "C1");
}

#[test]
fn half_last_line_and_bad_middle_line_are_skipped() {
    let dir = TempDir::new("halfline");
    let (mut s, _) = store(&dir);
    s.watch(&[live("1", T0, T0 + MIN)], &on()).unwrap();
    let path = s.paths.watch("2026-12");
    let mut text = fs::read_to_string(&path).unwrap();
    text.push_str("not json\n");
    text.push_str(&serde_json::to_string(&Piece { s: T0 + MIN, e: T0 + 2 * MIN, ..rules_piece() }).unwrap());
    text.push_str("\n{\"s\":176561");
    fs::write(&path, text).unwrap();
    // The next append closes the half line first.
    s.watch(&[live("1", T0 + 2 * MIN, T0 + 3 * MIN)], &on()).unwrap();
    let (mut again, _) = store(&dir);
    assert_eq!(again.overview(&WatchRange::Today).range_secs, 180);
    assert_eq!(again.status(true).unreadable, 2);
}

fn rules_piece() -> Piece {
    Piece { s: T0, e: T0 + MIN, k: WatchKind::Live, c: "1".into(), g: Some("Just Chatting".into()), t: "1:1797145200".into(), a: None, b: None }
}

#[test]
fn a_newer_version_is_left_alone() {
    let dir = TempDir::new("newer");
    let (mut s, _) = store(&dir);
    let path = s.paths.watch("2026-12");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let newer = "{\"cyex\":\"stats-watch\",\"v\":9,\"month\":\"2026-12\"}\n{\"whatever\":1}\n";
    fs::write(&path, newer).unwrap();
    s.watch(&[live("1", T0, T0 + MIN)], &on()).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), newer);
    assert_eq!(s.overview(&WatchRange::Today).range_secs, 0);
    // V115-ST2 Never written, so never counted in memory either.
    assert_eq!(s.overview(&WatchRange::Today).totals.all, 0);
    assert!(s.streams(None, WatchStreamSort::Newest, 0, 10).rows.iter().all(|r| r.secs == 0));
    let names = s.paths.file(files::NAMES);
    fs::write(&names, r#"{"v":9,"channels":{}}"#).unwrap();
    let (mut again, _) = store(&dir);
    again.watch(&[live("2", T0, T0 + MIN)], &on()).unwrap();
    again.flush().unwrap();
    assert_eq!(fs::read_to_string(&names).unwrap(), r#"{"v":9,"channels":{}}"#);
}

#[test]
fn a_broken_file_is_restored_from_backup() {
    let dir = TempDir::new("restore");
    let (mut s, clock) = store(&dir);
    s.watch(&[live("1", T0, T0 + MIN)], &on()).unwrap();
    s.flush().unwrap();
    // Next day: the first write copies yesterday's files.
    clock.store(T0 + 25 * HOUR, Ordering::Relaxed);
    s.watch(&[live("1", T0 + 24 * HOUR, T0 + 24 * HOUR + MIN)], &on()).unwrap();
    s.flush().unwrap();
    assert!(s.paths.backups().join("2026-12-14").join(files::NAMES).is_file());
    fs::write(s.paths.file(files::NAMES), "{ broken").unwrap();
    fs::write(s.paths.watch("2026-12"), "garbage\nmore garbage\n").unwrap();
    let (mut again, c2) = store(&dir);
    c2.store(T0 + 25 * HOUR, Ordering::Relaxed);
    // The backup was taken before the second day's minute.
    assert_eq!(again.overview(&WatchRange::All).range_secs, 60);
    assert_eq!(again.channels(&WatchRange::All)[0].name, "C1");
    assert!(fs::read_dir(again.paths.root.join(files::WATCH)).unwrap().flatten().any(|e| {
        e.file_name().to_string_lossy().contains(".bad-2026-12-14")
    }));
}

#[test]
fn backups_keep_three_days_and_a_delete_empties_them() {
    let dir = TempDir::new("backups");
    let (mut s, clock) = store(&dir);
    for d in 0..5 {
        clock.store(T0 + d * 24 * HOUR + HOUR, Ordering::Relaxed);
        s.watch(&[live("1", T0 + d * 24 * HOUR, T0 + d * 24 * HOUR + MIN)], &on()).unwrap();
        s.flush().unwrap();
    }
    let days: Vec<_> = fs::read_dir(s.paths.backups()).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(days.len(), backup::KEEP);
    s.delete(&WatchDelete::Since { ms: T0 + 4 * 24 * HOUR }).unwrap();
    assert!(!s.paths.backups().exists());
}

#[test]
fn compaction_on_a_new_month_keeps_totals_equal() {
    let dir = TempDir::new("compact");
    let (mut s, clock) = store(&dir);
    clock.store(T0 + 3 * HOUR, Ordering::Relaxed);
    watch_minutes(&mut s, |a, b| live("1", a, b), T0, T0 + 2 * HOUR);
    let before = s.overview(&WatchRange::All).totals.all;
    assert_eq!(watch_file(&s, "2026-12").lines().count(), 121);
    // 2027-01-02: the first write of a new month closes December.
    let jan = T0 + 20 * 24 * HOUR;
    clock.store(jan + HOUR, Ordering::Relaxed);
    s.watch(&[live("1", jan, jan + MIN)], &on()).unwrap();
    assert_eq!(watch_file(&s, "2026-12").lines().count(), 2);
    let (mut again, c2) = store(&dir);
    c2.store(jan + HOUR, Ordering::Relaxed);
    assert_eq!(again.overview(&WatchRange::All).totals.all, before + 60);
}

#[test]
fn keep_for_removes_old_months() {
    let dir = TempDir::new("retain");
    let (mut s, clock) = store(&dir);
    let old = T0 - 400 * 24 * HOUR;
    clock.store(old + HOUR, Ordering::Relaxed);
    s.watch(&[live("1", old, old + MIN)], &on()).unwrap();
    s.chat_sent("55", "1", &[]);
    s.flush().unwrap();
    assert_eq!(s.paths.watch_months(), vec!["2025-11"]);
    let (mut again, c2) = store(&dir);
    c2.store(T0 + HOUR, Ordering::Relaxed);
    again.watch(&[live("1", T0, T0 + MIN)], &StatsSettings { keep: KeepFor::Year1, ..on() }).unwrap();
    assert_eq!(again.paths.watch_months(), vec!["2026-12"]);
    assert!(again.paths.chat_months("55").is_empty());
    assert_eq!(again.overview(&WatchRange::All).totals.all, 60);
}

#[test]
fn the_same_stream_in_two_windows_counts_once() {
    let dir = TempDir::new("twowindows");
    let (mut s, _) = store(&dir);
    s.watch(&[live("1", T0, T0 + MIN)], &on()).unwrap();
    s.watch(&[live("1", T0 + 30_000, T0 + 90_000)], &on()).unwrap();
    let o = s.overview(&WatchRange::Today);
    assert_eq!(o.range_secs, 90);
    assert_eq!(o.channels[0].secs, 90);
}

#[test]
fn two_streams_at_once_count_per_channel_and_once_in_total() {
    let dir = TempDir::new("twostreams");
    let (mut s, _) = store(&dir);
    s.watch(&[live("1", T0, T0 + MIN), live("2", T0, T0 + MIN)], &on()).unwrap();
    let o = s.overview(&WatchRange::Today);
    assert_eq!(o.range_secs, 60);
    assert_eq!(o.totals.today, 60);
    assert_eq!(o.channels.iter().map(|c| c.secs).collect::<Vec<_>>(), vec![60, 60]);
}

#[test]
fn off_or_excluded_writes_nothing() {
    let dir = TempDir::new("off");
    let (mut s, _) = store(&dir);
    let w = s.watch(&[live("1", T0, T0 + MIN)], &StatsSettings::default()).unwrap();
    assert!(!w.changed);
    assert!(!s.paths.root.exists());
}

#[test]
fn vod_links_by_the_live_players_id() {
    let dir = TempDir::new("vodrewind");
    let (mut s, _) = store(&dir);
    let mut r = live("1", T0, T0 + MIN);
    r.vod_id = Some("900".into());
    s.watch(&[r], &on()).unwrap();
    // Watched later as a VOD (highlight kind wouldn't match by time, but the id is sure).
    s.watch(&[vod("1", "900", "archive", T0 + 3 * HOUR, T0 + 10 * MIN, T0 + 11 * MIN, 30.0)], &on()).unwrap();
    let list = s.streams(None, WatchStreamSort::Newest, 0, 10);
    assert_eq!(list.total, 1);
    let row = &list.rows[0];
    assert_eq!(row.secs, 120);
    assert_eq!(row.parts.len(), 2);
    assert_eq!(row.resume.as_ref().unwrap().vod_id.as_deref(), Some("900"));
    assert_eq!(row.resume.as_ref().unwrap().at_s, 90.0);
}

#[test]
fn vod_links_by_start_within_five_minutes_only_for_archives_of_the_channel() {
    let dir = TempDir::new("vodstart");
    let (mut s, _) = store(&dir);
    s.watch(&[live("1", T0, T0 + MIN)], &on()).unwrap();
    let started = T0 - HOUR;
    s.watch(&[vod("1", "901", "archive", started + 120_000, T0 + 2 * MIN, T0 + 3 * MIN, 10.0)], &on()).unwrap();
    s.watch(&[vod("1", "902", "highlight", started, T0 + 4 * MIN, T0 + 5 * MIN, 10.0)], &on()).unwrap();
    s.watch(&[vod("2", "903", "archive", started, T0 + 6 * MIN, T0 + 7 * MIN, 10.0)], &on()).unwrap();
    let list = s.streams(None, WatchStreamSort::Newest, 0, 10);
    let keys: Vec<&str> = list.rows.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(list.total, 3, "{keys:?}");
    let linked = list.rows.iter().find(|r| r.key.starts_with("1:")).unwrap();
    assert_eq!(linked.secs, 120);
    assert!(keys.contains(&"v902") && keys.contains(&"v903"));
}

#[test]
fn learned_vods_link_and_absorb_what_was_seen_before() {
    let dir = TempDir::new("learn");
    let (mut s, _) = store(&dir);
    s.watch(&[live("1", T0, T0 + MIN)], &on()).unwrap();
    // A VOD published far from the start: stays on its own.
    s.watch(&[vod("1", "905", "archive", T0 + 6 * HOUR, T0 + 2 * MIN, T0 + 3 * MIN, 10.0)], &on()).unwrap();
    assert_eq!(s.streams(None, WatchStreamSort::Newest, 0, 10).total, 2);
    let started = (T0 - HOUR) / 1000;
    let fact = VodFact { id: "905".into(), kind: "archive".into(), published_secs: started + 30, length_s: 9_000.0 };
    assert!(s.learn_vods("1", std::slice::from_ref(&fact)));
    let list = s.streams(None, WatchStreamSort::Newest, 0, 10);
    assert_eq!(list.total, 1);
    assert_eq!(list.rows[0].secs, 120);
    assert_eq!(list.rows[0].length_s, 9_000.0);
    assert!(!s.learn_vods("2", &[VodFact { id: "906".into(), ..fact }]));
}

#[test]
fn resume_is_the_latest_by_wall_time_and_knows_the_end() {
    let dir = TempDir::new("resume");
    let (mut s, _) = store(&dir);
    let mut a = vod("1", "907", "upload", T0, T0, T0 + MIN, 7_000.0);
    a.vod.as_mut().unwrap().length_s = 7_200;
    let b = vod("1", "907", "upload", T0, T0 + 2 * MIN, T0 + 3 * MIN, 100.0);
    s.watch(&[a.clone()], &on()).unwrap();
    s.watch(&[b], &on()).unwrap();
    let r = s.streams(None, WatchStreamSort::Newest, 0, 1).rows[0].resume.clone().unwrap();
    assert_eq!((r.at_s, r.at_end), (160.0, false));
    let end = vod("1", "907", "upload", T0, T0 + 4 * MIN, T0 + 4 * MIN + 50_000, 7_140.0);
    s.watch(&[end], &on()).unwrap();
    let r = s.streams(None, WatchStreamSort::Newest, 0, 1).rows[0].resume.clone().unwrap();
    assert!(r.at_end);
    // Live without a known VOD: a point, no id.
    let (mut s2, _) = store(&TempDir::new("resume2"));
    s2.watch(&[live("1", T0, T0 + MIN)], &on()).unwrap();
    let r = s2.streams(None, WatchStreamSort::Newest, 0, 1).rows[0].resume.clone().unwrap();
    assert_eq!(r.vod_id, None);
    assert_eq!(r.at_s, 3_660.0);
}

#[test]
fn clips_count_plays_and_time_under_the_login() {
    let dir = TempDir::new("clips");
    let (mut s, _) = store(&dir);
    s.watch(&[clip("xqc", "Slug", T0, T0 + 20_000, true)], &on()).unwrap();
    s.watch(&[clip("xqc", "Slug", T0 + 20_000, T0 + 50_000, false)], &on()).unwrap();
    let rows = s.clips(&WatchRange::Today);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].plays, rows[0].secs, rows[0].channel_login.as_str()), (1, 50, "xqc"));
    assert_eq!(s.channels(&WatchRange::Today)[0].key, "@xqc");
    // Once the channel's id is known, its clip time joins it.
    s.watch(&[live("7", T0 + MIN, T0 + 2 * MIN)], &on()).unwrap();
    let mut r = live("7", T0 + 2 * MIN, T0 + 3 * MIN);
    r.channel.login = "xqc".into();
    s.watch(&[r], &on()).unwrap();
    let rows = s.channels(&WatchRange::Today);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].secs, 170);
}

#[test]
fn chat_counts_per_account_with_emotes_and_never_text() {
    let dir = TempDir::new("chat");
    let (mut s, _) = store(&dir);
    let kekw = SentEmote::new("seventv", "01F", "KEKW", true);
    s.chat_sent("55", "1", std::slice::from_ref(&kekw));
    s.chat_sent("55", "1", &[kekw.clone(), kekw.clone()]);
    s.chat_sent("66", "2", &[]);
    s.flush().unwrap();
    let file = fs::read_to_string(s.paths.chat("55", "2026-12")).unwrap();
    assert_eq!(
        file,
        r#"{"v":1,"days":{"2026-12-13":{"ch":{"1":2},"em":{"seventv:01F":3},"hr":{"1":{"9":2}}}},"names":{"seventv:01F":"KEKW"},"an":{"seventv:01F":true}}"#
    );
    let logins = [("55".to_owned(), "me".to_owned())].into_iter().collect();
    let c = s.chat(Some("55"), &WatchRange::Today, &logins);
    assert_eq!((c.messages, c.accounts.len(), c.accounts[0].login.as_str()), (2, 2, "me"));
    assert_eq!(c.emotes[0].uses, 3);
    assert_eq!(c.busiest.unwrap().messages, 2);
    let other = s.chat(Some("66"), &WatchRange::Today, &logins);
    assert_eq!(other.messages, 1);
    assert_eq!(s.day("2026-12-13").unwrap().messages, 3);
}

#[test]
fn v115_st20_chat_channels_show_names_never_ids() {
    let dir = TempDir::new("chatnames");
    let (mut s, _) = store(&dir);
    s.chat_sent("55", "1294600497", &[]);
    s.chat_sent("55", "2", &[]);
    s.chat_channel("2", "xiaoyou", "小有", Some("https://a/2.png"));
    let logins = std::collections::HashMap::new();
    let c = s.chat(Some("55"), &WatchRange::Today, &logins);
    let unknown = c.channels.iter().find(|ch| ch.key == "1294600497").unwrap();
    assert_eq!((unknown.login.as_str(), unknown.name.as_str()), ("", ""));
    let known = c.channels.iter().find(|ch| ch.key == "2").unwrap();
    assert_eq!((known.login.as_str(), known.name.as_str()), ("xiaoyou", "小有"));
    // V115-ST27 Its picture is kept with the name, and a send without one keeps it.
    assert_eq!(known.avatar.as_deref(), Some("https://a/2.png"));
    // A rename: latest wins, the counts stay with the id.
    s.chat_channel("2", "newname", "NewName", None);
    s.flush().unwrap();
    let c = s.chat(Some("55"), &WatchRange::Today, &logins);
    let known = c.channels.iter().find(|ch| ch.key == "2").unwrap();
    assert_eq!((known.login.as_str(), known.name.as_str(), known.messages), ("newname", "NewName", 1));
    assert_eq!(known.avatar.as_deref(), Some("https://a/2.png"));
}

#[test]
fn milestones_silent_first_then_once_per_crossing_and_gone_with_the_channel() {
    let dir = TempDir::new("milestones");
    let (mut s, clock) = store(&dir);
    clock.store(T0 + 12 * HOUR, Ordering::Relaxed);
    // 9 h 59 min before this run's first check: passed nothing yet.
    watch_minutes(&mut s, |a, b| live("1", a, b), T0, T0 + 10 * HOUR - MIN);
    let w = s.watch(&[live("1", T0 + 10 * HOUR - MIN, T0 + 10 * HOUR)], &on()).unwrap();
    let ids: Vec<&str> = w.reached.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, vec!["all:10h", "channel:1:10h", "category:Just Chatting:10h"]);
    assert_eq!(w.reached[1].title, "10 hours with C1");
    assert_eq!(w.reached[1].image.as_deref(), Some("https://a/c1.png"));
    assert!(s.watch(&[live("1", T0 + 10 * HOUR, T0 + 10 * HOUR + MIN)], &on()).unwrap().reached.is_empty());
    s.flush().unwrap();
    // A new run with existing data: passed ones are already marked; nothing shows again.
    let (mut again, c2) = store(&dir);
    c2.store(T0 + 12 * HOUR, Ordering::Relaxed);
    assert!(again.watch(&[live("1", T0 + 11 * HOUR, T0 + 11 * HOUR + MIN)], &on()).unwrap().reached.is_empty());
    assert_eq!(again.milestones().reached.len(), 3);
    again.delete(&WatchDelete::Channel { key: "1".into() }).unwrap();
    let left: Vec<String> = again.milestones().reached.into_iter().map(|m| m.id).collect();
    assert_eq!(left, vec!["all:10h", "category:Just Chatting:10h"]);
}

#[test]
fn milestones_found_on_first_load_are_silent() {
    let dir = TempDir::new("silent");
    let (mut s, clock) = store(&dir);
    clock.store(T0 + 12 * HOUR, Ordering::Relaxed);
    // Written by another run whose milestones file got lost.
    watch_minutes(&mut s, |a, b| live("1", a, b), T0, T0 + 10 * HOUR + MIN);
    s.flush().unwrap();
    fs::remove_file(s.paths.file(files::MILESTONES)).unwrap();
    let (mut again, c2) = store(&dir);
    c2.store(T0 + 12 * HOUR, Ordering::Relaxed);
    assert!(again.watch(&[live("1", T0 + 11 * HOUR, T0 + 11 * HOUR + MIN)], &on()).unwrap().reached.is_empty());
    assert_eq!(again.milestones().reached.len(), 3);
}

#[test]
fn export_has_the_shape_and_no_avatars_or_text() {
    let dir = TempDir::new("export");
    let (mut s, _) = store(&dir);
    s.watch(&[live("1", T0, T0 + MIN), clip("xqc", "Slug", T0, T0 + 20_000, true)], &on()).unwrap();
    s.chat_sent("55", "1", &[SentEmote::new("seventv", "01F", "KEKW", true)]);
    let logins = [("55".to_owned(), "me".to_owned())].into_iter().collect();
    let v = s.export("0.1.14", &logins);
    assert_eq!(v["format"], "cyex-deck-stats");
    assert_eq!(v["version"], 1);
    assert_eq!(v["app"], "0.1.14");
    assert_eq!(v["utcOffsetMinutes"], 0);
    assert_eq!(v["watch"].as_array().unwrap().len(), 2);
    assert_eq!(v["watch"][0]["kind"], "live");
    assert_eq!(v["streams"][0]["channel"], "1");
    assert_eq!(v["clips"][0]["plays"], 1);
    assert_eq!(v["chat"][0]["account"]["login"], "me");
    assert_eq!(v["chat"][0]["emotes"][0]["name"], "KEKW");
    // V115-ST25, ST24 The hours and the motion go out too.
    assert_eq!(v["chat"][0]["days"][0]["hours"], serde_json::json!({ "9": 1 }));
    assert_eq!(v["chat"][0]["emotes"][0]["animated"], true);
    let text = v.to_string();
    assert!(!text.contains("avatar") && !text.contains("https://"));
}

#[test]
fn delete_everything_range_and_channel() {
    let dir = TempDir::new("delete");
    let (mut s, clock) = store(&dir);
    clock.store(T0 + 3 * HOUR, Ordering::Relaxed);
    s.watch(&[live("1", T0, T0 + MIN), live("2", T0, T0 + MIN)], &on()).unwrap();
    s.watch(&[live("1", T0 + 2 * HOUR, T0 + 2 * HOUR + MIN)], &on()).unwrap();
    s.chat_sent("55", "1", &[]);
    // From T0 + 30 s: the first pieces are cut, the later one goes.
    s.delete(&WatchDelete::Since { ms: T0 + 30_000 }).unwrap();
    let o = s.overview(&WatchRange::Today);
    assert_eq!(o.range_secs, 30);
    assert_eq!(o.channels.iter().map(|c| c.secs).sum::<u64>(), 60);
    assert_eq!(s.day("2026-12-13").unwrap().messages, 0);
    s.delete(&WatchDelete::Channel { key: "2".into() }).unwrap();
    let o = s.overview(&WatchRange::Today);
    assert_eq!(o.channels.len(), 1);
    assert!(s.streams(Some("2"), WatchStreamSort::Newest, 0, 10).rows.is_empty());
    s.delete(&WatchDelete::All).unwrap();
    assert!(!s.paths.root.exists());
    assert!(!s.status(true).has_data);
    // Counting starts "Kept since" again (a piece measured after the delete).
    s.watch(&[live("1", T0 + 3 * HOUR, T0 + 3 * HOUR + MIN)], &on()).unwrap();
    s.flush().unwrap();
    assert_eq!(s.status(true).since.as_deref(), Some("2026-12-13"));
}

#[test]
fn pieces_measured_before_a_delete_stay_deleted() {
    // V115-ST14 Windows send what they measured before the delete afterwards.
    let dir = TempDir::new("erased");
    let (mut s, clock) = store(&dir);
    clock.store(T0 + 10 * MIN, Ordering::Relaxed);
    s.watch(&[live("1", T0, T0 + MIN)], &on()).unwrap();
    s.delete(&WatchDelete::All).unwrap();
    // Late: the minute before the delete and one across it.
    s.watch(&[live("1", T0 + MIN, T0 + 2 * MIN), live("2", T0 + 10 * MIN - 30_000, T0 + 10 * MIN + 30_000)], &on()).unwrap();
    assert_eq!(s.overview(&WatchRange::Today).range_secs, 30);
    // A range: only its part goes; one channel: only that channel.
    let (mut s, clock) = store(&TempDir::new("erased2"));
    clock.store(T0 + 10 * MIN, Ordering::Relaxed);
    s.delete(&WatchDelete::Since { ms: T0 + 5 * MIN }).unwrap();
    s.delete(&WatchDelete::Channel { key: "3".into() }).unwrap();
    s.watch(&[live("1", T0 + 4 * MIN, T0 + 6 * MIN), live("3", T0 + 2 * MIN, T0 + 3 * MIN), live("4", T0 + 2 * MIN, T0 + 3 * MIN)], &on()).unwrap();
    let o = s.overview(&WatchRange::Today);
    let mut secs: Vec<(String, u64)> = o.channels.iter().map(|c| (c.key.clone(), c.secs)).collect();
    secs.sort();
    assert_eq!(secs, vec![("1".to_owned(), 60), ("4".to_owned(), 60)]);
    // The marks last minutes, not forever: this late, a piece from before counts again.
    clock.store(T0 + 30 * MIN, Ordering::Relaxed);
    s.watch(&[live("3", T0 + 2 * MIN, T0 + 3 * MIN)], &on()).unwrap();
    assert!(s.overview(&WatchRange::Today).channels.iter().any(|c| c.key == "3"));
}

#[test]
fn a_failed_append_counts_nothing_and_its_retry_counts_once() {
    // V115-ST2 A locked or full disk: nothing counts until the piece is on disk.
    let dir = TempDir::new("failappend");
    let (mut s, _) = store(&dir);
    s.watch(&[live("1", T0, T0 + MIN)], &on()).unwrap();
    let path = s.paths.watch("2026-12");
    let saved = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let r = live("1", T0 + MIN, T0 + 2 * MIN);
    assert!(s.watch(std::slice::from_ref(&r), &on()).is_err());
    assert_eq!(s.totals().all_ms, MIN);
    fs::remove_dir(&path).unwrap();
    fs::write(&path, saved).unwrap();
    // The page sends it again (twice: the second is a duplicate).
    s.watch(std::slice::from_ref(&r), &on()).unwrap();
    s.watch(std::slice::from_ref(&r), &on()).unwrap();
    let live_totals = s.totals().clone();
    assert_eq!(live_totals.all_ms, 2 * MIN);
    assert_eq!(s.streams(None, WatchStreamSort::Newest, 0, 1).rows[0].secs, 120);
    s.totals = None;
    assert_eq!(*s.totals(), live_totals);
}

#[test]
fn totals_after_live_adds_equal_a_rebuild() {
    // V115-ST12 A clip's `@login` counts under the channel's id, as a rebuild resolves it, so
    // a clip-only channel never gets its own milestones.
    let dir = TempDir::new("resolved");
    let (mut s, _) = store(&dir);
    let mut r = live("7", T0, T0 + MIN);
    r.channel.login = "xqc".into();
    s.watch(&[r], &on()).unwrap();
    s.watch(&[clip("xqc", "Slug", T0 + 2 * MIN, T0 + 3 * MIN, true)], &on()).unwrap();
    let live_totals = s.totals().clone();
    assert!(!live_totals.channels.contains_key("@xqc"));
    s.totals = None;
    assert_eq!(*s.totals(), live_totals);
}

#[test]
fn live_streams_without_a_start_count_but_make_no_stream() {
    // V115-ST10 Unknown start: the channel's time counts, no stream record, no parts.
    let dir = TempDir::new("nostart");
    let (mut s, clock) = store(&dir);
    clock.store(T0 + 30 * HOUR, Ordering::Relaxed);
    for day in [0, 24 * HOUR] {
        let mut r = live("1", T0 + day, T0 + day + MIN);
        r.started_at = None;
        r.from_s = None;
        r.to_s = None;
        s.watch(&[r], &on()).unwrap();
    }
    assert_eq!(s.streams(None, WatchStreamSort::Newest, 0, 10).total, 0);
    assert_eq!(s.channels(&WatchRange::All)[0].secs, 120);
}

fn chat_store_at(dir: &TempDir, off: impl Fn(i64) -> i32 + Send + Sync + 'static) -> (Store, std::sync::Arc<std::sync::atomic::AtomicI64>) {
    let clock = std::sync::Arc::new(std::sync::atomic::AtomicI64::new(T0));
    let c = clock.clone();
    (Store::new(dir.path().join("stats"), Box::new(off), Box::new(move || c.load(Ordering::Relaxed))), clock)
}

#[test]
fn v115_st25_chat_hours_across_a_local_midnight() {
    let dir = TempDir::new("chathours");
    // +01:00. T0 = 2026-12-13 08:00 UTC, a Sunday.
    let (mut s, clock) = chat_store_at(&dir, |_| 3600);
    // 22:59 UTC = Sunday 23:59 local; 23:00 UTC = Monday 00:00 local.
    clock.store(T0 + 14 * HOUR + 59 * MIN, Ordering::Relaxed);
    s.chat_sent("55", "1", &[]);
    s.chat_sent("55", "2", &[]);
    clock.store(T0 + 15 * HOUR, Ordering::Relaxed);
    s.chat_sent("55", "1", &[]);
    let c = s.chat(Some("55"), &WatchRange::All, &HashMap::new());
    assert_eq!(c.heat.len(), 168);
    assert_eq!(c.heat[6 * 24 + 23], 2);
    assert_eq!(c.heat[0], 1);
    assert_eq!(c.heat.iter().sum::<u32>(), 3);
    assert_eq!((c.unplaced, c.hours_from.as_deref()), (0, Some("2026-12-13")));
    s.flush().unwrap();
    let file = fs::read_to_string(s.paths.chat("55", "2026-12")).unwrap();
    assert!(file.contains(r#""2026-12-13":{"ch":{"1":1,"2":1},"em":{},"hr":{"1":{"23":1},"2":{"23":1}}}"#), "{file}");
    assert!(file.contains(r#""2026-12-14":{"ch":{"1":1},"em":{},"hr":{"1":{"0":1}}}"#), "{file}");
}

#[test]
fn v115_st25_chat_hours_across_a_dst_change() {
    let dir = TempDir::new("chatdst");
    // Central Europe 2027-03-28: at 01:00 UTC clocks go from 02:00 to 03:00.
    let change = 1_806_195_600_000; // 2027-03-28 01:00 UTC
    let (mut s, clock) = chat_store_at(&dir, move |t| if t < change { 3600 } else { 7200 });
    clock.store(change - MIN, Ordering::Relaxed);
    s.chat_sent("55", "1", &[]);
    clock.store(change, Ordering::Relaxed);
    s.chat_sent("55", "1", &[]);
    let c = s.chat(Some("55"), &WatchRange::All, &HashMap::new());
    // Sunday 01:59 and Sunday 03:00; 02:00 never happened.
    assert_eq!((c.heat[6 * 24 + 1], c.heat[6 * 24 + 2], c.heat[6 * 24 + 3]), (1, 0, 1));
}

#[test]
fn v115_st25_old_files_without_hours_read_and_count_as_unplaced() {
    let dir = TempDir::new("chatold");
    let (mut s, _) = store(&dir);
    let path = s.paths.chat("55", "2026-12");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, r#"{"v":1,"days":{"2026-12-12":{"ch":{"1":4},"em":{"seventv:01F":2}}},"names":{"seventv:01F":"KEKW"}}"#).unwrap();
    s.chat_sent("55", "1", &[]);
    let c = s.chat(Some("55"), &WatchRange::All, &HashMap::new());
    assert_eq!(c.messages, 5);
    assert_eq!(c.heat.iter().sum::<u32>(), 1);
    assert_eq!((c.unplaced, c.hours_from.as_deref()), (4, Some("2026-12-13")));
    // Old emotes: motion unknown (the app looks it up, else still).
    assert_eq!(c.emotes[0].animated, None);
    // Only yesterday in the range: nothing placed.
    let d = s.chat(Some("55"), &WatchRange::Days { from: "2026-12-12".into(), to: "2026-12-12".into() }, &HashMap::new());
    assert_eq!((d.unplaced, d.hours_from, d.heat.iter().sum::<u32>()), (4, None, 0));
}

#[test]
fn v115_st24_emote_motion_is_kept_per_emote_not_for_twitch() {
    let dir = TempDir::new("chatmotion");
    let (mut s, _) = store(&dir);
    s.chat_sent(
        "55",
        "1",
        &[SentEmote::new("seventv", "A", "Moving", true), SentEmote::new("bttv", "B", "Still", false), SentEmote::new("twitch", "25", "Kappa", false)],
    );
    let c = s.chat(Some("55"), &WatchRange::Today, &HashMap::new());
    let of = |id: &str| c.emotes.iter().find(|e| e.id == id).unwrap().animated;
    assert_eq!((of("A"), of("B"), of("25")), (Some(true), Some(false), None));
}

#[test]
fn v115_st25_a_channel_delete_takes_its_hours_exactly() {
    let dir = TempDir::new("chatdelhours");
    let (mut s, _) = store(&dir);
    s.chat_sent("55", "1", &[]);
    s.chat_sent("55", "2", &[]);
    s.chat_sent("55", "2", &[]);
    s.delete(&WatchDelete::Channel { key: "2".into() }).unwrap();
    let c = s.chat(Some("55"), &WatchRange::Today, &HashMap::new());
    assert_eq!((c.messages, c.heat.iter().sum::<u32>(), c.heat[6 * 24 + 9], c.unplaced), (1, 1, 1, 0));
    // A range delete takes the day with its hours.
    s.delete(&WatchDelete::Since { ms: T0 }).unwrap();
    let c = s.chat(Some("55"), &WatchRange::Today, &HashMap::new());
    assert_eq!((c.messages, c.heat.iter().sum::<u32>()), (0, 0));
}

#[test]
fn v115_st25_range_sums_hours_over_months() {
    let dir = TempDir::new("chatmonths");
    let (mut s, clock) = store(&dir);
    s.chat_sent("55", "1", &[]);
    // A week later, 2026-12-20 (Sunday) 09:00, and 2027-01-03 (Sunday) 09:00.
    clock.store(T0 + HOUR + 7 * 24 * HOUR, Ordering::Relaxed);
    s.chat_sent("55", "1", &[]);
    clock.store(T0 + HOUR + 21 * 24 * HOUR, Ordering::Relaxed);
    s.chat_sent("55", "1", &[]);
    let all = s.chat(Some("55"), &WatchRange::All, &HashMap::new());
    assert_eq!(all.heat[6 * 24 + 9], 3);
    let week = s.chat(Some("55"), &WatchRange::Days { from: "2026-12-14".into(), to: "2027-01-03".into() }, &HashMap::new());
    assert_eq!((week.heat[6 * 24 + 9], week.hours_from.as_deref()), (2, Some("2026-12-20")));
}
