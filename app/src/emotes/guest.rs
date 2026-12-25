//! V118-93 Emotes of channels no chat is open in, for the lines Global mentions found there. Only
//! channels with a match are asked about (`chat::feed_looks` decides when, one at a time), each for
//! [`FRESH`], a few kept at once. No join, no socket, no live topic and nothing on disk: these go
//! stale and are read again with the next match.
//! A provider that failed (BTTV answered 429 "abuse" when mined channels all loaded, V118-21) is
//! left alone for all of these channels, longer each time.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cyex_chat::model::Provider;
use cyex_chat::tokenize::plus;
use cyex_emotes::ffz::api::RoomBadges;
use cyex_emotes::index::ordered;
use cyex_emotes::{Capped, EmoteSet, Lookup, Scope};
use cyex_twitch::pace::Lane;
use tauri::{AppHandle, Emitter, Manager};

use super::providers::{self, Fetched, Which};
use super::{Emotes, load};

/// Channels whose emotes are kept, the least recently used out first. A big channel's are ~1 MB.
const KEEP: usize = 16;
/// FFZ's mod and VIP pictures kept (two small records each), for lines whose emotes are gone again.
const KEEP_BADGES: usize = 200;
/// A channel is read again after this.
const FRESH: Duration = Duration::from_secs(30 * 60);
/// A provider that failed isn't asked for this long, doubled with each failure in a row.
const COOL: Duration = Duration::from_secs(5 * 60);
const COOL_MAX: Duration = Duration::from_secs(60 * 60);
/// One channel's read ends here, a retry included; what is still out counts as failed.
const LIMIT: Duration = Duration::from_secs(45);

const PROVIDERS: [Provider; 4] = [Provider::Seventv, Provider::Bttv, Provider::Ffz, Provider::Cyextv];

/// One provider alone.
fn only(p: Provider) -> Which {
    Which {
        seventv: p == Provider::Seventv,
        bttv: p == Provider::Bttv,
        ffz: p == Provider::Ffz,
        cyextv: p == Provider::Cyextv,
    }
}

/// A growing pause after failures in a row.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Cool {
    until: Option<Instant>,
    fails: u32,
}

impl Cool {
    pub(super) fn cooling(&self, now: Instant) -> bool {
        self.until.is_some_and(|t| now < t)
    }

    pub(super) fn failed(&mut self, now: Instant) {
        self.until = Some(now + (COOL * 2u32.pow(self.fails.min(8))).min(COOL_MAX));
        self.fails += 1;
    }

    pub(super) fn worked(&mut self) {
        *self = Cool::default();
    }
}

struct Guest {
    login: String,
    /// When it was last read.
    at: Instant,
    used: u64,
    /// Not answered since `at`.
    missing: Which,
    sets: Vec<Arc<EmoteSet>>,
    lookup: Arc<Lookup>,
    cyextv_personal_off: bool,
    cyextv_modifiers: plus::Mode,
}

/// What a line from a kept channel is tokenized with.
pub(super) struct Room {
    pub lookup: Arc<Lookup>,
    pub cyextv_personal_off: bool,
    pub cyextv_modifiers: plus::Mode,
}

/// The kept channels, by id.
#[derive(Default)]
pub(super) struct Shelf {
    guests: HashMap<String, Guest>,
    tick: u64,
    cool: [Cool; 4],
    badges: Capped<String, RoomBadges, KEEP_BADGES>,
}

impl Shelf {
    fn cooling(&self, now: Instant) -> Which {
        PROVIDERS.iter().zip(&self.cool).filter(|(_, c)| c.cooling(now)).fold(Which::default(), |w, (p, _)| w.or(only(*p)))
    }

    /// Which providers to ask for a channel now: all that are on for one not read lately, else the
    /// ones that haven't answered. Never one in `idle` (switched off) or one that failed just now.
    fn wants(&self, id: &str, idle: Which, now: Instant) -> Which {
        let on = idle.not().minus(self.cooling(now));
        match self.guests.get(id) {
            Some(g) if now.saturating_duration_since(g.at) < FRESH => on.minus(g.missing.not()),
            _ => on,
        }
    }

