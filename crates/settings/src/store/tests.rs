use super::*;
use crate::schema::{Appearance, Chat, General};
use crate::testutil::{FakeClock, TempDir, day};
use serde_json::json;

fn open(dir: &Path, clock: &Arc<FakeClock>) -> (Store, LoadReport) {
    Store::open(dir, clock.clone()).unwrap()
}

#[test]
fn starts_with_defaults_and_writes_nothing() {
    let tmp = TempDir::new("store-defaults");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (store, report) = open(tmp.path(), &clock);
    assert!(report.reset.is_empty());
    assert_eq!(store.read::<General>(Partition::General), General::default());
    assert!(!tmp.path().join("general.json").exists());
}

/// V115-01 A folder with no settings file is a new install: Mono dark, written at once.
#[test]
fn a_new_install_gets_mono_dark_written() {
    let tmp = TempDir::new("store-mono-new");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    let a: Appearance = store.read(Partition::Appearance);
    assert_eq!(a.theme_id, "monodark");
    assert!(store.is_dirty());
    store.flush().unwrap();
    let (store, _) = open(tmp.path(), &clock);
    assert_eq!(store.read::<Appearance>(Partition::Appearance).theme_id, "monodark");
}

/// V115-01 An install from before: its files stay plain dark or light, appearance file or not.
#[test]
fn an_existing_install_stays_on_cyex_dark_or_light() {
    use cyex_core::color::Theme;
    for (name, file, want) in [
        ("old-dark", Some(r#"{"theme":"dark","themeId":""}"#), Theme::Dark),
        ("old-dark-bare", Some(r#"{"theme":"dark"}"#), Theme::Dark),
        ("old-light", Some(r#"{"theme":"light","themeId":""}"#), Theme::Light),
        ("old-light-bare", Some(r#"{"theme":"light"}"#), Theme::Light),
        // Never touched appearance, but other files are there.
        ("old-untouched", None, Theme::Dark),
    ] {
        let tmp = TempDir::new(&format!("store-mono-{name}"));
        let clock = Arc::new(FakeClock::at(day(9)));
        fs::write(tmp.path().join("general.json"), "{}").unwrap();
        if let Some(json) = file {
            fs::write(tmp.path().join("appearance.json"), json).unwrap();
        }
        let (mut store, _) = open(tmp.path(), &clock);
        let a: Appearance = store.read(Partition::Appearance);
        assert_eq!((a.theme, a.theme_id.as_str()), (want, ""), "{name}");
        store.flush().unwrap();
        let (store, _) = open(tmp.path(), &clock);
        let a: Appearance = store.read(Partition::Appearance);
        assert_eq!((a.theme, a.theme_id.as_str()), (want, ""), "{name} after a restart");
    }
}

/// V116-24 A new install writes the miner with Mining and helper channels off; an install
/// from before (other files there, no miner file, or a file without the keys) stays on.
#[test]
fn v116_24_miner_starts_off_only_for_a_new_install() {
    use crate::schema::Miner;
    let tmp = TempDir::new("store-miner-new");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    let m: Miner = store.read(Partition::Miner);
    assert!(!m.enabled && !m.badges.find_channels);
    store.flush().unwrap();
    assert!(tmp.path().join("miner.json").exists());
    let (store, _) = open(tmp.path(), &clock);
    let m: Miner = store.read(Partition::Miner);
    assert!(!m.enabled && !m.badges.find_channels, "after a restart");

    for (name, file, want) in [
        ("untouched", None, (true, true)),
        ("bare", Some("{}"), (true, true)),
        ("stored-off", Some(r#"{"enabled":false,"badges":{"findChannels":false}}"#), (false, false)),
        ("stored-on", Some(r#"{"enabled":true,"badges":{"findChannels":true}}"#), (true, true)),
    ] {
        let tmp = TempDir::new(&format!("store-miner-{name}"));
        fs::write(tmp.path().join("general.json"), "{}").unwrap();
        if let Some(json) = file {
            fs::write(tmp.path().join("miner.json"), json).unwrap();
        }
        let (mut store, _) = open(tmp.path(), &clock);
        let m: Miner = store.read(Partition::Miner);
        assert_eq!((m.enabled, m.badges.find_channels), want, "{name}");
        store.flush().unwrap();
        let (store, _) = open(tmp.path(), &clock);
        let m: Miner = store.read(Partition::Miner);
        assert_eq!((m.enabled, m.badges.find_channels), want, "{name} after a restart");
    }
}

#[test]
fn mark_dirty_writes_at_flush() {
    let tmp = TempDir::new("store-mark-dirty");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    store.mark_dirty(Partition::Chat);
    store.flush().unwrap();
    assert!(tmp.path().join("chat.json").exists());
}

/// V107-A3 One file that can't be written keeps only itself dirty.
#[test]
fn a_failed_write_keeps_that_part_dirty_and_saves_the_rest() {
    let tmp = TempDir::new("store-flush-partial");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    for p in [Partition::Chat, Partition::General, Partition::Tabs] {
        store.mark_dirty(p);
    }
    let blocked = tmp.path().join(Partition::General.file_name());
    fs::create_dir(&blocked).unwrap();
    assert!(store.flush().is_err());
    assert!(tmp.path().join(Partition::Chat.file_name()).is_file());
    assert!(tmp.path().join(Partition::Tabs.file_name()).is_file());
    assert!(store.is_dirty());
    fs::remove_dir(&blocked).unwrap();
    store.flush().unwrap();
    assert!(blocked.is_file());
    assert!(!store.is_dirty());
}

/// A part edited while its flush was writing stays dirty and is written next time.
#[test]
fn an_edit_during_a_flush_stays_dirty() {
    let tmp = TempDir::new("store-flush-edit");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    store.patch(Partition::General, &json!({"chatFontSize": 15})).unwrap();
    store.mark_dirty(Partition::Tabs);
    let job = store.prepare_flush().unwrap();
    store.patch(Partition::General, &json!({"chatFontSize": 16})).unwrap();
    store.commit_flush(job.run()).unwrap();
    assert!(store.is_dirty());
    store.flush().unwrap();
    assert!(!store.is_dirty());
    let (again, _) = open(tmp.path(), &clock);
    assert_eq!(again.get(Partition::General), store.get(Partition::General));
}

/// V107-A3 A backup that can't be taken doesn't stop the save.
#[test]
fn a_backup_that_fails_does_not_block_saving() {
    let tmp = TempDir::new("store-flush-backup");
    let clock = Arc::new(FakeClock::at(day(9)));
    // A file on disk, so the day's backup has something to copy.
    fs::write(tmp.path().join(Partition::General.file_name()), "{}").unwrap();
    let (mut store, _) = open(tmp.path(), &clock);
    let backups = tmp.path().join("backups");
    if backups.is_dir() {
        fs::remove_dir_all(&backups).unwrap();
    }
    fs::write(&backups, "not a folder").unwrap();
    store.mark_dirty(Partition::Chat);
    assert!(store.flush().is_err());
    assert!(tmp.path().join(Partition::Chat.file_name()).is_file());
    assert!(!store.is_dirty());
}

#[test]
fn normalize_changes_are_written_once() {
    // R19 presetsMoved: false runs the move; the result reaches disk at the next flush.
    let tmp = TempDir::new("store-normalize-dirty");
    fs::write(tmp.path().join("appearance.json"), r#"{"presetsMoved": false}"#).unwrap();
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    assert!(store.is_dirty());
    store.flush().unwrap();
    let saved: Value =
        serde_json::from_str(&fs::read_to_string(tmp.path().join("appearance.json")).unwrap()).unwrap();
    assert_eq!(saved["presetsMoved"], true);
    let (again, _) = open(tmp.path(), &clock);
    assert!(!again.is_dirty());
}

#[test]
fn saved_partitions_are_not_dirty_on_the_next_start() {
    // R19 STOP check: normalize is stable, so a saved folder writes nothing at start.
    let tmp = TempDir::new("store-normalize-stable");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    for p in Partition::ALL {
        store.mark_dirty(p);
    }
    store.flush().unwrap();
    let (again, _) = open(tmp.path(), &clock);
    assert!(!again.is_dirty(), "dirty: {:?}", again.dirty);
}

#[test]
fn patch_flush_and_reload() {
    let tmp = TempDir::new("store-reload");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    store
        .patch(Partition::General, &json!({"chatFontSize": 16}))
        .unwrap();
    assert!(store.is_dirty());
    store.flush().unwrap();
    assert!(!store.is_dirty());

    let (reloaded, _) = open(tmp.path(), &clock);
    assert_eq!(reloaded.read::<General>(Partition::General).chat_font_size, 16);
}

#[test]
fn unchanged_values_are_not_marked_dirty() {
    let tmp = TempDir::new("store-clean");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    store.flush().unwrap(); // V115-01 a new install writes its Appearance first
    store
        .patch(Partition::General, &json!({"tooltips": true}))
        .unwrap();
    assert!(!store.is_dirty());
}

#[test]
fn null_resets_a_field_and_unknown_fields_are_dropped() {
    let tmp = TempDir::new("store-null");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    store
        .patch(Partition::General, &json!({"chatFontSize": 20, "bogus": 1}))
        .unwrap();
    assert!(store.get(Partition::General).get("bogus").is_none());
    store
        .patch(Partition::General, &json!({"chatFontSize": null}))
        .unwrap();
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, General::default().chat_font_size);
}

#[test]
fn wrong_types_are_rejected_and_nothing_changes() {
    let tmp = TempDir::new("store-types");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    assert!(
        store
            .patch(Partition::General, &json!({"chatFontSize": "big"}))
            .is_err()
    );
    assert_eq!(store.read::<General>(Partition::General), General::default());
}

#[test]
fn sanitizes_values() {
    let tmp = TempDir::new("store-sanitize");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    store
        .patch(Partition::Appearance, &json!({"accent": "nope"}))
        .unwrap();
    store
        .patch(Partition::General, &json!({"chatFontSize": 200}))
        .unwrap();
    store
        .patch(
            Partition::Chat,
            &json!({"timeoutPresets": [600, 0, 60, 600, 99_999_999]}),
        )
        .unwrap();
    assert_eq!(store.read::<Appearance>(Partition::Appearance).accent, "#145aff");
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 32);
    assert_eq!(store.read::<Chat>(Partition::Chat).timeout_presets, vec![60, 600]);
}

#[test]
fn broken_file_is_kept_aside_and_reported() {
    let tmp = TempDir::new("store-broken");
    fs::write(tmp.path().join("chat.json"), "{ not json").unwrap();
    let clock = Arc::new(FakeClock::at(day(9)));
    let (store, report) = open(tmp.path(), &clock);
    assert_eq!(report.reset, vec![Partition::Chat]);
    let off = Chat { share_presence: false, ..Chat::default() };
    assert_eq!(store.read::<Chat>(Partition::Chat), off);
    assert!(!tmp.path().join("chat.json").exists());
    assert!(tmp.path().join("chat.broken-20261009-120000.json").exists());
}

#[test]
fn broken_chat_file_keeps_presence_off_across_starts() {
    // V107-R11 Defaults for the rest, presence off, and written so the next start agrees.
    for text in ["{ not json", "[1, 2]", "\"x\"", ""] {
        let tmp = TempDir::new("store-broken-presence");
        fs::write(tmp.path().join("chat.json"), text).unwrap();
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, report) = open(tmp.path(), &clock);
        assert_eq!(report.reset, vec![Partition::Chat], "{text}");
        let chat = store.read::<Chat>(Partition::Chat);
        assert!(!chat.share_presence, "{text}");
        assert_eq!(chat.timestamps, Chat::default().timestamps);
        store.flush().unwrap();
        let (again, report) = open(tmp.path(), &clock);
        assert!(report.reset.is_empty());
        assert!(!again.read::<Chat>(Partition::Chat).share_presence, "{text}");
    }
}

#[test]
fn unreadable_chat_file_keeps_presence_off() {
    // V107-R11 Not UTF-8: read fails before JSON parsing.
    let tmp = TempDir::new("store-unreadable-presence");
    fs::write(tmp.path().join("chat.json"), [0xff, 0xfe, 0x00, 0x7b]).unwrap();
    let clock = Arc::new(FakeClock::at(day(9)));
    let (store, report) = open(tmp.path(), &clock);
    assert_eq!(report.reset, vec![Partition::Chat]);
    assert!(!store.read::<Chat>(Partition::Chat).share_presence);
}

#[test]
fn salvaged_chat_file_keeps_its_own_presence() {
    // V107-R11 Only fully broken files are forced off; a readable choice stays.
    let tmp = TempDir::new("store-salvage-presence-on");
    fs::write(
        tmp.path().join("chat.json"),
        r#"{"timestamps": "yes", "presenceOnOnce": true, "sharePresence": true}"#,
    )
    .unwrap();
    let clock = Arc::new(FakeClock::at(day(9)));
    let (store, _) = open(tmp.path(), &clock);
    assert!(store.read::<Chat>(Partition::Chat).share_presence);

    let tmp = TempDir::new("store-salvage-presence-bad");
    fs::write(
        tmp.path().join("chat.json"),
        r#"{"sharePresence": "yes", "users": {"1": {"nickname": "bob", "note": ""}}}"#,
    )
    .unwrap();
    let (store, _) = open(tmp.path(), &clock);
    let chat = store.read::<Chat>(Partition::Chat);
    assert!(!chat.share_presence);
    assert_eq!(chat.users["1"].nickname, "bob");
}

#[test]
fn missing_chat_file_still_turns_presence_on() {
    // V107-R11 A first start is not a broken file.
    let tmp = TempDir::new("store-fresh-presence");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (store, _) = open(tmp.path(), &clock);
    assert!(store.read::<Chat>(Partition::Chat).share_presence);
}

#[test]
fn one_wrong_value_keeps_the_rest_of_the_file() {
    // t5 Only the bad fields fall back; the file is still kept aside and reported.
    let tmp = TempDir::new("store-salvage");
    fs::write(
        tmp.path().join("chat.json"),
        r#"{"timestamps": "yes", "historyLines": -5, "presenceOnOnce": true, "sharePresence": false, "users": {"1": {"nickname": "bob", "note": ""}}}"#,
    )
    .unwrap();
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, report) = open(tmp.path(), &clock);
    assert_eq!(report.reset, vec![Partition::Chat]);
    let chat = store.read::<Chat>(Partition::Chat);
    assert!(!chat.share_presence);
    assert_eq!(chat.users["1"].nickname, "bob");
    assert_eq!(chat.timestamps, Chat::default().timestamps);
    assert_eq!(chat.history_lines, Chat::default().history_lines);
    assert!(tmp.path().join("chat.broken-20261009-120000.json").exists());
    store.flush().unwrap();
    let (again, report) = open(tmp.path(), &clock);
    assert!(report.reset.is_empty());
    assert!(!again.read::<Chat>(Partition::Chat).share_presence);
}

#[test]
fn v119_22_one_broken_tab_leaves_the_others() {
    // A wrong value anywhere in one tab used to empty the whole list.
    let tmp = TempDir::new("store-one-bad-tab");
    let tab = |id: &str, size: &str| {
        format!(r#"{{"id": "{id}", "columns": [{{"size": {size}, "tiles": [{{"id": "{id}-1", "channel": {{"id": "1", "login": "{id}", "name": "{id}"}}}}]}}]}}"#)
    };
    let all = [tab("a", "1"), tab("b", r#""wide""#), tab("c", "1"), "7".into()].join(",");
    fs::write(tmp.path().join("tabs.json"), format!(r#"{{"tabs": [{all}], "active": "c"}}"#)).unwrap();
    let (store, report) = open(tmp.path(), &Arc::new(FakeClock::at(day(9))));
    assert_eq!(report.reset, vec![Partition::Tabs]);
    let tabs = store.read::<crate::schema::Tabs>(Partition::Tabs);
    let ids: Vec<&str> = tabs.tabs.iter().map(|t| t.id.as_str()).collect();
    assert_eq!((ids, tabs.active.as_deref()), (vec!["a", "c"], Some("c")));
    assert!(tmp.path().join("tabs.broken-20261009-120000.json").exists());
}

#[test]
fn v116_16_a_seventv_cdn_of_the_wrong_type_falls_back_alone() {
    // T5 A number where a host name belongs: only that field goes back to 7TV's own.
    let tmp = TempDir::new("store-seventv-cdn");
    fs::write(tmp.path().join("chat.json"), r#"{"seventvCdn": 5, "sharePresence": false, "presenceOnOnce": true}"#).unwrap();
    let clock = Arc::new(FakeClock::at(day(9)));
    let (store, _) = open(tmp.path(), &clock);
    let chat = store.read::<Chat>(Partition::Chat);
    assert_eq!(chat.seventv_cdn, crate::schema::SevenTvCdn::SevenTv);
    assert!(!chat.share_presence);
}

#[test]
fn import_is_all_or_nothing() {
    let tmp = TempDir::new("store-import");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    let bad = Bundle::from_json(
        &json!({"format": "cyex-settings", "version": 1, "exported": "",
                "partitions": {"general": {"tooltips": false}, "nope": {}}})
        .to_string(),
    )
    .unwrap();
    assert!(matches!(store.import(bad), Err(Error::UnknownPartition(k)) if k == "nope"));
    assert!(store.read::<General>(Partition::General).tooltips);
}

#[test]
fn accounts_never_leave_the_machine() {
    let tmp = TempDir::new("store-local");
    let (mut store, _) = open(tmp.path(), &Arc::new(FakeClock::at(day(9))));
    store
        .patch(
            Partition::Accounts,
            &json!({"list": [{"userId": "1", "login": "a"}]}),
        )
        .unwrap();
    let bundle = store.export(&[Partition::Accounts, Partition::General]);
    assert_eq!(bundle.partitions.keys().collect::<Vec<_>>(), ["general"]);
    let foreign = Bundle::from_json(
        &json!({"format": "cyex-settings", "version": 1, "exported": "",
            "partitions": {"accounts": {"list": []}}})
        .to_string(),
    )
    .unwrap();
    assert!(store.import(foreign).unwrap().is_empty());
    assert_eq!(store.get(Partition::Accounts)["list"][0]["login"], "a");
}

#[test]
fn export_import_round_trip_between_stores() {
    let a_dir = TempDir::new("store-export-a");
    let b_dir = TempDir::new("store-export-b");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut a, _) = open(a_dir.path(), &clock);
    a.patch(
        Partition::Appearance,
        &json!({"theme": "light", "accent": "#ff0000"}),
    )
    .unwrap();
    a.patch(Partition::General, &json!({"tooltips": false})).unwrap();

    let code = a.export(&[Partition::Appearance]).to_share_code();
    let (mut b, _) = open(b_dir.path(), &clock);
    let imported = b.import(Bundle::from_share_code(&code).unwrap()).unwrap();
    assert_eq!(imported, vec![Partition::Appearance]);
    assert_eq!(b.get(Partition::Appearance), a.get(Partition::Appearance));
    assert!(
        b.read::<General>(Partition::General).tooltips,
        "other partitions untouched"
    );
}

/// V107-N5c A share code or file never changes this PC's presence choice.
#[test]
fn an_import_keeps_the_presence_choice_of_this_pc() {
    let tmp = TempDir::new("store-import-presence");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    store.patch(Partition::Chat, &json!({"sharePresence": false, "presenceOnOnce": true})).unwrap();
    let incoming = Bundle::from_json(
        &json!({"format": "cyex-settings", "version": 1, "exported": "",
            "partitions": {"chat": {"sharePresence": true, "presenceOnOnce": false, "fontSize": 17}}})
        .to_string(),
    )
    .unwrap();
    store.import(incoming).unwrap();
    let chat = store.get(Partition::Chat);
    assert_eq!(chat["sharePresence"], false);
    assert_eq!(chat["presenceOnOnce"], true);
}

/// V107-Mo Recent settings searches never leave this PC, and an import keeps them.
#[test]
fn recent_searches_stay_on_this_pc() {
    let tmp = TempDir::new("store-recent-searches");
    let (mut store, _) = open(tmp.path(), &Arc::new(FakeClock::at(day(9))));
    store.patch(Partition::General, &json!({"recentSearches": ["font"]})).unwrap();
    let bundle = store.export(&[Partition::General]);
    assert!(bundle.partitions["general"].get("recentSearches").is_none());
    let incoming = Bundle::from_json(
        &json!({"format": "cyex-settings", "version": 1, "exported": "",
            "partitions": {"general": {"recentSearches": ["other"]}}})
        .to_string(),
    )
    .unwrap();
    store.import(incoming).unwrap();
    assert_eq!(store.get(Partition::General)["recentSearches"], json!(["font"]));
}

/// V114-38 The Discord webhook link never leaves in an export or share code, and an import
/// neither brings one nor takes yours away.
#[test]
fn discord_webhook_stays_on_this_pc() {
    let tmp = TempDir::new("store-discord-hook");
    let (mut store, _) = open(tmp.path(), &Arc::new(FakeClock::at(day(9))));
    let url = "https://discord.com/api/webhooks/1/secret-token";
    store.patch(Partition::Notifications, &json!({"discord": {"url": url, "scope": "favorites"}})).unwrap();
    assert_eq!(store.get(Partition::Notifications)["discord"]["url"], url);
    let bundle = store.export(&[Partition::Notifications]);
    assert!(!bundle.to_json().contains("secret-token"));
    assert!(bundle.partitions["notifications"].get("discord").is_none());
    let incoming = Bundle::from_json(
        &json!({"format": "cyex-settings", "version": 1, "exported": "",
            "partitions": {"notifications": {"discord": {"url": "https://discord.com/api/webhooks/9/theirs"}}}})
        .to_string(),
    )
    .unwrap();
    store.import(incoming).unwrap();
    assert_eq!(store.get(Partition::Notifications)["discord"]["url"], url);
    assert_eq!(store.get(Partition::Notifications)["discord"]["scope"], "favorites");
}

/// V116-10 Discord activity (and its never-share list) never leaves in an export or share code,
/// and an import can't turn it on or change it.
#[test]
fn discord_activity_stays_on_this_pc() {
    let tmp = TempDir::new("store-discord-activity");
    let (mut store, _) = open(tmp.path(), &Arc::new(FakeClock::at(day(9))));
    store
        .patch(Partition::General, &json!({"discord": {"share": false, "never": [{"id": "42", "login": "secretchan"}]}}))
        .unwrap();
    let bundle = store.export(&[Partition::General]);
    assert!(!bundle.to_json().contains("secretchan"));
    let incoming = Bundle::from_json(
        &json!({"format": "cyex-settings", "version": 1, "exported": "",
            "partitions": {"general": {"discord": {"share": true, "detail": "channel", "never": []}}}})
        .to_string(),
    )
    .unwrap();
    store.import(incoming).unwrap();
    let g = store.read::<General>(Partition::General);
    assert!(!g.discord.share);
    assert_eq!(g.discord.never.len(), 1);
}

/// V107-H4b Restoring a backup (before the searches existed, or older) keeps this PC's recent searches.
#[test]
fn restore_keeps_recent_searches() {
    let tmp = TempDir::new("store-restore-recent");
    let clock = Arc::new(FakeClock::at(day(4)));
    let (mut store, _) = open(tmp.path(), &clock);
    store.patch(Partition::General, &json!({"chatFontSize": 12})).unwrap();
    store.flush().unwrap();
    clock.advance_days(1);
    drop(open(tmp.path(), &clock)); // day 5's backup: font size 12, no searches
    let (mut store, _) = open(tmp.path(), &clock);
    store.patch(Partition::General, &json!({"chatFontSize": 20, "recentSearches": ["font"]})).unwrap();
    store.restore_backup(day(5)).unwrap();
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 12);
    assert_eq!(store.get(Partition::General)["recentSearches"], json!(["font"]));
}

#[test]
fn backup_rotation_across_days_and_restore() {
    let tmp = TempDir::new("store-rotation");
    let clock = Arc::new(FakeClock::at(day(1)));
    let (mut store, _) = open(tmp.path(), &clock);

    for size in 10..=15u8 {
        store
            .patch(Partition::General, &json!({"chatFontSize": size}))
            .unwrap();
        store.flush().unwrap();
        clock.advance_days(1);
    }
    // Day 1 had no files yet; days 2-6 were snapshotted; the newest three remain.
    assert_eq!(store.backups().unwrap(), vec![day(6), day(5), day(4)]);

    // Day 4's snapshot holds the state saved on day 3.
    store.restore_backup(day(4)).unwrap();
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 12);
    assert!(matches!(store.restore_backup(day(1)), Err(Error::NoBackup(_))));
}

#[test]
fn snapshot_before_restore_holds_unsaved_changes_and_restores() {
    let tmp = TempDir::new("store-snapshot");
    let clock = Arc::new(FakeClock::at(day(1)));
    let (mut store, _) = open(tmp.path(), &clock);
    store.patch(Partition::General, &json!({"chatFontSize": 11})).unwrap();
    let name = store.snapshot_now().unwrap().unwrap();
    assert_eq!(store.snapshots().unwrap(), vec![name.clone()]);
    assert!(store.backups().unwrap().iter().all(|d| *d == day(1)), "daily list ignores it");

    store.patch(Partition::General, &json!({"chatFontSize": 20})).unwrap();
    store.restore_snapshot(&name).unwrap();
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 11);
    assert!(matches!(store.restore_snapshot("../x"), Err(Error::NoBackup(_))));
}

/// V111-51 The upgrade copy is listed and restores; the daily rotation doesn't touch it.
#[test]
fn version_snapshot_is_listed_and_restores() {
    let tmp = TempDir::new("store-version-snap");
    let clock = Arc::new(FakeClock::at(day(1)));
    {
        let (mut store, _) = open(tmp.path(), &clock);
        store.patch(Partition::General, &json!({"chatFontSize": 11})).unwrap();
        store.flush().unwrap();
    }
    let name = Store::snapshot_for_version(tmp.path(), "0.1.10").unwrap().unwrap();
    let (mut store, _) = open(tmp.path(), &clock);
    assert_eq!(store.version_snapshots().unwrap(), vec![name.clone()]);
    assert!(store.snapshots().unwrap().is_empty());
    store.patch(Partition::General, &json!({"chatFontSize": 20})).unwrap();
    store.restore_snapshot(&name).unwrap();
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 11);
}

/// V107-Mc A restore (daily or snapshot) leaves accounts, plugins and the uploader as they are,
/// and Undo of it brings the rest back.
#[test]
fn restore_keeps_accounts_plugins_and_uploader_and_undo_works() {
    let tmp = TempDir::new("store-restore-local");
    let clock = Arc::new(FakeClock::at(day(4)));
    let (mut store, _) = open(tmp.path(), &clock);
    store.patch(Partition::General, &json!({"chatFontSize": 12})).unwrap();
    store.patch(Partition::Accounts, &json!({"list": [{"userId": "1", "login": "old"}]})).unwrap();
    store.flush().unwrap();
    clock.advance_days(1);
    drop(open(tmp.path(), &clock)); // day 5's backup holds "old"
    let (mut store, _) = open(tmp.path(), &clock);
    store.patch(Partition::General, &json!({"chatFontSize": 20})).unwrap();
    store.patch(Partition::Accounts, &json!({"list": [{"userId": "2", "login": "now"}]})).unwrap();
    let before = store.get(Partition::Plugins).clone();
    let uploader = store.get(Partition::Uploader).clone();
    let name = store.snapshot_now().unwrap().unwrap();

    let changed = store.restore_backup(day(5)).unwrap();
    assert!(changed.iter().all(|p| p.is_portable()));
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 12);
    assert_eq!(store.get(Partition::Accounts)["list"][0]["login"], "now");
    assert_eq!(store.get(Partition::Plugins), &before);
    assert_eq!(store.get(Partition::Uploader), &uploader);

    store.restore_snapshot(&name).unwrap();
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 20);
    assert_eq!(store.get(Partition::Accounts)["list"][0]["login"], "now");
}

/// V107-N10b A share code can't pick where the OBS status files go, or turn them on.
#[test]
fn an_import_keeps_the_obs_files_of_this_pc() {
    let tmp = TempDir::new("store-import-obs");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    let incoming = Bundle::from_json(
        &json!({"format": "cyex-settings", "version": 1, "exported": "",
            "partitions": {"streammanager": {"obs": {"enabled": true, "folder": "C:\\Windows"}, "chat": {"share": 0.5}}}})
        .to_string(),
    )
    .unwrap();
    store.import(incoming).unwrap();
    let sm = store.get(Partition::StreamManager);
    assert_eq!(sm["obs"], json!({"enabled": false, "folder": ""}));
    assert_eq!(sm["chat"]["share"], 0.5);
}

fn commands_bundle(commands: Value) -> Bundle {
    Bundle::from_json(
        &json!({"format": "cyex-settings", "version": 1, "exported": "", "partitions": {"commands": commands}}).to_string(),
    )
    .unwrap()
}

/// V110-F87 A share code or file from someone else can't arm anything: automations come in
/// switched off and its saved timers are left behind.
#[test]
fn an_import_arms_no_automations_or_timers() {
    use crate::schema::Commands;
    let tmp = TempDir::new("store-import-arms");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    let rule = json!({"channels": ["chan"], "trigger": "!hi", "response": "I was hacked", "count": 7});
    let timer = json!({"id": "t1", "channel": "chan", "account": "1", "atMs": 9_999_999_999_999_i64, "command": "/raid evil"});
    store.import(commands_bundle(json!({"automationsOn": true, "automations": [rule], "timers": [timer]}))).unwrap();
    let c: Commands = store.read(Partition::Commands);
    assert!(!c.automations_on, "off until the user switches them on");
    assert_eq!(c.automations.len(), 1, "the rules themselves come along");
    assert!(c.timers.is_empty());

    // The user switched them on and has a timer of their own: an import with other rules
    // switches them off again and leaves the timer alone.
    let mine = json!({"id": "mine", "channel": "chan", "account": "1", "atMs": 9_999_999_999_999_i64, "command": "/slowoff"});
    store.patch(Partition::Commands, &json!({"automationsOn": true, "timers": [mine]})).unwrap();
    let other = json!({"channels": ["chan"], "trigger": "!hi", "response": "/ban $1"});
    store.import(commands_bundle(json!({"automationsOn": true, "automations": [other], "timers": [timer]}))).unwrap();
    let c: Commands = store.read(Partition::Commands);
    assert!(!c.automations_on);
    assert_eq!(c.timers.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["mine"]);

    // Same rules, another custom command behind them: off too.
    store.patch(Partition::Commands, &json!({"automationsOn": true})).unwrap();
    let mut changed = store.get(Partition::Commands).clone();
    changed["lines"] = json!([{"enabled": true, "text": "/so /ban $1"}]);
    store.import(commands_bundle(changed)).unwrap();
    assert!(!store.read::<Commands>(Partition::Commands).automations_on);

    // An import can't switch them on, and off stays off.
    let same = store.get(Partition::Commands).clone();
    let mut on = same.clone();
    on["automationsOn"] = json!(true);
    store.import(commands_bundle(on)).unwrap();
    assert!(!store.read::<Commands>(Partition::Commands).automations_on);
}

/// V110-F87 Your own export read back changes nothing, so automations stay on; the file
/// itself carries no timers. A restore of a backup keeps all of it.
#[test]
fn your_own_commands_export_keeps_automations_on() {
    use crate::schema::Commands;
    let tmp = TempDir::new("store-import-own");
    let clock = Arc::new(FakeClock::at(day(4)));
    let (mut store, _) = open(tmp.path(), &clock);
    let rule = json!({"channels": ["chan"], "trigger": "!hi", "response": "hello", "count": 2});
    let timer = json!({"id": "t1", "channel": "chan", "account": "1", "atMs": 9_999_999_999_999_i64, "command": "/slowoff"});
    store.patch(Partition::Commands, &json!({"automationsOn": true, "automations": [rule], "timers": [timer]})).unwrap();
    let exported = store.export(&[Partition::Commands]);
    assert!(exported.partitions["commands"].get("timers").is_none());
    assert_eq!(exported.partitions["commands"]["automationsOn"], true);
    // The count ran on since the export.
    let mut ran = store.get(Partition::Commands).clone();
    ran["automations"][0]["count"] = json!(5);
    store.patch(Partition::Commands, &ran).unwrap();
    store.import(Bundle::from_share_code(&exported.to_share_code()).unwrap()).unwrap();
    let c: Commands = store.read(Partition::Commands);
    assert!(c.automations_on);
    assert_eq!(c.timers.len(), 1, "this PC's timer stays");

    // Restore: as saved, timers and all.
    store.flush().unwrap();
    clock.advance_days(1);
    drop(open(tmp.path(), &clock));
    let (mut store, _) = open(tmp.path(), &clock);
    store.patch(Partition::Commands, &json!({"automationsOn": false, "timers": []})).unwrap();
    store.restore_backup(day(5)).unwrap();
    let c: Commands = store.read(Partition::Commands);
    assert!(c.automations_on);
    assert_eq!(c.timers.len(), 1);
}

/// V107-N10a A file cut short comes back whole from the newest backup that reads; the day's
/// backup never takes the broken copy.
#[test]
fn a_file_cut_short_comes_back_from_the_backup() {
    let tmp = TempDir::new("store-recover");
    let clock = Arc::new(FakeClock::at(day(8)));
    let (mut store, _) = open(tmp.path(), &clock);
    store.patch(Partition::General, &json!({"chatFontSize": 14})).unwrap();
    store.flush().unwrap();
    clock.advance_days(1);
    drop(open(tmp.path(), &clock)); // day 9's backup holds the good file
    fs::write(tmp.path().join("general.json"), "{\"chatFontS").unwrap();
    clock.advance_days(1);
    let (mut store, report) = open(tmp.path(), &clock);
    assert_eq!(report.restored, vec![(Partition::General, day(9))]);
    assert!(report.reset.is_empty() && report.io_errors.is_empty());
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 14);
    assert!(tmp.path().join("general.broken-20261010-120000.json").exists());
    assert!(!tmp.path().join("backups/2026-10-10/general.json").exists());
    store.flush().unwrap();
    let (_, report) = open(tmp.path(), &clock);
    assert!(report.restored.is_empty() && report.reset.is_empty());
}

/// V110-F56 A snapshot dated after today (the clock was ahead once) is not the newest good copy.
#[test]
fn a_future_dated_backup_is_not_used_to_recover() {
    let tmp = TempDir::new("store-recover-future");
    let clock = Arc::new(FakeClock::at(day(9)));
    let now = tmp.path().join("backups/2026-10-09");
    let future = tmp.path().join("backups/2026-10-20");
    fs::create_dir_all(&now).unwrap();
    fs::create_dir_all(&future).unwrap();
    fs::write(now.join("general.json"), r#"{"chatFontSize": 13}"#).unwrap();
    fs::write(future.join("general.json"), r#"{"chatFontSize": 17}"#).unwrap();
    fs::write(tmp.path().join("general.json"), "").unwrap();
    let (store, report) = open(tmp.path(), &clock);
    assert_eq!(report.restored, vec![(Partition::General, day(9))]);
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 13);
}

/// V110-F56 Only the newest five `.broken-*` files of a partition stay.
#[test]
fn old_broken_files_are_pruned() {
    let tmp = TempDir::new("store-broken-prune");
    for i in 0..8 {
        fs::write(tmp.path().join(format!("general.broken-2026100{i}-120000.json")), "x").unwrap();
    }
    fs::write(tmp.path().join("chat.broken-20261001-120000.json"), "x").unwrap();
    prune_broken(&tmp.path().join("general.json"), BROKEN_KEEP);
    let left = |stem: &str| {
        fs::read_dir(tmp.path()).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with(stem)).count()
    };
    assert_eq!(left("general.broken-"), 5);
    assert_eq!(left("chat.broken-"), 1);
    assert!(tmp.path().join("general.broken-20261007-120000.json").exists());
    assert!(!tmp.path().join("general.broken-20261002-120000.json").exists());
}

#[test]
fn no_readable_backup_still_means_defaults() {
    let tmp = TempDir::new("store-recover-none");
    fs::write(tmp.path().join("general.json"), "").unwrap();
    let clock = Arc::new(FakeClock::at(day(9)));
    let (store, report) = open(tmp.path(), &clock);
    assert_eq!(report.reset, vec![Partition::General]);
    assert!(report.restored.is_empty());
    assert_eq!(store.read::<General>(Partition::General), General::default());
}

/// V107-N10a A backup that can't be written (here `backups` is a file) doesn't stop the start.
#[test]
fn a_failed_backup_at_start_is_reported_not_fatal() {
    let tmp = TempDir::new("store-backup-blocked");
    fs::write(tmp.path().join("general.json"), r#"{"chatFontSize": 15}"#).unwrap();
    fs::write(tmp.path().join("backups"), "not a folder").unwrap();
    let clock = Arc::new(FakeClock::at(day(9)));
    let (store, report) = Store::open(tmp.path(), clock).expect("starts anyway");
    assert_eq!(report.io_errors.len(), 1);
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 15);
}

// V106-33 The old mentions fold into Highlights.
mod merge {
    use super::*;
    use crate::schema::Highlights;

    const OLD_HIGHLIGHTS: &str = r##"{"mention": {"enabled": true, "color": "#ff0000ff"}, "lookalikes": true,
        "phrases": [{"pattern": "hello"}, {"pattern": "a+", "regex": true}], "users": [{"login": "bob"}]}"##;
    const OLD_MENTIONS: &str = r##"{"me": {"sound": false, "color": "#00ff00"},
        "list": [{"pattern": "cyex", "flavor": "python", "regex": true}, {"pattern": "hello"}],
        "global": true, "globalList": [{"pattern": "deck", "soundFile": "C:\\s\\g.wav"}]}"##;

    fn write(dir: &Path, name: &str, text: &str) {
        fs::write(dir.join(name), text).unwrap();
    }

    fn highlights(store: &Store) -> Highlights {
        store.read(Partition::Highlights)
    }

    fn patterns(list: &[crate::schema::PhraseRule]) -> Vec<&str> {
        list.iter().map(|p| p.pattern.as_str()).collect()
    }

    fn bundle(partitions: Value) -> Bundle {
        Bundle::from_json(
            &json!({"format": "cyex-settings", "version": 1, "exported": "", "partitions": partitions})
                .to_string(),
        )
        .unwrap()
    }

    fn v105(dir: &Path) {
        write(dir, "highlights.json", OLD_HIGHLIGHTS);
        write(dir, "mentions.json", OLD_MENTIONS);
    }

    fn file(dir: &Path, name: &str) -> String {
        fs::read_to_string(dir.join(name)).unwrap()
    }

    #[test]
    fn fresh_user_merges_nothing() {
        let tmp = TempDir::new("merge-fresh");
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, report) = open(tmp.path(), &clock);
        assert!(report.merged.is_none() && !report.old_mentions_unreadable);
        let h = highlights(&store);
        assert!(h.me.alert.sound && !h.replies.alert.sound);
        assert!(h.me.alert.show && h.replies.alert.show);
        assert!(h.mentions_merged && h.duplicates_asked);
        store.flush().unwrap();
        assert!(!tmp.path().join("highlights.json").exists(), "nothing written");
    }

    #[test]
    fn v105_folder_is_merged_once() {
        let tmp = TempDir::new("merge-v105");
        v105(tmp.path());
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, report) = open(tmp.path(), &clock);
        let r = report.merged.unwrap();
        assert_eq!((r.from_mentions, r.from_highlights, r.global, r.duplicates, r.cut), (2, 2, 1, 1, 0));
        let h = highlights(&store);
        assert_eq!(patterns(&h.phrases), ["cyex", "hello", "hello", "a+"]);
        assert_eq!(h.me.alert.color, "#00ff00");
        assert!(h.me.alert.sound && !h.replies.alert.sound, "V106-09");
        assert_eq!(h.users[0].login, "bob");
        // L35 A Windows sound file doesn't survive on Linux.
        let g = if cfg!(windows) { "C:\\s\\g.wav" } else { "" };
        assert!(h.global && h.global_list[0].alert.sound_file == g);
        assert!(!h.duplicates_asked);
        store.flush().unwrap();
        let saved: Value = serde_json::from_str(&file(tmp.path(), "highlights.json")).unwrap();
        assert_eq!(saved["mentionsMerged"], true);
        assert_eq!(file(tmp.path(), "mentions.json"), OLD_MENTIONS, "untouched");

        // Runs once.
        let (again, report) = open(tmp.path(), &clock);
        assert!(report.merged.is_none());
        assert_eq!(highlights(&again), h);
    }

    #[test]
    fn mentions_only_file_is_merged() {
        let tmp = TempDir::new("merge-mentions-only");
        write(tmp.path(), "mentions.json", OLD_MENTIONS);
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, report) = open(tmp.path(), &clock);
        assert_eq!(report.merged.unwrap().from_mentions, 2);
        let h = highlights(&store);
        assert_eq!(patterns(&h.phrases), ["cyex", "hello"]);
        assert_eq!(h.phrases[0].flavor, crate::schema::RegexFlavor::Python);
        assert!(h.global && h.me.alert.color == "#00ff00");
        store.flush().unwrap();
        let saved: Value = serde_json::from_str(&file(tmp.path(), "highlights.json")).unwrap();
        assert_eq!(saved["mentionsMerged"], true);
        assert_eq!(file(tmp.path(), "mentions.json"), OLD_MENTIONS);
    }

    #[test]
    fn unreadable_mentions_file_is_left_as_is() {
        let tmp = TempDir::new("merge-unreadable");
        write(tmp.path(), "highlights.json", OLD_HIGHLIGHTS);
        write(tmp.path(), "mentions.json", "{ nope");
        let clock = Arc::new(FakeClock::at(day(9)));
        let (_, report) = open(tmp.path(), &clock);
        assert!(report.old_mentions_unreadable);
        assert_eq!(report.merged.unwrap().from_highlights, 2);
        assert_eq!(file(tmp.path(), "mentions.json"), "{ nope");
    }

    #[test]
    fn leftover_broken_mentions_not_flagged_after_merge() {
        // R20 Highlights already carry the merged mark: mentions.json isn't read.
        let tmp = TempDir::new("merge-leftover-broken");
        v105(tmp.path());
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, _) = open(tmp.path(), &clock);
        store.flush().unwrap();
        write(tmp.path(), "mentions.json", "{ nope");
        let (_, report) = open(tmp.path(), &clock);
        assert!(!report.old_mentions_unreadable);
        assert!(report.merged.is_none());
    }

    #[test]
    fn restore_with_unreadable_mentions_file_flags_it() {
        // R20 restore_from flags a broken snapshot mentions.json like open does.
        let tmp = TempDir::new("merge-restore-unreadable");
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, _) = open(tmp.path(), &clock);
        let snap = backup::snapshot_dir(tmp.path(), day(9));
        fs::create_dir_all(&snap).unwrap();
        write(&snap, "highlights.json", OLD_HIGHLIGHTS);
        write(&snap, "mentions.json", "{ nope");
        store.restore_backup(day(9)).unwrap();
        assert!(store.old_mentions_unreadable());
        assert_eq!(patterns(&highlights(&store).phrases), ["hello", "a+"]);
    }

    #[test]
    fn reset_never_merges_again() {
        let tmp = TempDir::new("merge-reset");
        v105(tmp.path());
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, _) = open(tmp.path(), &clock);
        store.flush().unwrap();
        store.reset(Partition::Highlights);
        store.flush().unwrap();
        let (store, report) = open(tmp.path(), &clock);
        assert!(report.merged.is_none());
        assert_eq!(highlights(&store), Highlights::default());
    }

    #[test]
    fn backup_before_merge() {
        let tmp = TempDir::new("merge-backup");
        v105(tmp.path());
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, _) = open(tmp.path(), &clock);
        store.flush().unwrap();
        let snap = backup::snapshot_dir(tmp.path(), day(9));
        assert_eq!(file(&snap, "highlights.json"), OLD_HIGHLIGHTS);
        assert_eq!(file(&snap, "mentions.json"), OLD_MENTIONS);
    }

    #[test]
    fn name_and_replies_always_in_mentions_tab() {
        let tmp = TempDir::new("merge-show");
        write(tmp.path(), "mentions.json", r#"{"me": {"show": false}}"#);
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, _) = open(tmp.path(), &clock);
        assert!(highlights(&store).me.alert.show && highlights(&store).replies.alert.show);
        store
            .patch(Partition::Highlights, &json!({"me": {"show": false}, "replies": {"show": false}}))
            .unwrap();
        assert!(highlights(&store).me.alert.show && highlights(&store).replies.alert.show);
    }

    #[test]
    fn import_v105_bundle() {
        let tmp = TempDir::new("merge-import-v105");
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, _) = open(tmp.path(), &clock);
        let parsed = |t: &str| serde_json::from_str::<Value>(t).unwrap();
        let got = store
            .import(bundle(json!({"highlights": parsed(OLD_HIGHLIGHTS), "mentions": parsed(OLD_MENTIONS)})))
            .unwrap();
        assert_eq!(got, vec![Partition::Highlights]);
        let h = highlights(&store);
        assert_eq!(patterns(&h.phrases), ["cyex", "hello", "hello", "a+"]);
        assert!(h.global && h.me.alert.sound && h.me.alert.color == "#00ff00");
    }

    #[test]
    fn import_mentions_only_bundle() {
        let tmp = TempDir::new("merge-import-mentions");
        v105(tmp.path());
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, _) = open(tmp.path(), &clock);
        let got = store
            .import(bundle(json!({"mentions": {"me": {"color": "#abcdef"},
                "list": [{"pattern": "cyex", "flavor": "python", "regex": true}, {"pattern": "new"}]}})))
            .unwrap();
        assert_eq!(got, vec![Partition::Highlights]);
        let h = highlights(&store);
        assert_eq!(patterns(&h.phrases), ["new", "cyex", "hello", "hello", "a+"], "exact copies skipped");
        assert_eq!(h.me.alert.color, "#abcdef");
        assert!(!h.global && h.global_list.is_empty(), "global replaced");
        assert_eq!(h.users[0].login, "bob", "the rest kept");
    }

    #[test]
    fn import_highlights_only_old_bundle() {
        let tmp = TempDir::new("merge-import-highlights");
        v105(tmp.path());
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, _) = open(tmp.path(), &clock);
        store.patch(Partition::Highlights, &json!({"me": {"sound": false}})).unwrap();
        let before = highlights(&store);
        store
            .import(bundle(
                json!({"highlights": {"phrases": [{"pattern": "x"}, {"pattern": "y+", "regex": true}]}}),
            ))
            .unwrap();
        let h = highlights(&store);
        assert_eq!(patterns(&h.phrases), ["x", "y+"]);
        assert!(h.phrases[0].whole_word && !h.phrases[1].whole_word);
        assert_eq!((&h.me, &h.replies), (&before.me, &before.replies));
        assert_eq!((h.global, &h.global_list), (before.global, &before.global_list));
    }

    #[test]
    fn share_code_old_bundle() {
        let tmp = TempDir::new("merge-share");
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, _) = open(tmp.path(), &clock);
        let old = serde_json::from_str::<Value>(OLD_MENTIONS).unwrap();
        let code = bundle(json!({ "mentions": old })).to_share_code();
        store.import(Bundle::from_share_code(&code).unwrap()).unwrap();
        assert_eq!(patterns(&highlights(&store).phrases), ["cyex", "hello"]);
    }

    #[test]
    fn restore_v105_daily_backup() {
        let tmp = TempDir::new("merge-restore-v105");
        v105(tmp.path());
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, _) = open(tmp.path(), &clock);
        let merged = highlights(&store);
        store.reset(Partition::Highlights);
        store.restore_backup(day(9)).unwrap();
        assert_eq!(highlights(&store), merged);
    }

    #[test]
    fn restore_v106_snapshot_ignores_stale_mentions() {
        let tmp = TempDir::new("merge-restore-v106");
        v105(tmp.path());
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, _) = open(tmp.path(), &clock);
        store.flush().unwrap();
        let merged = highlights(&store);
        let name = store.snapshot_now().unwrap().unwrap();
        assert!(backup::named_dir(tmp.path(), &name).join("mentions.json").is_file());
        store.reset(Partition::Highlights);
        store.restore_snapshot(&name).unwrap();
        assert_eq!(highlights(&store), merged, "no second merge, no doubled words");
    }

    #[test]
    fn corrupt_highlights_still_folds_mentions() {
        // R7 The old mention words are kept on top of the fresh defaults, once.
        let tmp = TempDir::new("merge-corrupt-highlights");
        write(tmp.path(), "highlights.json", "{ nope");
        write(tmp.path(), "mentions.json", OLD_MENTIONS);
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, report) = open(tmp.path(), &clock);
        assert_eq!(report.reset, vec![Partition::Highlights]);
        assert!(report.merged.is_some());
        let kept = highlights(&store);
        assert!(patterns(&kept.phrases).contains(&"cyex"));
        store.flush().unwrap();
        let saved: Value = serde_json::from_str(&file(tmp.path(), "highlights.json")).unwrap();
        assert_eq!(saved["mentionsMerged"], true);
        let (again, report) = open(tmp.path(), &clock);
        assert!(report.merged.is_none());
        assert_eq!(highlights(&again), kept);
    }

    #[test]
    fn restore_with_misshaped_mentions() {
        let tmp = TempDir::new("merge-restore-bad-mentions");
        v105(tmp.path());
        let clock = Arc::new(FakeClock::at(day(9)));
        let (mut store, _) = open(tmp.path(), &clock);
        store.flush().unwrap();
        let merged = highlights(&store);
        let snap = backup::snapshot_dir(tmp.path(), day(9));
        write(&snap, "highlights.json", OLD_HIGHLIGHTS);
        write(&snap, "mentions.json", "[1, 2]");
        store.reset(Partition::Highlights);
        assert!(!store.old_mentions_unreadable());
        store.restore_backup(day(9)).unwrap();
        assert!(store.old_mentions_unreadable());
        assert_eq!(patterns(&highlights(&store).phrases), ["hello", "a+"]);
        assert_ne!(highlights(&store), merged);
    }

    #[test]
    fn export_import_round_trip() {
        let a_dir = TempDir::new("merge-export-a");
        let b_dir = TempDir::new("merge-export-b");
        v105(a_dir.path());
        let clock = Arc::new(FakeClock::at(day(9)));
        let (a, _) = open(a_dir.path(), &clock);
        let out = a.export(&Partition::ALL);
        assert!(!out.partitions.contains_key("mentions"));
        let (mut b, _) = open(b_dir.path(), &clock);
        b.import(Bundle::from_json(&out.to_json()).unwrap()).unwrap();
        assert_eq!(highlights(&b), highlights(&a));
    }
}

