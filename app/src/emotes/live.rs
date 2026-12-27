//! Live 7TV events: paints and badges people wear, personal emote sets (C9), and a
//! channel's set changing while you watch, announced in chat (C10).

use std::sync::Arc;

use cyex_chat::model::{NoticeEmote, Provider};
use cyex_emotes::cosmetics::{Cosmetics, SevenChange};
use cyex_emotes::seventv::events::{Entitled, Event, SetChange};
use cyex_emotes::seventv::{self};
use cyex_emotes::{Emote, EmoteSet, Scope};
use cyex_twitch::pace::Lane;
use tauri::{AppHandle, Manager};
use tokio::sync::mpsc::UnboundedReceiver;

use super::edit::slot_of;
use super::providers::{self, Which};
use super::{Emotes, Inner, load, looks, retry};
use crate::auth::Auth;

/// Sets pushed before anyone claimed them are kept this many at most.
const MAX_UNCLAIMED: usize = 500;

pub fn spawn(app: AppHandle, mut rx: UnboundedReceiver<Event>) {
    tauri::async_runtime::spawn(async move {
        while let Some(e) = rx.recv().await {
            handle(&app, e);
        }
    });
}

/// 7TV's socket was down: each loaded chat's 7TV user and active set read again, which also
/// moves the subscriptions to a set that changed meanwhile. Changes to personal sets are not
/// read again.
pub(super) fn resync(app: &AppHandle) {
    let app = app.clone();
    // V119-16 A second one within the gap is read after it, not dropped.
    crate::hermes::resync_now_or_later("7tv".into(), crate::hermes::RESYNC_GAP, move || read_again(app));
}

fn read_again(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let joined: Vec<(String, String, u64)> = {
            let state = app.state::<Emotes>();
            let inner = state.lock();
            inner
                .channels
                .iter()
                .filter(|(_, c)| c.seventv_user.is_some())
                .map(|(login, c)| (login.clone(), c.id.clone(), c.generation))
                .collect()
        };
        let which = Which {
            seventv: true,
            ..Which::default()
        };
        let http = app.state::<Auth>().http.clone();
        for (login, id, generation) in joined {
            let lane = crate::chat::shown::lane(&app, &login);
            let got = providers::channel(&http, &id, lane, which, Which::default()).await;
            retry::merge(&app, &login, generation, which, got);
        }
    });
}

fn handle(app: &AppHandle, e: Event) {
    let state = app.state::<Emotes>();
    match e {
        Event::Paint(p) => {
            let style = p.style();
            let id = style.id.clone();
            defined(app, |c| c.add_paint(style), SevenChange::Paint(Some(&id)));
        }
        Event::Badge(b) => {
            let id = b.id.clone();
            defined(app, |c| c.add_badge(b), SevenChange::Badge(Some(&id)));
        }
        Event::Entitlement {
            added,
            kind,
            ref_id,
            twitch_ids,
        } => match kind {
            Entitled::Paint | Entitled::Badge => {
                let mut inner = state.lock();
                let changed: Vec<String> = twitch_ids
                    .into_iter()
                    .filter(|u| {
                        let change = match kind {
                            Entitled::Paint => SevenChange::Paint(Some(&ref_id)),
                            _ => SevenChange::Badge(Some(&ref_id)),
                        };
                        if added {
                            inner.cosmetics.set_seventv(u, change)
                        } else {
                            inner.cosmetics.take_seventv(u, change)
                        }
                    })
                    .collect();
                drop(inner);
                looks::changed(app, changed);
            }
            Entitled::EmoteSet => personal(app, added, ref_id, twitch_ids),
        },
        Event::SetChanged(c) => set_changed(app, c),
        Event::ActiveSet {
            twitch_id,
            set_id,
            actor,
        } => {
            let login = state
                .lock()
                .channels
                .iter()
                .find(|(_, c)| c.id == twitch_id)
                .map(|(l, _)| l.clone());
            if let Some(login) = login {
                load::seventv_set(app.clone(), login, set_id, actor);
            }
        }
    }
}

