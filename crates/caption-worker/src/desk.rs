//! Lines on their way into English (pass 6, docs/captions/pass6-translation.md).
//!
//! The output thread keeps the `Desk`: what waits, for whom, and until when. The model runs on a
//! thread of its own with one line at a time, so recognition never waits for it. For every line
//! the original is the way out: before the model is ready, when it refuses, and when a finished
//! sentence has waited `DEADLINE`.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use cyex_captions::wire::{FromWorker, Translation};
use cyex_captions::{CaptionEvent, CueKind, Generation, SessionId};

/// A finished sentence without a translation by then goes out as it is.
pub const DEADLINE: Duration = Duration::from_millis(800);
/// Least time between two translations of a sentence still being spoken.
pub const PARTIAL_GAP: Duration = Duration::from_millis(500);
/// Finished sentences waiting per session; the oldest goes out untranslated.
pub const MAX_FINALS: usize = 8;
/// The model hangs: no more translation in this process.
pub const STUCK: Duration = Duration::from_secs(5);

/// The model side. Lives on the translator thread; `lang` is the spoken language.
pub trait Engine {
    fn load(&mut self, lang: &'static str) -> bool;
    fn unload(&mut self, lang: &'static str);
    /// `None`: keep the original.
    fn translate(&mut self, lang: &'static str, text: &str, cancel: &AtomicBool) -> Option<String>;
}

enum Job {
    Load(&'static str),
    Unload(&'static str),
    Line { ticket: u64, lang: &'static str, text: String, cancel: Arc<AtomicBool> },
}

enum Reply {
    Loaded(&'static str, bool),
    Line(u64, Option<String>),
}

struct Line {
    event: CaptionEvent,
    since: Instant,
}

struct Session {
    lang: &'static str,
    generation: Generation,
    partial: Option<Line>,
    finals: VecDeque<Line>,
    last_partial: Option<Instant>,
}

struct Flight {
    ticket: u64,
    /// Taken when the answer isn't wanted any more.
    line: Option<Line>,
    cancel: Arc<AtomicBool>,
    began: Instant,
}

impl Flight {
    fn drop_line(&mut self) -> Option<Line> {
        self.cancel.store(true, Ordering::Relaxed);
        self.line.take()
    }
}

type Start = Box<dyn FnOnce(Receiver<Work>)>;
type Work = (Job, Sender<Reply>);

pub struct Desk {
    start: Option<Start>,
    jobs: Option<Sender<Work>>,
    answers: (Sender<Reply>, Receiver<Reply>),
    sessions: BTreeMap<SessionId, Session>,
    langs: BTreeMap<&'static str, Translation>,
    flight: Option<Flight>,
    tickets: u64,
    /// The thread hung or couldn't start.
    dead: bool,
}

impl Desk {
    /// `make` builds the engine on the translator thread, which starts with the first session.
    pub fn new<E: Engine>(make: impl FnOnce() -> E + Send + 'static) -> Self {
        Self::with_start(Box::new(move |rx| {
            let run = move || work(&mut make(), &rx);
            // Not started: `rx` is gone, so the first job fails and the sessions say so.
            let _ = std::thread::Builder::new().name("translate".into()).spawn(run);
        }))
    }

    fn with_start(start: Start) -> Self {
        Self {
            start: Some(start),
            jobs: None,
            answers: channel(),
            sessions: BTreeMap::new(),
            langs: BTreeMap::new(),
            flight: None,
            tickets: 0,
            dead: false,
        }
    }

    /// Something waits for the model, or for its deadline.
    pub fn busy(&self) -> bool {
        self.flight.is_some()
            || self.langs.values().any(|s| *s == Translation::Loading)
            || self.sessions.values().any(|s| s.partial.is_some() || !s.finals.is_empty())
    }

    fn send(&mut self, job: Job) {
        if let Some(start) = self.start.take() {
            let (tx, rx) = channel();
            self.jobs = Some(tx);
            start(rx);
        }
        let sent = self.jobs.as_ref().is_some_and(|tx| tx.send((job, self.answers.0.clone())).is_ok());
        self.dead |= !sent;
    }

    /// This session's lines are wanted in English.
    pub fn open(&mut self, id: SessionId, generation: Generation, lang: &'static str, out: &mut Vec<FromWorker>) {
        self.close(id);
        let new = Session { lang, generation, partial: None, finals: VecDeque::new(), last_partial: None };
        self.sessions.insert(id, new);
        if !self.dead && !self.langs.contains_key(lang) {
            self.langs.insert(lang, Translation::Loading);
            self.send(Job::Load(lang));
        }
        let state = if self.dead { Translation::Failed } else { self.langs.get(lang).copied().unwrap_or(Translation::Failed) };
        out.push(FromWorker::Translation { session: id, state });
    }

    /// Its waiting lines are nobody's any more. A language without sessions leaves the memory.
    pub fn close(&mut self, id: SessionId) {
        let Some(gone) = self.sessions.remove(&id) else { return };
        self.abandon(|e| e.session == id);
        if !self.dead && !self.sessions.values().any(|s| s.lang == gone.lang) && self.langs.remove(gone.lang).is_some() {
            self.send(Job::Unload(gone.lang));
        }
    }

    fn abandon(&mut self, which: impl Fn(&CaptionEvent) -> bool) {
        if let Some(f) = &mut self.flight
            && f.line.as_ref().is_some_and(|l| which(&l.event))
        {
            f.drop_line();
        }
    }

    fn ready(&self, lang: &str) -> bool {
        !self.dead && self.langs.get(lang) == Some(&Translation::Ready)
    }

    /// A line from the recogniser: kept for the translator or passed on as it is.
    pub fn take(&mut self, event: CaptionEvent, now: Instant, out: &mut Vec<FromWorker>) {
        let id = event.session;
        let ready = self.sessions.get(&id).is_some_and(|s| self.ready(s.lang));
        let Some(s) = self.sessions.get_mut(&id) else {
            return out.push(FromWorker::Event(event));
        };
        if event.generation > s.generation {
            s.generation = event.generation;
            s.partial = None;
            s.finals.clear();
            s.last_partial = None;
            let generation = event.generation;
            self.abandon(|e| e.session == id && e.generation < generation);
        }
        let Some(s) = self.sessions.get_mut(&id) else { return };
        if !ready || event.text.trim().is_empty() {
            return out.push(FromWorker::Event(event));
        }
        let line = Line { event, since: now };
        if line.event.kind == CueKind::Partial {
            s.partial = Some(line);
            return;
        }
        s.partial = None;
        s.last_partial = None;
        s.finals.push_back(line);
        if s.finals.len() > MAX_FINALS
            && let Some(l) = s.finals.pop_front()
        {
            out.push(FromWorker::Event(l.event));
        }
        // A finished sentence doesn't wait for a guess at an unfinished one.
        self.abandon(|e| e.kind == CueKind::Partial);
    }

    /// Takes answers in, lets nobody wait too long, and hands over the next line.
    pub fn step(&mut self, now: Instant, out: &mut Vec<FromWorker>) {
        while let Ok(a) = self.answers.1.try_recv() {
            match a {
                Reply::Loaded(lang, ok) => {
                    // Unloaded again in the meantime: another `Loaded` follows if it's wanted.
                    let Some(state) = self.langs.get_mut(lang) else { continue };
                    *state = if ok { Translation::Ready } else { Translation::Failed };
                    let state = *state;
                    let of = self.sessions.iter().filter(|(_, s)| s.lang == lang);
                    out.extend(of.map(|(id, _)| FromWorker::Translation { session: *id, state }));
                }
                Reply::Line(ticket, text) => {
                    if self.flight.as_ref().is_none_or(|f| f.ticket != ticket) {
                        continue;
                    }
                    let Some(Line { event, .. }) = self.flight.take().and_then(|f| f.line) else { continue };
                    match text {
                        Some(text) => out.push(FromWorker::Translated(CaptionEvent { text, ..event })),
                        None if event.kind == CueKind::Final => out.push(FromWorker::Event(event)),
                        None => {}
                    }
                }
            }
        }

        let late = |l: &Line| l.event.kind == CueKind::Final && now.saturating_duration_since(l.since) >= DEADLINE;
        if let Some(f) = &mut self.flight {
            if f.line.as_ref().is_some_and(late)
                && let Some(l) = f.drop_line()
            {
                out.push(FromWorker::Event(l.event));
            }
            if now.saturating_duration_since(f.began) >= STUCK {
                self.dead = true;
            }
        }
        for s in self.sessions.values_mut() {
            while s.finals.front().is_some_and(late)
                && let Some(l) = s.finals.pop_front()
            {
                out.push(FromWorker::Event(l.event));
            }
        }
        if self.dead {
            return self.give_up(out);
        }
        if self.flight.is_none()
            && let Some((lang, line)) = self.next(now)
        {
            self.tickets += 1;
            let cancel = Arc::new(AtomicBool::new(false));
            let job = Job::Line { ticket: self.tickets, lang, text: line.event.text.clone(), cancel: cancel.clone() };
            self.flight = Some(Flight { ticket: self.tickets, line: Some(line), cancel, began: now });
            self.send(job);
        }
    }

    /// Finished sentences first, the longest waiting of each kind before the others.
    fn next(&mut self, now: Instant) -> Option<(&'static str, Line)> {
        let first = self.sessions.values_mut().filter(|s| !s.finals.is_empty());
        if let Some(s) = first.min_by_key(|s| s.finals.front().map(|l| l.since)) {
            return Some((s.lang, s.finals.pop_front()?));
        }
        let rested = |s: &Session| s.last_partial.is_none_or(|t| now.saturating_duration_since(t) >= PARTIAL_GAP);
        let first = self.sessions.values_mut().filter(|s| s.partial.is_some() && rested(s));
        let s = first.min_by_key(|s| s.partial.as_ref().map(|l| l.since))?;
        s.last_partial = Some(now);
        Some((s.lang, s.partial.take()?))
    }

    /// Everything that waits goes out as it is, once; later lines pass straight through.
    fn give_up(&mut self, out: &mut Vec<FromWorker>) {
        if self.langs.is_empty() && self.flight.is_none() {
            return;
        }
        self.langs.clear();
        if let Some(l) = self.flight.take().and_then(|mut f| f.drop_line())
            && l.event.kind == CueKind::Final
        {
            out.push(FromWorker::Event(l.event));
        }
        for (id, s) in &mut self.sessions {
            s.partial = None;
            out.extend(s.finals.drain(..).map(|l| FromWorker::Event(l.event)));
            out.push(FromWorker::Translation { session: *id, state: Translation::Failed });
        }
    }
}

/// The translator thread. Ends with the desk.
fn work(engine: &mut impl Engine, rx: &Receiver<Work>) {
    while let Ok((job, answer)) = rx.recv() {
        let reply = match job {
            Job::Load(lang) => Reply::Loaded(lang, engine.load(lang)),
            Job::Unload(lang) => {
                engine.unload(lang);
                continue;
            }
            Job::Line { ticket, lang, text, cancel } => {
                let done = !cancel.load(Ordering::Relaxed);
                Reply::Line(ticket, done.then(|| engine.translate(lang, &text, &cancel)).flatten())
            }
        };
        if answer.send(reply).is_err() {
            return;
        }
    }
}

#[cfg(test)]
#[path = "desk_tests.rs"]
mod tests;
