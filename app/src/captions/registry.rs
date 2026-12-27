//! Who owns which caption session (pure; the worker thread and the commands share it).
//!
//! A session is one tile with CC on in one window. Ids are never reused in a run. Opening a
//! tile that already has a session in that window replaces it, so rapid CC toggles can't
//! leave two sessions for one tile (spec 12).

use std::collections::BTreeMap;

use cyex_captions::CaptionEvent;

use super::frame::Header;

/// A line for the page; `english`: translated.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub event: CaptionEvent,
    pub english: bool,
}

pub struct Entry<S> {
    pub tile: String,
    pub window: String,
    /// Newest playback generation seen in its audio.
    pub generation: u32,
    last_seq: Option<u32>,
    /// The worker said it can't run (no model, failed): don't reopen it.
    pub failed: bool,
    /// Added to the worker's cue numbers. A restarted worker counts from 0 again; without
    /// this the window would take its cues for old ones and drop them.
    cue_base: u64,
    next_cue: u64,
    /// Pass 4: the spoken language and the model pack the session runs on ("" until routed).
    pub spoken: &'static str,
    pub pack: &'static str,
    /// Pass 6: the worker translates its lines.
    pub translate: bool,
    /// Pass 7: the tile wants them in English, whether the translation is here or not.
    pub english: bool,
    /// Pass 4 (spec 21): the tile isn't on screen. Events are held, newest only, not sent.
    pub hidden: bool,
    held: Option<Shown>,
    /// The broadcast language hint seen at open (diagnostics).
    pub hint: Option<String>,
    pub sink: S,
}

impl<S> Entry<S> {
    /// The window's cue number for a cue of the current worker.
    pub fn cue(&mut self, worker_cue: u64) -> u64 {
        let cue = self.cue_base + worker_cue;
        self.next_cue = self.next_cue.max(cue + 1);
        cue
    }

    /// The worker was restarted: its cues start over.
    /// A line still held has a number of the old count: the window would wait for the count to pass it.
    pub fn restarted(&mut self) {
        self.held = None;
        self.cue_base = self.next_cue;
    }

    /// An event for this tile: returned to send now, or held (replacing anything held) while
    /// the tile is hidden, so a hidden tile never floods its window and nothing old replays.
    pub fn offer(&mut self, e: Shown) -> Option<Shown> {
        if self.hidden {
            self.held = Some(e);
            None
        } else {
            Some(e)
        }
    }

    /// Shown or hidden; when shown again, the newest held event (to send now).
    pub fn set_hidden(&mut self, hidden: bool) -> Option<Shown> {
        self.hidden = hidden;
        if hidden { None } else { self.held.take() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub hidden: bool,
    pub id: u32,
    pub generation: u32,
    pub pack: &'static str,
    pub lang: &'static str,
    pub translate: bool,
}

/// Counters for the debug view and tests. Never text or audio.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Counters {
    pub frames: u64,
    pub stale: u64,
    pub refused: u64,
    pub gaps: u64,
    pub dropped: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Unknown,
    NotYours,
    Stale,
}

pub struct Registry<S> {
    next: u32,
    sessions: BTreeMap<u32, Entry<S>>,
    pub counters: Counters,
}

impl<S> Default for Registry<S> {
    fn default() -> Self {
        Self { next: 1, sessions: BTreeMap::new(), counters: Counters::default() }
    }
}

impl<S> Registry<S> {
    /// New session for `tile` in `window`. Returns its id and the session it replaced.
    pub fn open(&mut self, tile: &str, window: &str, sink: S) -> (u32, Option<(u32, Entry<S>)>) {
        let old = self
            .sessions
            .iter()
            .find(|(_, e)| e.tile == tile && e.window == window)
            .map(|(id, _)| *id);
        let replaced = old.and_then(|id| self.sessions.remove(&id).map(|e| (id, e)));
        let id = self.next;
        self.next = self.next.wrapping_add(1).max(1);
        self.sessions.insert(
            id,
            Entry {
                tile: tile.to_owned(),
                window: window.to_owned(),
                generation: 0,
                last_seq: None,
                failed: false,
                cue_base: 0,
                next_cue: 0,
                spoken: "",
                pack: "",
                translate: false,
                english: false,
                hidden: false,
                held: None,
                hint: None,
                sink,
            },
        );
        (id, replaced)
    }

    pub fn close(&mut self, id: u32, window: &str) -> Result<Entry<S>, Refused> {
        match self.sessions.get(&id) {
            None => Err(Refused::Unknown),
            Some(e) if e.window != window => Err(Refused::NotYours),
            Some(_) => self.sessions.remove(&id).ok_or(Refused::Unknown),
        }
    }