/// V108-BD A paint or badge definition came in (`cosmetic.create`). New or changed, its wearers'
/// looks go out again: one given before its definition arrived drew without it until now.
fn defined(app: &AppHandle, add: impl FnOnce(&mut Cosmetics) -> bool, of: SevenChange<'_>) {
    let state = app.state::<Emotes>();
    let users = {
        let mut inner = state.lock();
        if !add(&mut inner.cosmetics) {
            return;
        }
        inner.cosmetics.seventv_wearers(of)
    };
    looks::changed(app, users);
}

/// C9 A user got or lost a personal (or special) 7TV set.
fn personal(app: &AppHandle, added: bool, set_id: String, users: Vec<String>) {
    let state = app.state::<Emotes>();
    let missing = {
        let mut inner = state.lock();
        // B9 The whole batch is stamped first, then rebuilt, then trimmed once: none of
        // its users is the least recent.
        for u in &users {
            if added {
                let sets = inner.user_sets.get_or_default(u.clone());
                if !sets.contains(&set_id) {
                    sets.push(set_id.clone());
                }
            } else if let Some(sets) = inner.user_sets.get_mut(u) {
                // V107-M3 Emptied lists leave the map (`rebuild_personal`).
                sets.retain(|s| *s != set_id);
            }
        }
        // V108-C32 Emotes that arrived before the grant fill the set meanwhile; its kind (personal
        // or event set) and name are fetched below either way.
        let mut provisional = false;
        if added
            && !inner.personal_sets.contains_key(&set_id)
            && let Some(emotes) = inner.unclaimed.remove(&set_id)
        {
            let set = EmoteSet::new(set_id.clone(), Provider::Seventv, Scope::Personal, emotes);
            inner.personal_sets.insert(set_id.clone(), Arc::new(set));
            provisional = true;
        }
        for u in &users {
            inner.rebuild_personal(u);
        }
        inner.trim_personal();
        if !added {
            inner.prune_personal_sets(std::slice::from_ref(&set_id));
        }
        (added && (provisional || !inner.personal_sets.contains_key(&set_id)), provisional)
    };
    let (missing, shown) = missing;
    if added && (shown || !missing) {
        crate::chat::retokenize_users(app, &users);
    }
    if missing {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            // V111-14 The kept copy first (7TV may be slow), then 7TV's answer over it.
            let key = super::cache::Key::Set(set_id.clone());
            let kept = super::cache::read_many(&app, vec![key.clone()]).await;
            if let Some(sets) = kept.first().and_then(|(_, v)| seventv::api::parse_sets(v).ok()) {
                put_personal(&app, &users, sets);
            }
            let http = app.state::<Auth>().http.clone();
            let raw = seventv::api::sets_raw(&http, std::slice::from_ref(&set_id), Lane::Back).await;
            let sets = match raw.map(|v| (seventv::api::parse_sets(&v), v)) {
                Ok((Ok(s), v)) => {
                    super::cache::save(&app, vec![(key, (!s.is_empty()).then_some(v))]);
                    s
                }
                Ok((Err(e), _)) => {
                    eprintln!("emotes: no 7TV personal set {set_id}: unexpected answer ({e})");
                    return;
                }
                Err(e) => {
                    eprintln!("emotes: no 7TV personal set {set_id}: {}", e.describe("7TV"));
                    return;
                }
            };
            put_personal(&app, &users, sets);
        });
    }
}