    /// A read starts: the channel's place, in the least recently used one's if it's full. What a
    /// stale one has stays until the new answers come.
    fn begin(&mut self, id: &str, login: &str, now: Instant) {
        self.tick += 1;
        let used = self.tick;
        if let Some(g) = self.guests.get_mut(id) {
            login.clone_into(&mut g.login);
            g.used = used;
            if now.saturating_duration_since(g.at) >= FRESH {
                g.at = now;
                g.missing = Which::ALL;
            }
            return;
        }
        if self.guests.len() >= KEEP
            && let Some(old) = self.guests.iter().min_by_key(|(_, g)| g.used).map(|(k, _)| k.clone())
        {
            self.guests.remove(&old);
        }
        let guest = Guest {
            login: login.to_owned(),
            at: now,
            used,
            missing: Which::ALL,
            sets: Vec::new(),
            lookup: Arc::default(),
            cyextv_personal_off: false,
            cyextv_modifiers: plus::Mode::default(),
        };
        self.guests.insert(id.to_owned(), guest);
    }

    /// `which` answered (or failed). False when there is nothing new to draw.
    fn put(&mut self, id: &str, which: Which, got: Fetched, priority: &[Provider], off: Which, now: Instant) -> bool {
        for (p, cool) in PROVIDERS.iter().zip(&mut self.cool).filter(|(p, _)| which.has(**p)) {
            if got.failed.has(*p) { cool.failed(now) } else { cool.worked() }
        }
        let came = which.minus(got.failed);
        let Some(g) = self.guests.get_mut(id).filter(|_| came.any()) else { return false };
        g.missing = g.missing.minus(came);
        g.sets.retain(|s| !came.has(s.provider));
        let seventv = got.seventv.and_then(|c| c.set).map(|mut s| {
            s.scope = Scope::Channel;
            Arc::new(s)
        });
        g.sets.extend([seventv, got.bttv, got.ffz, got.cyextv].into_iter().flatten());
        if let Some(allowed) = got.cyextv_personal {
            g.cyextv_personal_off = !allowed;
        }
        if let Some(mode) = got.cyextv_modifiers {
            g.cyextv_modifiers = mode;
        }
        g.lookup = Arc::new(Lookup::build(ordered(&g.sets, priority).into_iter().filter(|s| !off.has(s.provider))));
        if let Some(b) = got.badges {
            if b == RoomBadges::default() {
                self.badges.remove(&g.login);
            } else {
                self.badges.insert(g.login.clone(), b);
                self.badges.trim();
            }
        }
        true
    }

    /// A kept channel's emotes; counts as a use.
    pub(super) fn room(&mut self, login: &str) -> Option<Room> {
        self.tick += 1;
        let g = self.guests.values_mut().find(|g| g.login == login)?;
        g.used = self.tick;
        Some(Room {
            lookup: g.lookup.clone(),
            cyextv_personal_off: g.cyextv_personal_off,
            cyextv_modifiers: g.cyextv_modifiers,
        })
    }

    pub(super) fn badges(&self, login: &str) -> RoomBadges {
        self.badges.get(login).cloned().unwrap_or_default()
    }

    /// The provider order or switches changed: read again with the next match.
    pub(super) fn clear(&mut self) {
        self.guests.clear();
        self.badges = Capped::default();
    }
}

/// Whether the channel's emotes are kept now.
pub fn known(app: &AppHandle, login: &str) -> bool {
    app.try_state::<Emotes>().is_some_and(|s| s.lock().guests.room(login).is_some())
}

/// Whether a match in this channel should have it read ([`fetch`]).
pub fn due(app: &AppHandle, id: &str) -> bool {
    app.try_state::<Emotes>().is_some_and(|state| {
        let inner = state.lock();
        inner.guests.wants(id, inner.idle, Instant::now()).any()
    })
}

