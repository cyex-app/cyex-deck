//! V116-24 Optional online services, in groups: one switch each in the installer (fresh
//! installs) and in Settings › About › Online services. A group drives existing settings; it adds none.
//! Off sets every one of its settings off, on sets them back to their defaults (all on).
//!
//! The installer writes the choices to [`FIRST_RUN_FILE`] in the app's data folder; the app
//! applies them once at the first start of a new settings folder and deletes the file.
//! Mirrors: `ui/src/features/settings/services.ts` (Settings page) and
//! `app/installer/hooks.nsh` (installer page); tests below keep all three in step.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Map, Value};

use crate::{Partition, Result, Store};

/// One group: an id (also the installer's key) and the settings it drives, as
/// `(partition, dotted path)` in the files' camelCase names: booleans, or (V118-34) a choice
/// with an `off`.
#[derive(Debug)]
pub struct Group {
    pub id: &'static str,
    pub keys: &'static [(Partition, &'static str)],
}

use Partition::{Chat, General, Miner, Player};

/// In the order the installer and Settings show them. Twitch itself is no choice.
pub const GROUPS: [Group; 8] = [
    Group {
        id: "emotes",
        keys: &[
            (Chat, "seventvEmotes"),
            (Chat, "bttvEmotes"),
            (Chat, "ffzEmotes"),
            (Chat, "badges.seventv"),
            (Chat, "badges.bttv"),
            (Chat, "badges.ffz"),
            (Chat, "paints.seventv"),
        ],
    },
    Group { id: "presence", keys: &[(Chat, "sharePresence")] },
    Group {
        id: "cyex",
        keys: &[
            (Chat, "cyextvEmotes"),
            (Chat, "cyextvCosmetics"),
            (Chat, "cyextvBadges"),
            (Chat, "cyextvFonts"),
            (Player, "offlineScreens"),
            (Chat, "badges.cyex"),
        ],
    },
    Group { id: "history", keys: &[(Chat, "history"), (Chat, "historyFromLogs")] },
    Group { id: "links", keys: &[(Chat, "linkPreviews")] },
    Group {
        id: "usercard",
        keys: &[
            (Chat, "usercard.sub"),
            (Chat, "usercard.lastLive"),
            (Chat, "usercard.verifiedBot"),
            (Chat, "usercard.roles"),
            (Chat, "usercard.names"),
        ],
    },
    Group { id: "updates", keys: &[(General, "updates.check")] },
    Group { id: "points", keys: &[(Miner, "watchingEarns")] },
];

/// The file the installer leaves in the data folder (`%APPDATA%\cyex-deck`): `id=0` per
/// group turned off. Plain ASCII lines; anything else in it is ignored.
pub const FIRST_RUN_FILE: &str = "first-run.ini";
/// A bigger file is not the installer's: ignored.
const MAX_FIRST_RUN_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    On,
    Off,
    /// Some of its settings on, some off (changed one by one on their own pages).
    Mixed,
}

pub fn group(id: &str) -> Option<&'static Group> {
    GROUPS.iter().find(|g| g.id == id)
}

fn at<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(v, |v, k| v.get(k))
}

/// Whether the setting is on; a choice is on unless it's `off`.
fn read(v: &Value, path: &str) -> Option<bool> {
    match at(v, path)? {
        Value::Bool(on) => Some(*on),
        Value::String(choice) => Some(choice != OFF),
        _ => None,
    }
}

const OFF: &str = "off";

/// What turns the setting on (its default) or off.
fn value_for(p: Partition, path: &str, on: bool) -> Value {
    match at(&p.default_value(), path) {
        Some(Value::String(choice)) => Value::from(if on { choice.as_str() } else { OFF }),
        _ => Value::Bool(on),
    }
}