/// V118-93 `(user, set)` read from profiles (`worn`) instead of pushed. The sets nobody had yet are
/// read together.
pub(super) async fn grant(app: &AppHandle, grants: Vec<(String, String)>) {
    let mut users: Vec<String> = grants.iter().map(|(u, _)| u.clone()).collect();
    users.dedup();
    let missing = {
        let state = app.state::<Emotes>();
        let mut inner = state.lock();
        if users.is_empty() || inner.sets_off.seventv {
            return;
        }
        let missing = claim(&mut inner, grants);
        for u in &users {
            inner.rebuild_personal(u);
        }
        inner.trim_personal();
        missing
    };
    crate::chat::retokenize_users(app, &users);
    for ids in missing.chunks(seventv::api::MAX_BATCH) {
        match seventv::api::sets(&load::http(app), ids, Lane::Back).await {
            Ok(sets) => put_personal(app, &users, sets),
            Err(e) => {
                eprintln!("emotes: no 7TV personal sets: {}", e.describe("7TV"));
                return;
            }
        }
    }
}

/// Notes who has which set; the ones not loaded yet, each once.
fn claim(inner: &mut Inner, grants: Vec<(String, String)>) -> Vec<String> {
    let mut missing: Vec<String> = Vec::new();
    for (user, set) in grants {
        if !inner.personal_sets.contains_key(&set) && !missing.contains(&set) {
            missing.push(set.clone());
        }
        let sets = inner.user_sets.get_or_default(user);
        if !sets.contains(&set) {
            sets.push(set);
        }
    }
    missing
}

/// C9 Granted 7TV sets in, for `users`, and their lines drawn again.
fn put_personal(app: &AppHandle, users: &[String], sets: Vec<EmoteSet>) {
    let state = app.state::<Emotes>();
    let mut inner = state.lock();
    for mut set in sets {
        // B9 Only while one of its users is still kept, else it'd be orphaned.
        let held = users
            .iter()
            .any(|u| inner.user_sets.get(u.as_str()).is_some_and(|s| s.contains(&set.id)));
        if !held {
            continue;
        }
        // V108-C32 A granted set is personal only when 7TV says so; the rest are event sets.
        if !matches!(set.scope, Scope::Personal | Scope::Special) {
            set.scope = Scope::Special;
        }
        inner.personal_sets.insert(set.id.clone(), Arc::new(set));
    }
    for u in users {
        inner.rebuild_personal(u);
    }
    drop(inner);
    crate::chat::retokenize_users(app, users);
}

fn set_changed(app: &AppHandle, c: SetChange) {
    // C1 Our own edits already printed their line (`apply_local`); their removals apply exactly.
    let (shown, ours) = super::edit::unseen(app, &c);
    let c = SetChange {
        removed: shown.removed.clone(),
        ..c
    };
    super::edit::on_set_changed(app, &c, &ours);
    let state = app.state::<Emotes>();
    let mut notices: Vec<(String, Vec<ChangeLine>)> = Vec::new();
    {
        let mut inner = state.lock();
        let logins = apply_to_channels(&mut inner, &c, &ours);
        // V108-C31 With or without a name: the channel's own set changing is news either way.
        for login in &logins {
            notices.push((login.clone(), lines(c.actor.as_deref(), &shown)));
        }
        if let Some(set) = inner.personal_sets.get(&c.set_id).cloned() {
            inner
                .personal_sets
                .insert(c.set_id.clone(), Arc::new(apply(&set, &c, &ours)));
            let owners: Vec<String> = inner
                .user_sets
                .iter()
                .filter(|(_, sets)| sets.contains(&c.set_id))
                .map(|(u, _)| u.clone())
                .collect();
            for u in owners {
                inner.rebuild_personal(&u);
            }
            super::changed(app, "");
        } else if logins.is_empty() {
            unclaimed(&mut inner, c);
        }
    }
    for (login, texts) in notices {
        super::changed(app, &login);
        for (t, e) in texts {
            super::change_line(app, &login, &t, e.as_ref());
        }
    }
}