/// Reads what [`Shelf::wants`] of a channel, each provider's part in the moment it comes. Paced as a
/// background tab's.
pub async fn fetch(app: &AppHandle, id: &str, login: &str) {
    let state = app.state::<Emotes>();
    let (want, sets_off) = {
        let mut inner = state.lock();
        let now = Instant::now();
        let want = inner.guests.wants(id, inner.idle, now);
        if !want.any() {
            return;
        }
        inner.guests.begin(id, login, now);
        (want, inner.sets_off)
    };
    let http = load::http(app);
    let out = Mutex::new(want);
    let reads = providers::channel_each(&http, id, Lane::Back, want, sets_off, |which, part| {
        {
            let mut out = out.lock().unwrap_or_else(|p| p.into_inner());
            *out = out.minus(which);
        }
        let badges = part.badges.as_ref().is_some_and(|b| *b != RoomBadges::default());
        let new = {
            let mut inner = state.lock();
            let inner = &mut *inner;
            inner.guests.put(id, which, part, &inner.priority, inner.sets_off, Instant::now())
        };
        if !new {
            return;
        }
        if badges {
            // Lines already drawn ask for FFZ's mod and VIP pictures again.
            let _ = app.emit("emotes:loaded", login);
        }
        crate::chat::feeds::retokenize(app, crate::chat::feeds::Reread::Channel(login));
    });
    if tokio::time::timeout(LIMIT, reads).await.is_err() {
        let late = *out.lock().unwrap_or_else(|p| p.into_inner());
        let mut inner = state.lock();
        let inner = &mut *inner;
        let failed = Fetched { failed: late, ..Fetched::default() };
        inner.guests.put(id, late, failed, &inner.priority, inner.sets_off, Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use cyex_chat::tokenize::{Emotes as _, Input, tokenize};
    use cyex_emotes::{Emote, RoomEmotes};

    use super::*;

    const ORDER: [Provider; 5] =
        [Provider::Twitch, Provider::Seventv, Provider::Bttv, Provider::Ffz, Provider::Cyextv];
    const NONE: Which = Which { seventv: false, bttv: false, ffz: false, cyextv: false };

    fn set(p: Provider, names: &[&str]) -> Option<Arc<EmoteSet>> {
        let emotes = names.iter().map(|n| Emote::new(p, format!("{p:?}-{n}"), *n)).collect();
        Some(Arc::new(EmoteSet::new("s", p, Scope::Channel, emotes)))
    }

    fn bttv(names: &[&str]) -> Fetched {
        Fetched { bttv: set(Provider::Bttv, names), ..Fetched::default() }
    }

    fn failed(p: Provider) -> Fetched {
        Fetched { failed: only(p), ..Fetched::default() }
    }

    fn answer_all(s: &mut Shelf, id: &str, now: Instant) {
        for p in PROVIDERS {
            s.put(id, only(p), Fetched::default(), &ORDER, NONE, now);
        }
    }

    #[test]
    fn v118_93_a_channel_is_read_once_until_it_is_old() {
        let (mut s, t) = (Shelf::default(), Instant::now());
        assert_eq!(s.wants("1", NONE, t), Which::ALL);
        s.begin("1", "ann", t);
        answer_all(&mut s, "1", t);
        assert!(!s.wants("1", NONE, t + FRESH - Duration::from_secs(1)).any());
        assert_eq!(s.wants("1", NONE, t + FRESH), Which::ALL);
        // The old emotes stay while it is read again.
        s.put("1", only(Provider::Bttv), bttv(&["hey"]), &ORDER, NONE, t);
        s.begin("1", "ann", t + FRESH);
        assert!(s.room("ann").unwrap().lookup.get("hey").is_some());
    }

    #[test]
    fn v118_93_a_provider_that_is_off_is_never_asked_nor_drawn() {
        let (mut s, t) = (Shelf::default(), Instant::now());
        let off = only(Provider::Bttv);
        assert_eq!(s.wants("1", off, t), off.not());
        assert!(!s.wants("1", Which::ALL, t).any(), "all off");
        s.begin("1", "ann", t);
        // Switched off while its answer was on the way.
        s.put("1", off, bttv(&["hey"]), &ORDER, off, t);
        assert!(s.room("ann").unwrap().lookup.is_empty());
        s.clear();
        assert!(s.room("ann").is_none());
        assert!(!s.put("1", off, bttv(&["hey"]), &ORDER, NONE, t), "no place any more: dropped");
    }

    #[test]
    fn v118_93_a_failing_provider_is_left_alone_for_every_channel_and_longer_each_time() {
        let (mut s, t) = (Shelf::default(), Instant::now());
        s.begin("1", "ann", t);
        answer_all(&mut s, "1", t);
        s.begin("2", "bob", t);
        for p in PROVIDERS {
            let got = if p == Provider::Bttv { failed(p) } else { Fetched::default() };
            s.put("2", only(p), got, &ORDER, NONE, t);
        }
        let b = only(Provider::Bttv);
        assert_eq!(s.wants("3", NONE, t), b.not(), "another channel doesn't knock either");
        assert!(!s.wants("2", NONE, t + COOL - Duration::from_secs(1)).any());
        assert_eq!(s.wants("2", NONE, t + COOL), b, "then only the one that failed");
        let again = t + COOL;
        s.put("2", b, failed(Provider::Bttv), &ORDER, NONE, again);
        assert!(!s.wants("2", NONE, again + COOL).any(), "twice as long");
        assert_eq!(s.wants("2", NONE, again + COOL * 2), b);
        for _ in 0..40 {
            s.put("2", b, failed(Provider::Bttv), &ORDER, NONE, again);
        }
        assert!(s.wants("9", NONE, again + COOL_MAX).bttv, "an hour at most");
        s.put("2", b, bttv(&["hey"]), &ORDER, NONE, again);
        assert!(s.wants("9", NONE, again).bttv, "it answered: back to normal");
    }

    #[test]
    fn v118_93_only_the_channels_used_last_are_kept() {
        let (mut s, t) = (Shelf::default(), Instant::now());
        for i in 0..KEEP {
            s.begin(&i.to_string(), &format!("c{i}"), t);
        }
        assert!(s.room("c0").is_some());
        for i in KEEP..KEEP + 3 {
            s.begin(&i.to_string(), &format!("c{i}"), t);
            assert_eq!(s.guests.len(), KEEP);
        }
        assert!(s.room("c0").is_some(), "drawn lately");
        assert!(s.room("c1").is_none() && s.room("c3").is_none());
    }

    #[test]
    fn v118_93_ffz_pictures_outlive_the_emotes_and_stay_capped() {
        let (mut s, t) = (Shelf::default(), Instant::now());
        let def = cyex_emotes::cosmetics::BadgeDef {
            provider: Provider::Ffz,
            id: "mod".into(),
            title: String::new(),
            image1x: "x".into(),
            image2x: String::new(),
            image4x: String::new(),
            image_large: None,
            still_large: None,
            still: None,
            color: None,
            replaces: None,
        };
        for i in 0..KEEP_BADGES * 2 {
            let id = i.to_string();
            s.begin(&id, &format!("c{i}"), t);
            let badges = Some(RoomBadges { moderator: Some(def.clone()), vip: None });
            s.put(&id, only(Provider::Ffz), Fetched { badges, ..Fetched::default() }, &ORDER, NONE, t);
        }
        assert!(s.badges.len() <= KEEP_BADGES + KEEP_BADGES / 10);
        let last = KEEP_BADGES * 2 - 1;
        assert!(s.badges(&format!("c{}", last - KEEP)).moderator.is_some());
        assert!(s.badges("c0").moderator.is_none());
    }

    /// The line reads as in its own chat: the channel's emotes before the global ones, in the
    /// user's order, and the sender's own.
    #[test]
    fn v118_93_a_line_is_read_with_its_channels_emotes() {
        let (mut s, t) = (Shelf::default(), Instant::now());
        s.begin("1", "ann", t);
        s.put("1", only(Provider::Bttv), bttv(&["hey", "both"]), &ORDER, NONE, t);
        let ffz = Fetched { ffz: set(Provider::Ffz, &["both", "wow"]), ..Fetched::default() };
        s.put("1", only(Provider::Ffz), ffz, &ORDER, NONE, t);
        let look = |p, names: &[&str]| Arc::new(Lookup::build([set(p, names).unwrap().as_ref()]));
        let emotes = RoomEmotes {
            lookup: s.room("ann").unwrap().lookup,
            global: look(Provider::Seventv, &["wow", "glob"]),
            personal: Arc::new(HashMap::from([("7".to_owned(), look(Provider::Seventv, &["mine"]))])),
            ..RoomEmotes::default()
        };
        let id = |w: &str, sender: &str| emotes.find(w, sender).map(|f| f.id.to_string());
        assert_eq!(id("both", "").as_deref(), Some("Bttv-both"));
        assert_eq!(id("wow", "").as_deref(), Some("Ffz-wow"));
        assert_eq!(id("glob", "").as_deref(), Some("Seventv-glob"));
        assert_eq!((id("mine", "7").is_some(), id("mine", "8")), (true, None));
        let input = Input { text: "hey cyex mine", sender: "7", emotes: "", gifs: "", bits: 0 };
        let found = tokenize(&input, &[], &emotes).body;
        let names = found.iter().filter(|f| matches!(f, cyex_chat::model::Fragment::Emote { .. })).count();
        assert_eq!(names, 2, "{found:?}");
    }
}