/// A merge patch that sets `path` to `value`.
fn patch_at(patch: &mut Map<String, Value>, path: &str, value: &Value) {
    let mut parts = path.split('.').peekable();
    let mut slot = patch;
    while let Some(k) = parts.next() {
        if parts.peek().is_none() {
            slot.insert(k.to_owned(), value.clone());
            return;
        }
        let next = slot.entry(k.to_owned()).or_insert_with(|| Value::Object(Map::new()));
        if !next.is_object() {
            *next = Value::Object(Map::new());
        }
        slot = next.as_object_mut().expect("made an object above");
    }
}

pub fn state(store: &Store, g: &Group) -> State {
    let on = g.keys.iter().filter(|(p, path)| read(store.get(*p), path) == Some(true)).count();
    match on {
        0 => State::Off,
        n if n == g.keys.len() => State::On,
        _ => State::Mixed,
    }
}

/// Sets every setting of the group off, or on (their defaults).
pub fn set(store: &mut Store, g: &Group, on: bool) -> Result<()> {
    let mut patches: Vec<(Partition, Map<String, Value>)> = Vec::new();
    for (p, path) in g.keys {
        let at = match patches.iter().position(|(q, _)| q == p) {
            Some(i) => i,
            None => {
                patches.push((*p, Map::new()));
                patches.len() - 1
            }
        };
        patch_at(&mut patches[at].1, path, &value_for(*p, path, on));
    }
    for (p, patch) in patches {
        store.patch(p, &Value::Object(patch))?;
    }
    Ok(())
}

/// V118-34 Offline screens came after the switches they belong to. Someone who had turned cyex.tv
/// off before (its emotes and its paints and badges) gets them off too, until they choose:
/// `chosen` is whether the player file held a choice when it was opened. True when it was set.
pub fn offline_screens_follow_cyextv(store: &mut Store, chosen: bool) -> Result<bool> {
    let on = |path| read(store.get(Chat), path) != Some(false);
    if chosen || on("cyextvEmotes") || on("cyextvCosmetics") {
        return Ok(false);
    }
    store.patch(Player, &serde_json::json!({ "offlineScreens": OFF }))?;
    Ok(true)
}

/// Whether the player file in `dir` holds a choice for offline screens. V118-105 A chat file that
/// knows cyex.tv's badges was written by a version that had the screens too: a player file without
/// them then only means nothing in it was ever changed.
pub fn offline_screens_chosen(dir: &Path) -> bool {
    holds(dir, Player, "offlineScreens") || holds(dir, Chat, CYEXTV_PARTS[0])
}

/// V118-105 The same two rules for settings that come in as a whole (a backup, an export, a code)
/// from a version without these switches: what is missing there follows what they belong to,
/// before the defaults (on) fill it in.
pub(crate) fn complete_old(parts: &mut std::collections::BTreeMap<String, Value>) {
    let Some(chat) = parts.get_mut(Chat.key()).and_then(Value::as_object_mut) else { return };
    let off = |chat: &Map<String, Value>, k: &str| chat.get(k) == Some(&Value::Bool(false));
    if !off(chat, "cyextvCosmetics") {
        return;
    }
    let old = !chat.contains_key(CYEXTV_PARTS[0]);
    let all = off(chat, "cyextvEmotes");
    for k in CYEXTV_PARTS {
        chat.entry(k).or_insert(Value::Bool(false));
    }
    if let Some(player) = parts.get_mut(Player.key()).and_then(Value::as_object_mut).filter(|_| old && all) {
        player.entry("offlineScreens").or_insert(Value::from(OFF));
    }
}

/// V118-97, V118-98 cyex.tv's badges (once one switch with the paints) and name fonts came after
/// `cyextvCosmetics`, and look people up as the paints do. Someone who had that off gets these off
/// too, until they choose: `chosen` from [`cyextv_parts_chosen`]. True when any was set.
pub fn cyextv_parts_follow_cosmetics(store: &mut Store, chosen: [bool; 2]) -> Result<bool> {
    if read(store.get(Chat), "cyextvCosmetics") != Some(false) {
        return Ok(false);
    }
    let patch: Map<String, Value> =
        CYEXTV_PARTS.iter().zip(chosen).filter(|(_, c)| !c).map(|(k, _)| ((*k).to_owned(), Value::Bool(false))).collect();
    if patch.is_empty() {
        return Ok(false);
    }
    store.patch(Chat, &Value::Object(patch))?;
    Ok(true)
}