/// V108-C02 An old file with the one joins-and-leaves toggle on loads with both new ones on,
/// is rewritten without the old field, and today's backup keeps the file as it was.
#[test]
fn v108_02_old_joins_leaves_is_rewritten_once() {
    let tmp = TempDir::new("store-joins-parts");
    let old = r#"{"joinsLeaves":true,"presenceOnOnce":true,"sharePresence":false}"#;
    fs::write(tmp.path().join("chat.json"), old).unwrap();
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    let chat = store.read::<Chat>(Partition::Chat);
    assert!(chat.joins && chat.parts && !chat.share_presence);
    store.flush().unwrap();
    let saved: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(tmp.path().join("chat.json")).unwrap()).unwrap();
    assert!(saved.get("joinsLeaves").is_none());
    assert_eq!(saved["joins"], json!(true));
    assert_eq!(saved["parts"], json!(true));
    store.patch(Partition::Chat, &json!({"parts": false})).unwrap();
    store.flush().unwrap();
    let (again, _) = open(tmp.path(), &clock);
    let chat = again.read::<Chat>(Partition::Chat);
    assert!(chat.joins && !chat.parts);
}

/// V110-F82 A file that can't be read at start is left alone: defaults in memory, nothing
/// written over it, not even after edits.
#[test]
fn an_unreadable_file_is_never_written_over() {
    let tmp = TempDir::new("store-locked");
    let clock = Arc::new(FakeClock::at(day(9)));
    let file = tmp.path().join(Partition::Chat.file_name());
    fs::write(&file, r#"{"alternateLines": true}"#).unwrap();
    let locked = |_: &Path| -> std::io::Result<Vec<u8>> {
        Err(std::io::Error::from_raw_os_error(32))
    };
    let (mut store, report) =
        Store::open_with(tmp.path(), clock.clone(), &locked, std::time::Duration::ZERO).unwrap();
    assert_eq!(report.blocked, vec![Partition::Chat]);
    assert!(report.reset.is_empty() && report.restored.is_empty());
    assert!(!store.is_dirty());
    store.patch(Partition::Chat, &json!({"alternateLines": false})).unwrap();
    store.mark_dirty(Partition::Chat);
    assert!(!store.is_dirty());
    store.flush().unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), r#"{"alternateLines": true}"#);
    assert!(!fs::read_dir(tmp.path()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains("broken")));
}