    /// The window's page is gone (closed, or loaded again): its sessions with it. True if it had any.
    pub fn remove_window(&mut self, window: &str) -> bool {
        let had = self.sessions.len();
        self.sessions.retain(|_, e| e.window != window);
        self.sessions.len() != had
    }

    pub fn remove(&mut self, id: u32) -> Option<Entry<S>> {
        self.sessions.remove(&id)
    }

    /// Checks one audio frame: the session exists, belongs to `window` and the generation
    /// isn't older than one already seen. Counts what it refuses.
    pub fn accept(&mut self, window: &str, h: &Header) -> Result<(), Refused> {
        let Some(e) = self.sessions.get_mut(&h.session) else {
            self.counters.refused += 1;
            return Err(Refused::Unknown);
        };
        if e.window != window {
            self.counters.refused += 1;
            return Err(Refused::NotYours);
        }
        if h.generation < e.generation {
            self.counters.stale += 1;
            return Err(Refused::Stale);
        }
        if h.generation > e.generation {
            e.generation = h.generation;
            e.last_seq = None;
        }
        if e.last_seq.is_some_and(|s| s.wrapping_add(1) != h.sequence) {
            self.counters.gaps += 1;
        }
        e.last_seq = Some(h.sequence);
        self.counters.frames += 1;
        Ok(())
    }