const CYEXTV_PARTS: [&str; 2] = ["cyextvBadges", "cyextvFonts"];

/// Which of [`CYEXTV_PARTS`] the chat file in `dir` holds a choice for.
pub fn cyextv_parts_chosen(dir: &Path) -> [bool; 2] {
    CYEXTV_PARTS.map(|k| holds(dir, Chat, k))
}

fn holds(dir: &Path, p: Partition, key: &str) -> bool {
    std::fs::read(dir.join(p.file_name()))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .is_some_and(|v| v.get(key).is_some())
}

/// The groups a first-run file turns off. Lenient: a group goes off only on a clear `id=0`
/// line (spaces around trimmed, the last line for an id wins); unknown ids, other values,
/// comments, sections and junk are ignored. UTF-8 (with or without BOM) or UTF-16LE with BOM.
pub fn parse_first_run(bytes: &[u8]) -> BTreeSet<&'static str> {
    let mut off = BTreeSet::new();
    if bytes.len() > MAX_FIRST_RUN_BYTES {
        return off;
    }
    let text = match bytes {
        [0xFF, 0xFE, rest @ ..] => {
            let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
            String::from_utf16_lossy(&units)
        }
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let Some(g) = group(key.trim()) else { continue };
        match value.trim() {
            "0" => {
                off.insert(g.id);
            }
            "1" => {
                off.remove(g.id);
            }
            _ => {}
        }
    }
    off
}

/// What the first start did with the installer's file.
#[derive(Debug, PartialEq, Eq)]
pub enum FirstRun {
    /// No file.
    None,
    /// Applied: the groups turned off (maybe none).
    Applied(Vec<&'static str>),
    /// The settings folder was not new: nothing applied (the file is deleted all the same).
    NotNew,
}

/// Applies `file` once if `new_install` (no settings file existed when the store opened), saves,
/// and deletes the file. Never fails the start: a file it can't read or delete is reported in
/// the log by the caller and otherwise ignored.
pub fn apply_first_run(store: &mut Store, file: &Path, new_install: bool) -> (FirstRun, Option<String>) {
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (FirstRun::None, None),
        Err(e) => return (FirstRun::None, Some(format!("couldn't read {}: {e}", file.display()))),
    };
    let mut problem = None;
    let done = if new_install {
        let off = parse_first_run(&bytes);
        let mut applied = Vec::new();
        for g in GROUPS.iter().filter(|g| off.contains(g.id)) {
            match set(store, g, false) {
                Ok(()) => applied.push(g.id),
                Err(e) => problem = Some(format!("couldn't turn {} off: {e}", g.id)),
            }
        }
        if let Err(e) = store.flush() {
            problem = Some(format!("couldn't save the first-run choices: {e}"));
        }
        FirstRun::Applied(applied)
    } else {
        FirstRun::NotNew
    };
    if let Err(e) = std::fs::remove_file(file) {
        problem = Some(format!("couldn't delete {}: {e}", file.display()));
    }
    (done, problem)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;

    use super::*;
    use crate::testutil::{FakeClock, TempDir, day};

    fn store(dir: &Path) -> Store {
        Store::open(dir, Arc::new(FakeClock::at(day(9)))).unwrap().0
    }

    #[test]
    fn eight_groups_in_order_each_key_defaults_on() {
        let ids: Vec<_> = GROUPS.iter().map(|g| g.id).collect();
        assert_eq!(ids, ["emotes", "presence", "cyex", "history", "links", "usercard", "updates", "points"]);
        for g in &GROUPS {
            assert!(!g.keys.is_empty());
            for (p, path) in g.keys {
                assert_eq!(read(&p.default_value(), path), Some(true), "{}: {p:?} {path}", g.id);
            }
        }
    }