/// The change into every loaded chat whose channel holds the set; their logins. `ours`: removals
/// that are our own, exact only.
fn apply_to_channels(inner: &mut Inner, c: &SetChange, ours: &[(String, String)]) -> Vec<String> {
    let logins: Vec<String> = inner
        .channels
        .iter()
        .filter(|(_, ch)| {
            ch.sets
                .iter()
                .any(|s| s.provider == Provider::Seventv && s.id == c.set_id)
        })
        .map(|(l, _)| l.clone())
        .collect();
    for login in &logins {
        if let Some(ch) = inner.channels.get_mut(login) {
            for s in ch
                .sets
                .iter_mut()
                .filter(|s| s.provider == Provider::Seventv && s.id == c.set_id)
            {
                *s = Arc::new(apply(s, c, ours));
            }
        }
        inner.rebuild(login);
    }
    logins
}

/// V106-31/32 Our own edit, before 7TV's event says so: only chats that loaded the set, no personal
/// or unclaimed sets. C1 Its C10 line once per chat; `edit::unseen` keeps the event from repeating it.
pub(crate) fn apply_local(app: &AppHandle, c: &SetChange) {
    let logins = {
        let state = app.state::<Emotes>();
        let mut inner = state.lock();
        // V105-04 Our removal takes only the named entry.
        let rest = SetChange {
            set_id: c.set_id.clone(),
            actor: c.actor.clone(),
            added: c.added.clone(),
            removed: Vec::new(),
            renamed: c.renamed.clone(),
            set_renamed: None,
            capacity: None,
        };
        apply_to_channels(&mut inner, &rest, &c.removed)
    };
    for login in logins {
        super::changed(app, &login);
        for (t, e) in lines(c.actor.as_deref(), c) {
            super::change_line(app, &login, &t, e.as_ref());
        }
    }
}

/// Personal sets fill before their entitlement arrives; keep the emotes until then.
fn unclaimed(inner: &mut Inner, c: SetChange) {
    if c.added.is_empty() {
        return;
    }
    if inner.unclaimed.len() >= MAX_UNCLAIMED && !inner.unclaimed.contains_key(&c.set_id) {
        let drop = inner.unclaimed.keys().next().cloned();
        if let Some(k) = drop {
            inner.unclaimed.remove(&k);
        }
    }
    inner.unclaimed.entry(c.set_id).or_default().extend(c.added);
}

/// `ours`: our own removals, which take only the named entry.
fn apply(set: &EmoteSet, c: &SetChange, ours: &[(String, String)]) -> EmoteSet {
    fn key(e: &Arc<Emote>) -> (&str, &str) {
        (e.id.as_ref(), e.name.as_ref())
    }
    // Ours: only the named entry.
    let mut emotes: Vec<Arc<Emote>> = set
        .emotes
        .iter()
        .filter(|e| !ours.iter().any(|(id, name)| **id == *e.id && **name == *e.name))
        .cloned()
        .collect();
    // V105-04 R13 Of two names for one emote, only the named one goes; an id held once goes
    // whatever its name (7TV's names can lag). Same rule as the edit cache (`slot_of`).
    for (id, name) in &c.removed {
        if let Some(n) = slot_of(&emotes, id, name, key) {
            emotes.remove(n);
        }
    }
    for (id, old, new) in &c.renamed {
        if let Some(n) = slot_of(&emotes, id, old, key) {
            let slot = &mut emotes[n];
            let mut e = new.clone();
            e.owner = e.owner.or_else(|| slot.owner.clone());
            e.added_at = slot.added_at.clone();
            e.added_by = e.added_by.or_else(|| slot.added_by.clone());
            *slot = Arc::new(e);
        }
    }
    for e in &c.added {
        if !emotes.iter().any(|x| x.id == e.id && x.name == e.name) {
            emotes.push(Arc::new(e.clone()));
        }
    }
    EmoteSet {
        id: set.id.clone(),
        provider: set.provider,
        scope: set.scope,
        emotes,
        name: c.set_renamed.as_ref().map(|(_, n)| n.clone()).or_else(|| set.name.clone()),
        page: set.page.clone(),
    }
}