/// V110-F82 A read that fails once and then works is retried; nothing is blocked.
#[test]
fn a_briefly_locked_file_is_read_after_a_retry() {
    let tmp = TempDir::new("store-retry");
    let clock = Arc::new(FakeClock::at(day(9)));
    fs::write(tmp.path().join(Partition::General.file_name()), r#"{"chatFontSize": 15}"#).unwrap();
    let tries = std::cell::Cell::new(0);
    let flaky = |p: &Path| -> std::io::Result<Vec<u8>> {
        if p.ends_with(Partition::General.file_name()) && tries.replace(tries.get() + 1) == 0 {
            return Err(std::io::Error::from_raw_os_error(32));
        }
        fs::read(p)
    };
    let (store, report) =
        Store::open_with(tmp.path(), clock.clone(), &flaky, std::time::Duration::ZERO).unwrap();
    assert!(report.blocked.is_empty());
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 15);
}

/// V110-F82 A folder where `chat.json` should be is reported as blocked and left as it is.
#[test]
fn a_folder_in_place_of_a_file_is_blocked_not_absent() {
    let tmp = TempDir::new("store-dir-in-way");
    let clock = Arc::new(FakeClock::at(day(9)));
    let blocked = tmp.path().join(Partition::Chat.file_name());
    fs::create_dir(&blocked).unwrap();
    let (mut store, report) = open(tmp.path(), &clock);
    assert_eq!(report.blocked, vec![Partition::Chat]);
    store.mark_dirty(Partition::Chat);
    assert!(!store.is_dirty());
    assert!(blocked.is_dir());
}