    #[test]
    fn off_on_and_mixed() {
        let tmp = TempDir::new("services-state");
        let mut s = store(tmp.path());
        let before_scrollback = s.get(Chat)["scrollback"].clone();
        for g in &GROUPS {
            assert_eq!(state(&s, g), State::On, "{}", g.id);
            set(&mut s, g, false).unwrap();
            assert_eq!(state(&s, g), State::Off, "{}", g.id);
            for (p, path) in g.keys {
                assert_eq!(read(s.get(*p), path), Some(false), "{}: {path}", g.id);
            }
        }
        // Other settings stay as they were.
        assert_eq!(s.get(Chat)["scrollback"], before_scrollback);
        assert_eq!(s.get(Chat)["twitchEmotes"], Value::Bool(true));
        assert_eq!(s.get(Chat)["badges"]["twitch"], Value::Bool(true));
        // One setting back on by hand: mixed.
        let emotes = group("emotes").unwrap();
        s.patch(Chat, &serde_json::json!({"bttvEmotes": true})).unwrap();
        assert_eq!(state(&s, emotes), State::Mixed);
        // On brings all of them back.
        for g in &GROUPS {
            set(&mut s, g, true).unwrap();
            assert_eq!(state(&s, g), State::On, "{}", g.id);
        }
    }

    #[test]
    fn v118_97_98_badges_and_fonts_follow_an_older_off() {
        let tmp = TempDir::new("services-fonts");
        let mut s = store(tmp.path());
        let now = |s: &Store| (s.get(Chat)["cyextvBadges"].clone(), s.get(Chat)["cyextvFonts"].clone());
        assert_eq!(cyextv_parts_chosen(tmp.path()), [false, false]);
        assert!(!cyextv_parts_follow_cosmetics(&mut s, [false, false]).unwrap(), "paints and badges are on");
        s.patch(Chat, &serde_json::json!({"cyextvCosmetics": false})).unwrap();
        assert!(!cyextv_parts_follow_cosmetics(&mut s, [true, true]).unwrap(), "already chosen");
        assert_eq!(now(&s), (true.into(), true.into()));
        assert!(cyextv_parts_follow_cosmetics(&mut s, [true, false]).unwrap());
        assert_eq!(now(&s), (true.into(), false.into()), "a choice stays");
        assert!(cyextv_parts_follow_cosmetics(&mut s, [false, false]).unwrap());
        assert_eq!(now(&s), (false.into(), false.into()));
        s.flush().unwrap();
        assert_eq!(cyextv_parts_chosen(tmp.path()), [true, true], "asked once: a later choice stays");
    }

    #[test]
    fn v118_34_offline_screens_follow_an_older_cyextv_off() {
        let tmp = TempDir::new("services-offline");
        let mut s = store(tmp.path());
        let screens = |s: &Store| s.get(Player)["offlineScreens"].clone();
        assert!(!offline_screens_follow_cyextv(&mut s, false).unwrap(), "cyex.tv is on");
        s.patch(Chat, &serde_json::json!({"cyextvEmotes": false})).unwrap();
        assert!(!offline_screens_follow_cyextv(&mut s, false).unwrap(), "still partly on");
        s.patch(Chat, &serde_json::json!({"cyextvCosmetics": false})).unwrap();
        assert!(!offline_screens_follow_cyextv(&mut s, true).unwrap(), "already chosen");
        assert_eq!(screens(&s), "animated");
        assert!(!offline_screens_chosen(tmp.path()));
        assert!(offline_screens_follow_cyextv(&mut s, false).unwrap());
        assert_eq!(screens(&s), "off");
        s.flush().unwrap();
        assert!(offline_screens_chosen(tmp.path()));
        // The group's switch: off, then on is the default again.
        let g = group("cyex").unwrap();
        set(&mut s, g, true).unwrap();
        assert_eq!(screens(&s), "animated");
        s.patch(Player, &serde_json::json!({"offlineScreens": "still"})).unwrap();
        assert_eq!(state(&s, g), State::On);
        set(&mut s, g, false).unwrap();
        assert_eq!((screens(&s), state(&s, g)), ("off".into(), State::Off));
    }