/// V111-01 A change line's text and the emote it shows.
pub(super) type ChangeLine = (String, Option<NoticeEmote>);

/// C10 "xQc added the 7TV emote notL." V108-C31 Without a name: "The 7TV emote notL was added."
/// Set renamed and size changes read the same way. V111-01 Emote lines carry the emote (a removed
/// one only as id and name) for its picture.
fn lines(actor: Option<&str>, c: &SetChange) -> Vec<ChangeLine> {
    lines_for("7TV", actor, c)
}

/// V112-06 [`lines`] for any provider, named in the text.
pub(super) fn lines_for(provider: &str, actor: Option<&str>, c: &SetChange) -> Vec<ChangeLine> {
    let mut out: Vec<ChangeLine> = Vec::new();
    for e in &c.added {
        out.push((
            match actor {
                Some(a) => format!("{a} added the {provider} emote {}.", e.name),
                None => format!("The {provider} emote {} was added.", e.name),
            },
            Some(e.notice()),
        ));
    }
    for (id, name) in &c.removed {
        out.push((
            match actor {
                Some(a) => format!("{a} removed the {provider} emote {name}."),
                None => format!("The {provider} emote {name} was removed."),
            },
            Some(Emote::new(Provider::Seventv, id.clone(), name.clone()).notice()),
        ));
    }
    for (_, old, new) in &c.renamed {
        if **old != *new.name {
            out.push((
                match actor {
                    Some(a) => format!("{a} renamed the {provider} emote {old} to {}.", new.name),
                    None => format!("The {provider} emote {old} is now {}.", new.name),
                },
                Some(new.notice()),
            ));
        }
    }
    if let Some((old, new)) = &c.set_renamed {
        out.push((
            match (actor, old.is_empty()) {
                (Some(a), false) => format!("{a} renamed the {provider} set {old} to {new}."),
                (Some(a), true) => format!("{a} renamed the {provider} set to {new}."),
                (None, false) => format!("The {provider} set {old} is now {new}."),
                (None, true) => format!("The {provider} set is now {new}."),
            },
            None,
        ));
    }
    if let Some((_, size)) = c.capacity {
        out.push((
            match actor {
                Some(a) => format!("{a} set the {provider} set size to {size}."),
                None => format!("The {provider} set size is now {size}."),
            },
            None,
        ));
    }
    out
}

/// V108-C31 The line for a channel switching to another set (or none).
pub(super) fn switch_line(actor: Option<&str>, name: Option<&str>, off: bool) -> String {
    switch_line_for("7TV", actor, name, off)
}