/// V110-F82 A UTF-8 BOM, UTF-16 with a BOM and a plain file all read.
#[test]
fn bom_and_utf16_files_read() {
    let json = r#"{"chatFontSize": 17}"#;
    let mut bom = vec![0xEF, 0xBB, 0xBF];
    bom.extend_from_slice(json.as_bytes());
    let le: Vec<u8> = [0xFF, 0xFE].into_iter().chain(json.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let be: Vec<u8> = [0xFE, 0xFF].into_iter().chain(json.encode_utf16().flat_map(u16::to_be_bytes)).collect();
    for bytes in [bom, le, be, json.as_bytes().to_vec()] {
        assert_eq!(parse_bytes(&bytes).unwrap()["chatFontSize"], 17);
    }
    assert!(matches!(parse_bytes(&[0xFF, 0xFE, 0x00]), Err(Error::Json(_))));
    assert!(parse_bytes(b"\xFF\xFFnot").is_err());
}

/// V110-F82 A BOM file keeps its values instead of resetting the partition.
#[test]
fn a_bom_file_is_not_reset() {
    let tmp = TempDir::new("store-bom");
    let clock = Arc::new(FakeClock::at(day(9)));
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(br#"{"chatFontSize": 17}"#);
    fs::write(tmp.path().join(Partition::General.file_name()), bytes).unwrap();
    let (store, report) = open(tmp.path(), &clock);
    assert!(report.reset.is_empty());
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 17);
}

/// V110-A40 A command variable that comes in an import is flagged "from outside"; one this PC
/// already holds with the same text, and a restore, keep what they have.
#[test]
fn imported_variables_are_flagged_from_outside() {
    use crate::schema::Commands;
    let tmp = TempDir::new("store-import-vars");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    store.patch(Partition::Commands, &json!({"vars": {"mine": "hello"}})).unwrap();
    store
        .import(commands_bundle(json!({"vars": {"mine": "hello", "evil": "/ban x", "empty": ""}})))
        .unwrap();
    let c: Commands = store.read(Partition::Commands);
    assert_eq!(c.vars["mine"], "hello", "same text as here: left as it was");
    assert_eq!(c.vars["evil"], flag_var("/ban x"));
    assert!(c.vars["evil"].starts_with('\u{FDD0}'));
    assert_eq!(c.vars["empty"], "");
    // A mark already in the incoming text is not doubled.
    assert_eq!(flag_var(&flag_var("a")), flag_var("a"));
}

/// V110-A43 A list over its cap is still imported (the first rows), and the result says so.
#[test]
fn an_import_over_a_cap_keeps_the_first_rows_and_says_so() {
    use crate::schema::Commands;
    let tmp = TempDir::new("store-import-caps");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    let rows: Vec<Value> = (0..503).map(|i| json!(format!("/c{i} hi"))).collect();
    let (parts, notes) = store.import_noted(commands_bundle(json!({"lines": rows}))).unwrap();
    assert_eq!(parts, [Partition::Commands]);
    assert_eq!(notes, ["Kept the first 500 commands."]);
    let c: Commands = store.read(Partition::Commands);
    assert_eq!(c.lines.len(), 500);
    assert_eq!(c.lines[0].text, "/c0 hi");
    // Within the caps: nothing to say.
    let (_, notes) = store.import_noted(commands_bundle(json!({"lines": ["/a b"]}))).unwrap();
    assert!(notes.is_empty());
}

/// V110-A44 A cut-off tabs.json keeps every complete tab (before any backup is tried); its file
/// is set aside and the start says how many were kept.
#[test]
fn a_cut_off_tabs_file_keeps_its_complete_tabs() {
    use crate::schema::Tabs;
    let tmp = TempDir::new("store-rescue-tabs");
    let clock = Arc::new(FakeClock::at(day(9)));
    let tab = |id: &str| json!({"id": id, "columns": [{"size": 1.0, "tiles": [{"id": format!("t{id}"), "channel": {"id": "1", "login": "a", "name": "A"}}]}]});
    let full = serde_json::to_string_pretty(&json!({"tabs": [tab("a"), tab("b"), tab("c")]})).unwrap();
    fs::write(tmp.path().join("tabs.json"), &full[..full.rfind("\"columns\"").unwrap()]).unwrap();
    let (store, report) = open(tmp.path(), &clock);
    assert_eq!(report.rescued, [(Partition::Tabs, 2)]);
    assert!(report.reset.is_empty() && report.restored.is_empty());
    let tabs: Tabs = store.read(Partition::Tabs);
    assert_eq!(tabs.tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    assert!(tmp.path().join("tabs.broken-20261009-120000.json").exists());
    assert!(store.is_dirty());
}

/// V110-N1 (A1-1) A tabs file cut inside a two-byte character still keeps its complete tabs.
#[test]
fn a_tabs_file_cut_inside_a_character_is_rescued() {
    use crate::schema::Tabs;
    let tmp = TempDir::new("store-rescue-tabs-utf8");
    let clock = Arc::new(FakeClock::at(day(9)));
    let tab = |id: &str, name: &str| json!({"id": id, "columns": [{"size": 1.0, "tiles": [{"id": format!("t{id}"), "channel": {"id": "1", "login": "a", "name": name}}]}]});
    let full = serde_json::to_string_pretty(&json!({"tabs": [tab("a", "A"), tab("b", "Café")]})).unwrap();
    let bytes = full.as_bytes();
    let at = full.find("é").unwrap() + 1;
    fs::write(tmp.path().join("tabs.json"), &bytes[..at]).unwrap();
    let (store, report) = open(tmp.path(), &clock);
    assert_eq!(report.rescued, [(Partition::Tabs, 1)]);
    let tabs: Tabs = store.read(Partition::Tabs);
    assert_eq!(tabs.tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a"]);
}

/// V110-N1 (A1-2) Import and restore_broken on a partition blocked at start fail with the
/// restart sentence and change nothing.
#[test]
fn import_and_restore_broken_refuse_a_blocked_partition() {
    let tmp = TempDir::new("store-blocked-apply");
    let clock = Arc::new(FakeClock::at(day(9)));
    fs::create_dir(tmp.path().join(Partition::Chat.file_name())).unwrap();
    fs::write(tmp.path().join("chat.broken-20261001-090000.json"), r#"{"alternateLines": true}"#).unwrap();
    let (mut store, report) = open(tmp.path(), &clock);
    assert_eq!(report.blocked, vec![Partition::Chat]);
    let before: Chat = store.read(Partition::Chat);
    let bundle = Bundle::new(BTreeMap::from([("chat".to_owned(), json!({"alternateLines": true}))]), clock.now());
    let err = store.import(bundle).unwrap_err();
    assert!(matches!(err, Error::Blocked));
    assert_eq!(err.to_string(), "That settings file couldn’t be opened when the app started. Use Retry on the notice, or restart, before changing it.");
    assert!(matches!(store.restore_broken("chat.broken-20261001-090000.json"), Err(Error::Blocked)));
    assert_eq!(store.read::<Chat>(Partition::Chat), before);
}

/// V110-N6 A folder in the way is removed: Retry reads the file, the partition loads, saves again.
#[test]
fn retry_blocked_recovers_a_file_that_opens_now() {
    let tmp = TempDir::new("store-retry-blocked");
    let clock = Arc::new(FakeClock::at(day(9)));
    let path = tmp.path().join(Partition::General.file_name());
    fs::create_dir(&path).unwrap();
    let (mut store, report) = open(tmp.path(), &clock);
    assert_eq!(report.blocked, vec![Partition::General]);
    assert!(store.retry_blocked().is_empty());
    assert_eq!(store.blocked_partitions(), vec![Partition::General]);
    fs::remove_dir(&path).unwrap();
    fs::write(&path, [&[0xEF, 0xBB, 0xBF][..], br#"{"chatFontSize": 15}"#].concat()).unwrap();
    assert_eq!(store.retry_blocked(), vec![Partition::General]);
    assert!(store.blocked_partitions().is_empty());
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 15);
    store.patch(Partition::General, &json!({"chatFontSize": 16})).unwrap();
    assert!(store.is_dirty());
}

/// V110-N6 Still shut: stays blocked, the file is not touched, nothing is set aside.
#[test]
fn retry_blocked_leaves_a_still_unreadable_file_alone() {
    let tmp = TempDir::new("store-retry-still");
    let clock = Arc::new(FakeClock::at(day(9)));
    let path = tmp.path().join(Partition::Chat.file_name());
    fs::create_dir(&path).unwrap();
    let (mut store, _) = open(tmp.path(), &clock);
    assert!(store.retry_blocked().is_empty());
    assert_eq!(store.blocked_partitions(), vec![Partition::Chat]);
    store.mark_dirty(Partition::Chat);
    assert!(!store.is_dirty());
    assert!(path.is_dir());
    assert!(!fs::read_dir(tmp.path()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains("broken")));
}

/// V110-A44 `.broken-*` files older than 30 days go at start; newer ones stay.
#[test]
fn broken_files_older_than_thirty_days_are_removed_at_start() {
    let tmp = TempDir::new("store-broken-age");
    let clock = Arc::new(FakeClock::at(day(9)));
    // The fake day is 2026/10/09: 30 days back is 2026/09/09.
    for name in ["general.broken-20260908-120000.json", "tabs.broken-20260909-120000.json", "chat.broken-20261001-120000.json", "notes.broken-x.json"] {
        fs::write(tmp.path().join(name), "x").unwrap();
    }
    let _ = open(tmp.path(), &clock);
    assert!(!tmp.path().join("general.broken-20260908-120000.json").exists());
    assert!(tmp.path().join("tabs.broken-20260909-120000.json").exists());
    assert!(tmp.path().join("chat.broken-20261001-120000.json").exists());
    assert!(tmp.path().join("notes.broken-x.json").exists());
}

/// V110-A44 The listing shows the set-aside files, newest first, and nothing else.
#[test]
fn broken_files_are_listed_newest_first() {
    let tmp = TempDir::new("store-broken-list");
    let clock = Arc::new(FakeClock::at(day(9)));
    for (name, text) in [
        ("general.broken-20261001-090000.json", "{"),
        ("tabs.broken-20261008-231500.json", "abc"),
        ("accounts.broken-20261008-231500.json", "x"),
        ("chat.broken-oops.json", "x"),
        ("notes.txt", "x"),
    ] {
        fs::write(tmp.path().join(name), text).unwrap();
    }
    let (store, _) = open(tmp.path(), &clock);
    let list = store.broken_files();
    assert_eq!(
        list.iter().map(|f| (f.name.as_str(), f.partition, f.when.as_str(), f.size)).collect::<Vec<_>>(),
        [
            ("tabs.broken-20261008-231500.json", Partition::Tabs, "2026/10/08 23:15", 3),
            ("general.broken-20261001-090000.json", Partition::General, "2026/10/01 09:00", 1),
        ]
    );
}

/// V110-A44 Restoring takes a name from the listing; a path or any other file is refused.
#[test]
fn restoring_a_broken_file_takes_only_listed_names() {
    let tmp = TempDir::new("store-broken-names");
    let clock = Arc::new(FakeClock::at(day(9)));
    fs::write(tmp.path().join("general.broken-20261001-090000.json"), r#"{"chatFontSize": 17}"#).unwrap();
    fs::write(tmp.path().join("secret.json"), r#"{"chatFontSize": 18}"#).unwrap();
    let (mut store, _) = open(tmp.path(), &clock);
    for bad in ["../secret.json", "secret.json", "general.json", "general.broken-20261001-090000.json/..", "general.broken-20261002-090000.json", ""] {
        assert!(matches!(store.restore_broken(bad), Err(Error::Unreadable)), "{bad}");
    }
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, General::default().chat_font_size);
    assert_eq!(store.restore_broken("general.broken-20261001-090000.json").unwrap(), Partition::General);
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 17);
    assert!(store.is_dirty());
    assert!(tmp.path().join("general.broken-20261001-090000.json").exists(), "the file stays");
}

/// V110-A44 A file that can't be read at all says so and changes nothing.
#[test]
fn an_unreadable_broken_file_changes_nothing() {
    let tmp = TempDir::new("store-broken-garbage");
    let clock = Arc::new(FakeClock::at(day(9)));
    fs::write(tmp.path().join("chat.broken-20261001-090000.json"), "not json at all").unwrap();
    fs::write(tmp.path().join("tabs.broken-20261001-090000.json"), "{\"tabs\": [{\"id\": \"a\", \"colu").unwrap();
    let (mut store, _) = open(tmp.path(), &clock);
    store.flush().unwrap(); // V115-01 a new install writes its Appearance first
    let before = store.all().clone();
    assert!(matches!(store.restore_broken("chat.broken-20261001-090000.json"), Err(Error::Unreadable)));
    assert!(matches!(store.restore_broken("tabs.broken-20261001-090000.json"), Err(Error::Unreadable)));
    assert_eq!(store.all(), &before);
    assert!(!store.is_dirty());
}

/// V110-A44 A cut-off tabs file comes back by its complete tabs; a chat file with one wrong
/// value comes back by the fields that read.
#[test]
fn a_broken_tabs_or_chat_file_is_restored_as_far_as_it_reads() {
    use crate::schema::Tabs;
    let tmp = TempDir::new("store-broken-rescue");
    let clock = Arc::new(FakeClock::at(day(9)));
    let tab = |id: &str| json!({"id": id, "columns": [{"size": 1.0, "tiles": [{"id": format!("t{id}"), "channel": {"id": "1", "login": "a", "name": "A"}}]}]});
    let full = serde_json::to_string_pretty(&json!({"tabs": [tab("a"), tab("b"), tab("c")]})).unwrap();
    fs::write(tmp.path().join("tabs.broken-20261001-090000.json"), &full[..full.rfind("\"columns\"").unwrap()]).unwrap();
    fs::write(tmp.path().join("chat.broken-20261001-090000.json"), r#"{"screenReader": true, "scrollback": "many"}"#).unwrap();
    let (mut store, _) = open(tmp.path(), &clock);
    store.restore_broken("tabs.broken-20261001-090000.json").unwrap();
    let tabs: Tabs = store.read(Partition::Tabs);
    assert_eq!(tabs.tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    store.restore_broken("chat.broken-20261001-090000.json").unwrap();
    assert!(store.read::<Chat>(Partition::Chat).screen_reader);
    assert_eq!(store.read::<Chat>(Partition::Chat).scrollback, 1000);
}

/// V110-A11 Screen reader mode is a chat setting: off by default, and it travels in exports
/// and share codes.
#[test]
fn screen_reader_mode_is_stored_and_exported() {
    let tmp = TempDir::new("store-screen-reader");
    let clock = Arc::new(FakeClock::at(day(1)));
    let (mut store, _) = open(tmp.path(), &clock);
    assert!(!store.read::<Chat>(Partition::Chat).screen_reader);
    assert_eq!(store.get(Partition::Chat)["screenReader"], json!(false));
    store.patch(Partition::Chat, &json!({"screenReader": true})).unwrap();
    store.flush().unwrap();
    let code = store.export(&[Partition::Chat]).to_share_code();
    let other = TempDir::new("store-screen-reader-2");
    let (mut b, _) = open(other.path(), &clock);
    b.import(Bundle::from_share_code(&code).unwrap()).unwrap();
    assert!(b.read::<Chat>(Partition::Chat).screen_reader);
    let (again, _) = open(tmp.path(), &clock);
    assert!(again.read::<Chat>(Partition::Chat).screen_reader);
}

/// L150 An edit must not run on a default when the stored value doesn't read back: it would
/// save an empty tab list over the real one.
#[test]
fn l150_try_read_reports_a_value_that_does_not_read_back() {
    let tmp = TempDir::new("store-try-read");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    // Through `put`, so no typed copy (V115-L3) from before stays.
    store.put(Partition::Tabs, json!({ "tabs": 5 }));
    assert!(store.try_read::<crate::schema::Tabs>(Partition::Tabs).is_err());
    assert!(store.read::<crate::schema::Tabs>(Partition::Tabs).tabs.is_empty(), "plain reads still fall back");
}

/// V115-L3 A read after any change sees the change: set, patch, reset, import and a restore.
#[test]
fn v115_l3_typed_copies_follow_every_change() {
    let tmp = TempDir::new("store-l3-writes");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    let font = |s: &Store| s.read_arc::<General>(Partition::General).chat_font_size;
    let first = store.read_arc::<General>(Partition::General);
    // Read again unchanged: the same copy, not a new parse.
    assert!(Arc::ptr_eq(&first, &store.read_arc::<General>(Partition::General)));

    store.patch(Partition::General, &json!({"chatFontSize": 17})).unwrap();
    assert_eq!(font(&store), 17);
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 17);

    let mut v = store.get(Partition::General).clone();
    v["chatFontSize"] = json!(19);
    store.set(Partition::General, v).unwrap();
    assert_eq!(font(&store), 19);

    let name = store.snapshot_now().unwrap().unwrap();
    store.reset(Partition::General);
    assert_eq!(font(&store), General::default().chat_font_size);

    store.restore_snapshot(&name).unwrap();
    assert_eq!(font(&store), 19);

    let bundle = Bundle::from_json(
        &json!({"format": "cyex-settings", "version": 1, "exported": "", "partitions": {"general": {"chatFontSize": 14}}})
            .to_string(),
    )
    .unwrap();
    store.import(bundle).unwrap();
    assert_eq!(font(&store), 14);
    // The copy handed out before stays as it was; only new reads see the change.
    assert_eq!(first.chat_font_size, General::default().chat_font_size);
}

/// V115-L3 A change drops only its own partition's copies.
#[test]
fn v115_l3_two_partitions_keep_apart() {
    let tmp = TempDir::new("store-l3-two");
    let (mut store, _) = open(tmp.path(), &Arc::new(FakeClock::at(day(9))));
    let chat = store.read_arc::<Chat>(Partition::Chat);
    let general = store.read_arc::<General>(Partition::General);
    store.patch(Partition::General, &json!({"tooltips": false})).unwrap();
    assert!(!store.read_arc::<General>(Partition::General).tooltips);
    assert!(!Arc::ptr_eq(&general, &store.read_arc::<General>(Partition::General)));
    assert!(Arc::ptr_eq(&chat, &store.read_arc::<Chat>(Partition::Chat)));
    store.patch(Partition::Chat, &json!({"screenReader": true})).unwrap();
    assert!(store.read_arc::<Chat>(Partition::Chat).screen_reader);
    assert!(!store.read_arc::<General>(Partition::General).tooltips);
}

/// V115-L3 A write the schema turns down changes nothing, the typed copy included.
#[test]
fn v115_l3_a_refused_write_keeps_the_copy() {
    let tmp = TempDir::new("store-l3-refused");
    let (mut store, _) = open(tmp.path(), &Arc::new(FakeClock::at(day(9))));
    store.patch(Partition::General, &json!({"chatFontSize": 18})).unwrap();
    let before = store.read_arc::<General>(Partition::General);
    assert!(store.patch(Partition::General, &json!({"chatFontSize": "big"})).is_err());
    let after = store.read_arc::<General>(Partition::General);
    assert!(Arc::ptr_eq(&before, &after));
    assert_eq!(after.chat_font_size, 18);
    // And the next good write still lands.
    store.patch(Partition::General, &json!({"chatFontSize": 13})).unwrap();
    assert_eq!(store.read::<General>(Partition::General).chat_font_size, 13);
}

// captions-ui U7
#[test]
fn caption_settings_travel_with_sparse_tile_overrides() {
    let a_dir = TempDir::new("captions-export");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut a, _) = open(a_dir.path(), &clock);
    let overrides = json!({"size": 1.3, "place": {"x": 0.25, "y": 0.5}, "spoken": "es"});
    a.patch(Partition::General, &json!({"captions": {
        "size": 1.75, "backOpacity": 0.35, "color": "#fffedc", "contrast": "custom"
    }})).unwrap();
    a.patch(Partition::Tabs, &json!({"tabs": [{"id": "tab", "columns": [{"tiles": [
        {"id": "a", "channel": {"id": "123"}, "captions": true, "captionLook": overrides},
        {"id": "b", "channel": {"id": "456"}}
    ]}]}]})).unwrap();
    let bundle = a.export(&[Partition::General, Partition::Tabs]);
    for incoming in [
        Bundle::from_json(&bundle.to_json()).unwrap(),
        Bundle::from_share_code(&bundle.to_share_code()).unwrap(),
    ] {
        let b_dir = TempDir::new("captions-import");
        let (mut b, _) = open(b_dir.path(), &clock);
        b.import(incoming).unwrap();
        let global = &b.get(Partition::General)["captions"];
        assert_eq!(global, &a.get(Partition::General)["captions"]);
        assert_eq!(global["size"], 1.75);
        let tiles = &b.get(Partition::Tabs)["tabs"][0]["columns"][0]["tiles"];
        assert_eq!(tiles[0]["captions"], true);
        assert_eq!(tiles[0]["captionLook"], overrides);
        assert!(tiles[1].get("captions").is_none());
        assert!(tiles[1].get("captionLook").is_none());
    }
}

#[test]
fn corners_preserve_old_files_and_reset_to_the_install_default() {
    use crate::schema::Corners;
    let tmp = TempDir::new("store-corners");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    let p = Partition::Appearance;
    assert_eq!(store.read::<Appearance>(p).corners, Corners::Rounded);
    let old: Appearance = serde_json::from_str("{}").unwrap();
    assert_eq!(old.corners, Corners::Sharp);
    for value in ["sharp", "rounded"] {
        store.patch(p, &json!({"corners": value})).unwrap();
        assert_eq!(serde_json::to_value(store.read::<Appearance>(p)).unwrap()["corners"], value);
    }
    store.patch(p, &json!({"corners": "sharp"})).unwrap();
    store.patch(p, &json!({"corners": null})).unwrap();
    assert_eq!(store.read::<Appearance>(p).corners, Corners::Rounded);
    store.patch(p, &json!({"corners": "sharp"})).unwrap();
    assert_eq!(store.reset(p)["corners"], "rounded");
}

/// V119-12 On for older files too, except on Linux; the user's choice is kept.
#[test]
fn v119_12_glass_menus_are_on_unless_linux_and_can_be_turned_off() {
    let tmp = TempDir::new("store-glass");
    let clock = Arc::new(FakeClock::at(day(9)));
    let (mut store, _) = open(tmp.path(), &clock);
    let (p, on) = (Partition::Appearance, !cfg!(target_os = "linux"));
    assert_eq!(serde_json::from_str::<Appearance>("{}").unwrap().glass, on);
    assert_eq!(store.read::<Appearance>(p).glass, on);
    store.patch(p, &json!({"glass": !on})).unwrap();
    assert_eq!(store.read::<Appearance>(p).glass, !on);
    store.patch(p, &json!({"glass": null})).unwrap();
    assert_eq!(store.read::<Appearance>(p).glass, on);
}