    #[test]
    fn v118_105_screens_never_touched_arent_an_older_version() {
        let tmp = TempDir::new("services-untouched");
        let mut s = store(tmp.path());
        // This version, cyex.tv's emotes and paints turned off one by one, no player setting changed.
        s.patch(Chat, &serde_json::json!({"cyextvEmotes": false, "cyextvCosmetics": false})).unwrap();
        s.flush().unwrap();
        assert!(!tmp.path().join(Player.file_name()).exists());
        assert!(offline_screens_chosen(tmp.path()), "they stay on");
        fs::write(tmp.path().join(Chat.file_name()), r#"{"cyextvEmotes":false,"cyextvCosmetics":false}"#).unwrap();
        assert!(!offline_screens_chosen(tmp.path()), "0.1.16 wrote this one");
    }

    #[test]
    fn v118_105_an_old_backup_or_export_doesnt_turn_cyextv_back_on() {
        let bring = |chat: Value| {
            let tmp = TempDir::new("services-old");
            let mut s = store(tmp.path());
            let parts = [(Chat.key().to_owned(), chat), (Player.key().to_owned(), serde_json::json!({}))];
            s.import(crate::Bundle::new(parts.into(), time::OffsetDateTime::UNIX_EPOCH)).unwrap();
            let on = |p, k: &str| read(s.get(p), k).unwrap();
            [on(Chat, "cyextvBadges"), on(Chat, "cyextvFonts"), on(Player, "offlineScreens")]
        };
        assert_eq!(bring(serde_json::json!({"cyextvCosmetics": false})), [false, false, true]);
        assert_eq!(bring(serde_json::json!({"cyextvCosmetics": false, "cyextvEmotes": false})), [false; 3]);
        assert_eq!(bring(serde_json::json!({"cyextvEmotes": false})), [true; 3]);
        // From this version: what it says counts.
        let own = serde_json::json!({"cyextvCosmetics": false, "cyextvEmotes": false, "cyextvBadges": true, "cyextvFonts": false});
        assert_eq!(bring(own), [true, false, true]);
    }

    #[test]
    fn the_first_run_file_is_read_leniently() {
        let ids = |b: &[u8]| parse_first_run(b).into_iter().collect::<Vec<_>>();
        assert_eq!(ids(b"[services]\r\nemotes=0\r\npresence=1\r\nupdates=0\r\n"), ["emotes", "updates"]);
        assert!(ids(b"").is_empty());
        assert!(ids(b"[services]").is_empty());
        assert!(ids(b"\x00\xff\xfe garbage \x80\x81=0\n=\n==0").is_empty());
        assert!(ids(b"nope=0\nemotes=no\nemotes=00\nemotes=\nhistory = false").is_empty());
        assert_eq!(ids(b"  history = 0  \n"), ["history"]);
        // The last line for an id wins.
        assert_eq!(ids(b"links=0\nlinks=1\npoints=1\npoints=0"), ["points"]);
        // UTF-8 with BOM and UTF-16LE with BOM.
        assert_eq!(ids(b"\xEF\xBB\xBFcyex=0\n"), ["cyex"]);
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("usercard=0\r\n".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(ids(&utf16), ["usercard"]);
        // Half a UTF-16 unit at the end is dropped, not a panic.
        let mut odd = utf16.clone();
        odd.push(0x41);
        assert_eq!(ids(&odd), ["usercard"]);
        // Too big: not the installer's.
        let mut big = b"emotes=0\n".to_vec();
        big.resize(MAX_FIRST_RUN_BYTES + 1, b' ');
        assert!(ids(&big).is_empty());
    }

    #[test]
    fn a_new_install_applies_the_file_once_and_deletes_it() {
        let tmp = TempDir::new("services-first-run");
        let settings = tmp.path().join("settings");
        let file = tmp.path().join(FIRST_RUN_FILE);
        fs::write(&file, "[services]\nemotes=0\npresence=0\nhistory=1\npoints=0\n").unwrap();
        let mut s = store(&settings);
        let (done, problem) = apply_first_run(&mut s, &file, true);
        assert_eq!(done, FirstRun::Applied(vec!["emotes", "presence", "points"]));
        assert_eq!(problem, None);
        assert!(!file.exists());
        // Saved: a restart reads them off.
        let s = store(&settings);
        for (id, want) in [("emotes", State::Off), ("presence", State::Off), ("points", State::Off), ("history", State::On)] {
            assert_eq!(state(&s, group(id).unwrap()), want, "{id}");
        }
        // No file: nothing happens.
        let mut s = store(&settings);
        assert_eq!(apply_first_run(&mut s, &file, true), (FirstRun::None, None));
    }

    #[test]
    fn a_settings_folder_that_is_not_new_keeps_its_settings() {
        let tmp = TempDir::new("services-not-new");
        let settings = tmp.path().join("settings");
        let file = tmp.path().join(FIRST_RUN_FILE);
        fs::write(&file, "emotes=0\n").unwrap();
        let mut s = store(&settings);
        assert_eq!(apply_first_run(&mut s, &file, false), (FirstRun::NotNew, None));
        assert!(!file.exists());
        assert_eq!(state(&s, group("emotes").unwrap()), State::On);
    }

    #[test]
    fn a_broken_file_never_fails_the_start() {
        let tmp = TempDir::new("services-broken");
        let settings = tmp.path().join("settings");
        let file = tmp.path().join(FIRST_RUN_FILE);
        fs::write(&file, [0u8, 159, 146, 150, b'=', b'0']).unwrap();
        let mut s = store(&settings);
        let (done, problem) = apply_first_run(&mut s, &file, true);
        assert_eq!((done, problem), (FirstRun::Applied(vec![]), None));
        assert!(GROUPS.iter().all(|g| state(&s, g) == State::On));
        // A folder where the file should be: read fails, reported, nothing applied.
        fs::create_dir_all(&file).unwrap();
        let (done, problem) = apply_first_run(&mut s, &file, true);
        assert_eq!(done, FirstRun::None);
        assert!(problem.is_some());
    }

    /// The Settings page's copy of the map (TS) lists the same groups and keys.
    #[test]
    fn the_settings_page_lists_the_same_groups() {
        const TS: &str = include_str!("../../../ui/src/features/settings/services.ts");
        let mut at = 0;
        for g in &GROUPS {
            let needle = format!("id: '{}'", g.id);
            let found = TS[at..].find(&needle).unwrap_or_else(|| panic!("services.ts: {} missing or out of order", g.id));
            at += found;
            let end = TS[at + needle.len()..].find("id: '").map_or(TS.len(), |n| at + needle.len() + n);
            let block = &TS[at..end];
            let mut keys = 0;
            for (p, path) in g.keys {
                let key = format!("'{}.{path}'", p.key());
                assert!(block.contains(&key), "services.ts {}: {key}", g.id);
                keys += 1;
            }
            assert_eq!(block.matches("'chat.").count() + block.matches("'general.").count() + block.matches("'miner.").count() + block.matches("'player.").count(), keys, "services.ts {}: extra keys", g.id);
        }
    }

    /// The installer writes the same ids.
    #[test]
    fn the_installer_writes_the_same_ids() {
        const NSH: &str = include_str!("../../../app/installer/hooks.nsh");
        for each in ["CyexServiceVars", "CyexServiceRead", "CyexServiceLine"] {
            let ids: Vec<&str> = NSH
                .lines()
                .filter_map(|l| l.trim().strip_prefix(&format!("!insertmacro {each} ")))
                .collect();
            assert_eq!(ids, GROUPS.map(|g| g.id), "hooks.nsh: {each}");
        }
        let rows: Vec<&str> = NSH
            .lines()
            .filter_map(|l| l.trim().strip_prefix("!insertmacro CyexServiceRow "))
            .filter_map(|l| l.split_whitespace().next())
            .collect();
        assert_eq!(rows, GROUPS.map(|g| g.id), "hooks.nsh: rows");
        assert!(NSH.contains(FIRST_RUN_FILE));
    }
}