    pub fn get(&self, id: u32) -> Option<&Entry<S>> {
        self.sessions.get(&id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Entry<S>> {
        self.sessions.get_mut(&id)
    }

    /// Sessions the worker should run.
    pub fn wanted(&self) -> Vec<Wanted> {
        self.sessions
            .iter()
            .filter(|(_, e)| !e.failed)
            .map(|(i, e)| Wanted { hidden: e.hidden, id: *i, generation: e.generation, pack: e.pack, lang: e.spoken, translate: e.translate })
            .collect()
    }

    pub fn ids(&self) -> Vec<u32> {
        self.sessions.keys().copied().collect()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(session: u32, generation: u32, sequence: u32) -> Header {
        Header { session, generation, sequence, media_time: 0.0, samples: 0 }
    }

    // L1 ten rapid toggles leave at most one session; a late close of an old one is harmless.
    #[test]
    fn rapid_toggles_never_duplicate() {
        let mut r = Registry::<()>::default();
        let mut opened = Vec::new();
        for i in 0..10 {
            if i % 2 == 0 {
                opened.push(r.open("t1", "main", ()).0);
            } else {
                // The close of the session that the UI knows about may come late.
                let _ = r.close(opened[0], "main");
            }
            assert!(r.len() <= 1);
        }
        for id in &opened {
            let _ = r.close(*id, "main");
        }
        assert_eq!(r.len(), 0);
        // Toggle on last: exactly one, and it's the newest.
        let a = r.open("t1", "main", ()).0;
        let b = r.open("t1", "main", ()).0;
        assert_eq!(r.ids(), vec![b]);
        assert_eq!(r.close(a, "main").err(), Some(Refused::Unknown));
        assert_eq!(r.len(), 1);
    }

    // L2 two tiles are independent; the same tile in two windows is two sessions.
    #[test]
    fn tiles_and_windows_are_independent() {
        let mut r = Registry::<()>::default();
        let a = r.open("t1", "main", ()).0;
        let b = r.open("t2", "main", ()).0;
        let c = r.open("t1", "popout", ()).0;
        assert_eq!(r.len(), 3);
        assert_ne!(a, b);
        assert!(r.accept("main", &h(a, 1, 0)).is_ok());
        assert_eq!(r.get(b).unwrap().generation, 0, "no cross-talk");
        assert!(r.close(a, "main").is_ok() && r.close(b, "main").is_ok());
        assert_eq!(r.ids(), vec![c]);
    }

    // A line held while hidden has the old worker's number: after a restart the window would drop
    // everything until the count passes it.
    #[test]
    fn a_restart_drops_the_held_line() {
        let mut r = Registry::<()>::default();
        let id = r.open("t1", "main", ()).0;
        let e = r.get_mut(id).unwrap();
        e.set_hidden(true);
        let event = CaptionEvent { session: cyex_captions::SessionId(id.into()), generation: cyex_captions::Generation(1), cue: 39, revision: 1, kind: cyex_captions::CueKind::Final, start: 0.0, end: 1.0, text: "x".into() };
        assert!(e.offer(Shown { event, english: false }).is_none());
        assert_eq!(e.cue(39), 39);
        e.restarted();
        assert!(e.set_hidden(false).is_none());
        assert_eq!(e.cue(0), 40);
    }

    // V7 a closed pop-out takes its sessions along and nobody else's.
    #[test]
    fn a_closed_window_ends_its_sessions() {
        let mut r = Registry::<()>::default();
        let a = r.open("t1", "main", ()).0;
        r.open("t1", "panel-tab_a", ());
        r.open("t2", "panel-tab_a", ());
        assert!(!r.remove_window("panel-tab_b"));
        assert!(r.remove_window("panel-tab_a"));
        assert_eq!(r.ids(), vec![a]);
    }

    // I4 I5 I6 ownership, unknown sessions and stale generations.
    #[test]
    fn frames_are_checked() {
        let mut r = Registry::<()>::default();
        let id = r.open("t1", "main", ()).0;
        assert_eq!(r.accept("main", &h(id + 1, 0, 0)), Err(Refused::Unknown));
        assert_eq!(r.accept("other", &h(id, 0, 0)), Err(Refused::NotYours));
        assert_eq!(r.close(id, "other").err(), Some(Refused::NotYours));
        assert!(r.accept("main", &h(id, 2, 0)).is_ok());
        assert_eq!(r.accept("main", &h(id, 1, 1)), Err(Refused::Stale));
        assert!(r.accept("main", &h(id, 2, 1)).is_ok());
        assert!(r.accept("main", &h(id, 2, 5)).is_ok());
        // A new generation restarts the sequence.
        assert!(r.accept("main", &h(id, 3, 0)).is_ok());
        assert_eq!(r.counters, Counters { frames: 4, stale: 1, refused: 2, gaps: 1, dropped: 0 });
        assert_eq!(r.wanted(), vec![Wanted { hidden: false, id, generation: 3, pack: "", lang: "", translate: false }]);
    }

    // W2 after a worker restart the cues keep going up, so the window doesn't drop them.
    #[test]
    fn cues_keep_rising_across_restarts() {
        let mut r = Registry::<()>::default();
        let id = r.open("t1", "main", ()).0;
        let e = r.get_mut(id).unwrap();
        assert_eq!((e.cue(0), e.cue(0), e.cue(4)), (0, 0, 4));
        e.restarted();
        assert_eq!(e.cue(0), 5);
        assert_eq!(e.cue(1), 6);
        e.restarted();
        e.restarted();
        assert_eq!(e.cue(0), 7);
    }

    #[test]
    fn failed_sessions_are_not_wanted() {
        let mut r = Registry::<()>::default();
        let a = r.open("t1", "main", ()).0;
        let b = r.open("t2", "main", ()).0;
        r.get_mut(a).unwrap().failed = true;
        let e = r.get_mut(b).unwrap();
        e.pack = "nemotron-3.5-560";
        e.spoken = "fr";
        e.translate = true;
        let want = Wanted { hidden: false, id: b, generation: 0, pack: "nemotron-3.5-560", lang: "fr", translate: true };
        assert_eq!(r.wanted(), vec![want]);
    }

    fn ev(cue: u64, revision: u32) -> Shown {
        let event = CaptionEvent {
            session: cyex_captions::SessionId(1),
            generation: cyex_captions::Generation(1),
            cue,
            revision,
            kind: cyex_captions::CueKind::Partial,
            start: 0.0,
            end: 1.0,
            text: format!("{cue}.{revision}"),
        };
        Shown { event, english: cue % 2 == 1 }
    }

    // H1 a hidden tile gets nothing; shown again, exactly the newest event; nothing older replays.
    #[test]
    fn h1_hidden_tiles_hold_the_newest_only() {
        let mut r = Registry::<()>::default();
        let id = r.open("t1", "main", ()).0;
        let e = r.get_mut(id).unwrap();
        assert!(e.offer(ev(0, 0)).is_some(), "shown: sent at once");
        assert!(e.set_hidden(true).is_none());
        let sent: Vec<_> = (1..40).filter_map(|i| e.offer(ev(i / 3, (i % 3) as u32))).collect();
        assert!(sent.is_empty(), "hidden: nothing delivered");
        let back = e.set_hidden(false).expect("newest held");
        assert_eq!((back.event.cue, back.event.revision, back.english), (13, 0, true));
        assert!(e.set_hidden(false).is_none(), "nothing older replays");
        assert!(e.offer(ev(14, 0)).is_some());
        // Hidden and shown with nothing new: nothing to send.
        e.set_hidden(true);
        assert!(e.set_hidden(false).is_none());
    }
}