/// V112-06 [`switch_line`] for any provider.
pub(super) fn switch_line_for(provider: &str, actor: Option<&str>, name: Option<&str>, off: bool) -> String {
    match (actor, name, off) {
        (Some(a), _, true) => format!("{a} turned off the {provider} emote set."),
        (None, _, true) => format!("The {provider} emote set was turned off."),
        (Some(a), Some(n), _) => format!("{a} switched to the {provider} emote set {n}."),
        (None, Some(n), _) => format!("The {provider} emote set is now {n}."),
        (Some(a), None, _) => format!("{a} switched the {provider} emote set."),
        (None, None, _) => format!("The {provider} emote set changed."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emote(id: &str, name: &str) -> Emote {
        Emote::new(Provider::Seventv, id, name)
    }

    /// The text of each line.
    fn texts(actor: Option<&str>, c: &SetChange) -> Vec<String> {
        lines(actor, c).into_iter().map(|(t, _)| t).collect()
    }

    /// V118-93 Two people with one event set: it's read once, and one that is here already not at all.
    #[test]
    fn v118_93_sets_read_from_profiles_are_asked_for_once() {
        let mut inner = Inner::default();
        let have = EmoteSet::new("have", Provider::Seventv, Scope::Personal, vec![emote("1", "a")]);
        inner.personal_sets.insert("have".into(), Arc::new(have));
        let g = |u: &str, s: &str| (u.to_owned(), s.to_owned());
        let grants = vec![g("7", "have"), g("7", "event"), g("8", "event")];
        assert_eq!(claim(&mut inner, grants.clone()), ["event"]);
        claim(&mut inner, grants);
        assert_eq!(inner.user_sets.get("7").unwrap(), &["have", "event"], "no repeats");
        inner.rebuild_personal("7");
        assert!(inner.personal["7"].get("a").is_some());
    }

    /// V111-01 Added, removed and renamed lines carry the emote for its picture.
    #[test]
    fn v111_01_emote_lines_carry_the_emote() {
        let c = SetChange {
            set_id: "s".into(),
            added: vec![emote("3", "c")],
            removed: vec![("1".into(), "a".into())],
            renamed: vec![("2".into(), "b".into(), emote("2", "bee"))],
            set_renamed: Some(("Old".into(), "New".into())),
            ..SetChange::default()
        };
        let got: Vec<Option<(String, String)>> = lines(None, &c)
            .into_iter()
            .map(|(_, e)| e.map(|e| (e.id, e.name)))
            .collect();
        let pair = |i: &str, n: &str| Some((i.to_owned(), n.to_owned()));
        assert_eq!(got, [pair("3", "c"), pair("1", "a"), pair("2", "bee"), None]);
    }

    #[test]
    fn changes_apply_and_read_well() {
        let set = EmoteSet::new(
            "s",
            Provider::Seventv,
            Scope::Channel,
            vec![emote("1", "a"), emote("2", "b")],
        );
        let c = SetChange {
            set_id: "s".into(),
            actor: Some("xQc".into()),
            added: vec![emote("3", "c")],
            removed: vec![("1".into(), "a".into())],
            renamed: vec![("2".into(), "b".into(), emote("2", "bee"))],
            ..SetChange::default()
        };
        let next = apply(&set, &c, &[]);
        let names: Vec<&str> = next.emotes.iter().map(|e| e.name.as_ref()).collect();
        assert_eq!(names, ["bee", "c"]);
        assert_eq!(
            texts(Some("xQc"), &c),
            [
                "xQc added the 7TV emote c.",
                "xQc removed the 7TV emote a.",
                "xQc renamed the 7TV emote b to bee."
            ]
        );
        assert_eq!(
            texts(None, &c),
            [
                "The 7TV emote c was added.",
                "The 7TV emote a was removed.",
                "The 7TV emote b is now bee."
            ]
        );
    }

    #[test]
    fn v112_06_lines_name_the_provider() {
        let c = SetChange {
            set_id: "s".into(),
            added: vec![emote("3", "c")],
            ..SetChange::default()
        };
        let t: Vec<String> = lines_for("BTTV", None, &c).into_iter().map(|(t, _)| t).collect();
        assert_eq!(t, ["The BTTV emote c was added."]);
        assert_eq!(switch_line_for("BTTV", None, Some("Hype"), false), "The BTTV emote set is now Hype.");
    }

    #[test]
    fn set_level_lines() {
        let c = SetChange {
            set_id: "s".into(),
            set_renamed: Some(("Old".into(), "New".into())),
            capacity: Some((Some(500), 600)),
            ..SetChange::default()
        };
        assert_eq!(
            texts(Some("xQc"), &c),
            ["xQc renamed the 7TV set Old to New.", "xQc set the 7TV set size to 600."]
        );
        let set = EmoteSet::new("s", Provider::Seventv, Scope::Channel, Vec::new());
        assert_eq!(apply(&set, &c, &[]).name.as_deref(), Some("New"));
        assert_eq!(switch_line(Some("xQc"), Some("Hype"), false), "xQc switched to the 7TV emote set Hype.");
        assert_eq!(switch_line(None, Some("Hype"), false), "The 7TV emote set is now Hype.");
        assert_eq!(switch_line(None, None, true), "The 7TV emote set was turned off.");
    }

    #[test]
    fn remove_takes_one_of_two_names() {
        let set = EmoteSet::new(
            "s",
            Provider::Seventv,
            Scope::Channel,
            vec![emote("A", "a1"), emote("A", "a2")],
        );
        let c = SetChange {
            set_id: "s".into(),
            removed: vec![("A".into(), "a1".into())],
            ..SetChange::default()
        };
        let names: Vec<String> = apply(&set, &c, &[])
            .emotes
            .iter()
            .map(|e| e.name.to_string())
            .collect();
        assert_eq!(names, ["a2"]);
        let one = EmoteSet::new("s", Provider::Seventv, Scope::Channel, vec![emote("A", "a1")]);
        let c = SetChange {
            set_id: "s".into(),
            removed: vec![("A".into(), "other".into())],
            ..SetChange::default()
        };
        assert!(apply(&one, &c, &[]).emotes.is_empty());
    }

    fn names(set: &EmoteSet) -> Vec<String> {
        set.emotes.iter().map(|e| e.name.to_string()).collect()
    }

    #[test]
    fn rename_takes_the_named_of_two() {
        let set = EmoteSet::new(
            "s",
            Provider::Seventv,
            Scope::Channel,
            vec![emote("A", "a1"), emote("A", "a2")],
        );
        let c = SetChange {
            set_id: "s".into(),
            renamed: vec![("A".into(), "a2".into(), emote("A", "b"))],
            ..SetChange::default()
        };
        assert_eq!(names(&apply(&set, &c, &[])), ["a1", "b"]);
        // Held once: whatever its name.
        let one = EmoteSet::new("s", Provider::Seventv, Scope::Channel, vec![emote("A", "a1")]);
        let c = SetChange {
            set_id: "s".into(),
            renamed: vec![("A".into(), "lagging".into(), emote("A", "b"))],
            ..SetChange::default()
        };
        assert_eq!(names(&apply(&one, &c, &[])), ["b"]);
    }

    #[test]
    fn our_remove_keeps_the_second_name_either_order() {
        use crate::emotes::edit::Echoes;
        let set = EmoteSet::new(
            "s",
            Provider::Seventv,
            Scope::Channel,
            vec![emote("A", "a1"), emote("A", "a2")],
        );
        let op = crate::emotes::edit::EditOp::Remove {
            set_id: "s".into(),
            emote_id: "A".into(),
            alias: "a1".into(),
        };
        let mine = vec![("A".to_string(), "a1".to_string())];
        let local = |s: &EmoteSet| apply(s, &SetChange::default(), &mine);
        let event = SetChange {
            set_id: "s".into(),
            actor: Some("me".into()),
            removed: mine.clone(),
            ..SetChange::default()
        };
        // As `set_changed` does: the echo filter's own removals exact, the rest as 7TV says.
        let from_event = |e: &mut Echoes, s: &EmoteSet| {
            let (shown, ours) = e.filter(&event, std::time::Instant::now());
            assert!(shown.removed.is_empty());
            let c = SetChange {
                set_id: "s".into(),
                removed: shown.removed,
                ..SetChange::default()
            };
            apply(s, &c, &ours)
        };
        // Reply, then event.
        let mut e = Echoes::default();
        e.expect(&op);
        e.settle(&op, std::time::Instant::now());
        let after = from_event(&mut e, &local(&set));
        assert_eq!(names(&after), ["a2"]);
        // Event, then reply.
        let mut e = Echoes::default();
        e.expect(&op);
        let mid = from_event(&mut e, &set);
        e.settle(&op, std::time::Instant::now());
        assert_eq!(names(&local(&mid)), ["a2"]);
    }
}
