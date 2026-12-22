use super::*;

/// The desk with its thread played by hand: nothing here depends on the clock or a scheduler.
struct Stage {
    desk: Desk,
    work: Receiver<Work>,
    waiting: VecDeque<Work>,
    t0: Instant,
}

fn stage() -> Stage {
    let (tx, rx) = channel::<Work>();
    let desk = Desk::with_start(Box::new(move |jobs| {
        std::thread::spawn(move || jobs.iter().try_for_each(|j| tx.send(j)));
    }));
    Stage { desk, work: rx, waiting: VecDeque::new(), t0: Instant::now() }
}

impl Stage {
    fn at(&self, ms: u64) -> Instant {
        self.t0 + Duration::from_millis(ms)
    }

    fn step(&mut self, ms: u64) -> Vec<FromWorker> {
        let mut out = Vec::new();
        self.desk.step(self.at(ms), &mut out);
        out
    }

    fn take(&mut self, ms: u64, e: CaptionEvent) -> Vec<FromWorker> {
        let mut out = Vec::new();
        self.desk.take(e, self.at(ms), &mut out);
        out
    }

    fn open(&mut self, id: u64, lang: &'static str) -> Vec<FromWorker> {
        let mut out = Vec::new();
        self.desk.open(SessionId(id), Generation(1), lang, &mut out);
        out
    }

    /// The next job for the thread.
    fn job(&mut self) -> Work {
        self.waiting.pop_front().unwrap_or_else(|| self.work.recv_timeout(Duration::from_secs(5)).expect("a job"))
    }

    fn no_job(&mut self) {
        assert!(self.work.recv_timeout(Duration::from_millis(30)).is_err(), "nothing for the thread");
    }

    fn load(&mut self, ok: bool) {
        let (Job::Load(lang), answer) = self.job() else { panic!("a load") };
        answer.send(Reply::Loaded(lang, ok)).unwrap();
    }

    /// Answers the next line; returns what was asked and whether it had been cancelled.
    fn answer(&mut self, text: Option<&str>) -> (String, bool) {
        let (Job::Line { ticket, text: asked, cancel, .. }, answer) = self.job() else { panic!("a line") };
        answer.send(Reply::Line(ticket, text.map(str::to_owned))).unwrap();
        (asked, cancel.load(Ordering::Relaxed))
    }

    fn ready(lang: &'static str, ids: &[u64]) -> Self {
        let mut s = stage();
        for id in ids {
            s.open(*id, lang);
        }
        s.load(true);
        assert_eq!(s.step(0).len(), ids.len());
        s
    }
}

fn line(id: u64, cue: u64, revision: u32, kind: CueKind, text: &str) -> CaptionEvent {
    CaptionEvent { session: SessionId(id), generation: Generation(1), cue, revision, kind, start: 1.0, end: 2.0, text: text.into() }
}
fn part(id: u64, cue: u64, revision: u32, text: &str) -> CaptionEvent {
    line(id, cue, revision, CueKind::Partial, text)
}
fn done(id: u64, cue: u64, text: &str) -> CaptionEvent {
    line(id, cue, 90, CueKind::Final, text)
}
fn state(id: u64, state: Translation) -> FromWorker {
    FromWorker::Translation { session: SessionId(id), state }
}

#[test]
fn originals_until_the_model_is_ready_then_english() {
    let mut s = stage();
    assert_eq!(s.open(1, "es"), [state(1, Translation::Loading)]);
    let e = part(1, 0, 1, "hola a todos");
    assert_eq!(s.take(0, e.clone()), [FromWorker::Event(e)], "shown at once");
    s.load(true);
    assert_eq!(s.step(10), [state(1, Translation::Ready)]);
    let e = done(1, 0, "hola a todos");
    assert_eq!(s.take(20, e.clone()), [], "kept for the translator");
    assert_eq!(s.step(20), []);
    assert_eq!(s.answer(Some("hello everyone")), ("hola a todos".into(), false));
    // The same cue and revision, so the page puts it in the original's place.
    assert_eq!(s.step(40), [FromWorker::Translated(CaptionEvent { text: "hello everyone".into(), ..e })]);
}

#[test]
fn sessions_without_translation_pass_straight_through() {
    let mut s = Stage::ready("es", &[1]);
    for e in [part(2, 0, 1, "hello"), done(2, 0, "hello there")] {
        assert_eq!(s.take(0, e.clone()), [FromWorker::Event(e)]);
    }
    assert_eq!(s.step(0), []);
    s.no_job();
}

#[test]
fn a_missing_model_keeps_the_originals() {
    let mut s = stage();
    s.open(1, "es");
    s.load(false);
    assert_eq!(s.step(5), [state(1, Translation::Failed)]);
    let e = done(1, 0, "hola a todos");
    assert_eq!(s.take(6, e.clone()), [FromWorker::Event(e)]);
    assert_eq!(s.step(7), [], "said once");
}

#[test]
fn a_refused_sentence_shows_the_original() {
    let mut s = Stage::ready("fr", &[1]);
    let e = done(1, 0, "merci @Luz");
    s.take(0, e.clone());
    s.step(0);
    s.answer(None);
    assert_eq!(s.step(20), [FromWorker::Event(e)]);
    // A guess at an unfinished sentence that is refused shows nothing: the next one follows.
    s.take(30, part(1, 1, 1, "oui"));
    s.step(30);
    s.answer(None);
    assert_eq!(s.step(50), []);
}

#[test]
fn a_slow_model_never_holds_a_sentence_past_the_deadline() {
    let mut s = Stage::ready("es", &[1, 2]);
    let (a, b) = (done(1, 0, "uno dos tres"), done(2, 0, "cuatro cinco seis"));
    s.take(0, a.clone());
    s.take(1, b.clone());
    assert_eq!(s.step(1), []);
    assert_eq!(s.step(799), []);
    assert_eq!(s.step(800), [FromWorker::Event(a)], "the one being translated");
    assert_eq!(s.step(801), [FromWorker::Event(b)], "the one behind it");
    // The late answer is nobody's, and the desk goes on.
    assert_eq!(s.answer(Some("one two three")), ("uno dos tres".into(), true));
    assert_eq!(s.step(900), []);
    s.take(910, done(1, 1, "siete ocho nueve"));
    s.step(910);
    assert_eq!(s.answer(Some("seven eight nine")).0, "siete ocho nueve");
    assert!(matches!(&s.step(930)[..], [FromWorker::Translated(_)]));
}

#[test]
fn a_hung_model_is_given_up_once() {
    let mut s = Stage::ready("es", &[1]);
    let e = done(1, 0, "uno dos tres");
    s.take(0, e.clone());
    s.step(0);
    assert_eq!(s.step(900), [FromWorker::Event(e)]);
    s.take(4990, done(1, 1, "cuatro cinco"));
    assert_eq!(s.step(5000), [FromWorker::Event(done(1, 1, "cuatro cinco")), state(1, Translation::Failed)]);
    assert_eq!(s.step(5020), []);
    let e = done(1, 2, "seis siete ocho");
    assert_eq!(s.take(5030, e.clone()), [FromWorker::Event(e)]);
    assert_eq!(s.open(2, "es"), [state(2, Translation::Failed)]);
}

#[test]
fn unfinished_sentences_only_keep_the_newest_and_take_turns() {
    let mut s = Stage::ready("es", &[1]);
    s.take(0, part(1, 0, 1, "a"));
    s.take(1, part(1, 0, 2, "a b"));
    s.take(2, part(1, 0, 3, "a b c"));
    s.step(2);
    assert_eq!(s.answer(Some("x")).0, "a b c");
    assert_eq!(s.step(20).len(), 1);
    s.take(30, part(1, 0, 4, "a b c d"));
    s.step(30);
    s.no_job();
    s.step(502);
    assert_eq!(s.answer(Some("y")).0, "a b c d");
}

#[test]
fn a_finished_sentence_overtakes_guesses() {
    let mut s = Stage::ready("es", &[1, 2]);
    s.take(0, part(1, 0, 1, "guess one"));
    s.step(0);
    s.take(5, part(2, 0, 1, "guess two"));
    s.take(10, done(1, 0, "the end"));
    s.step(10);
    // The guess being translated is cut short and never shown.
    assert_eq!(s.answer(Some("late")), ("guess one".into(), true));
    assert_eq!(s.step(15), []);
    assert_eq!(s.answer(Some("END")).0, "the end");
    assert!(matches!(&s.step(20)[..], [FromWorker::Translated(e)] if e.text == "END"));
    assert_eq!(s.answer(Some("TWO")).0, "guess two");
}

#[test]
fn too_many_sentences_let_the_oldest_go_in_order() {
    let mut s = Stage::ready("es", &[1]);
    s.take(0, done(1, 0, "in flight"));
    s.step(0);
    let mut out = Vec::new();
    for cue in 1..=MAX_FINALS as u64 + 2 {
        out.extend(s.take(cue, done(1, cue, "waiting")));
    }
    let cues: Vec<u64> = out.iter().map(|m| if let FromWorker::Event(e) = m { e.cue } else { panic!() }).collect();
    assert_eq!(cues, [1, 2]);
}

#[test]
fn stale_lines_are_dropped() {
    let mut s = Stage::ready("es", &[1]);
    s.take(0, done(1, 0, "before the seek"));
    s.step(0);
    s.take(1, done(1, 1, "also before"));
    let after = CaptionEvent { generation: Generation(2), ..done(1, 2, "after the seek") };
    s.take(2, after.clone());
    s.step(2);
    assert_eq!(s.answer(Some("old")), ("before the seek".into(), true));
    assert_eq!(s.step(3), []);
    assert_eq!(s.answer(Some("new")).0, "after the seek");
    assert_eq!(s.step(4), [FromWorker::Translated(CaptionEvent { text: "new".into(), ..after })]);
}

#[test]
fn closing_drops_its_lines_and_the_last_one_unloads() {
    let mut s = Stage::ready("es", &[1, 2]);
    s.take(0, done(1, 0, "uno dos tres"));
    s.step(0);
    s.desk.close(SessionId(1));
    assert_eq!(s.answer(Some("one two three")), ("uno dos tres".into(), true));
    assert_eq!(s.step(10), []);
    s.no_job();
    s.desk.close(SessionId(2));
    assert!(matches!(s.job().0, Job::Unload("es")));
    // On again: loaded again, originals until then.
    assert_eq!(s.open(3, "es"), [state(3, Translation::Loading)]);
    s.load(true);
    assert_eq!(s.step(20), [state(3, Translation::Ready)]);
}

#[test]
fn a_real_thread_answers_and_a_sleeping_one_never_blocks_the_desk() {
    struct Slow;
    impl Engine for Slow {
        fn load(&mut self, _: &'static str) -> bool {
            true
        }
        fn unload(&mut self, _: &'static str) {}
        fn translate(&mut self, _: &'static str, _: &str, _: &AtomicBool) -> Option<String> {
            std::thread::sleep(Duration::from_secs(60));
            None
        }
    }
    let mut desk = Desk::new(|| Slow);
    let mut out = Vec::new();
    desk.open(SessionId(1), Generation(1), "es", &mut out);
    let began = Instant::now();
    while !out.contains(&state(1, Translation::Ready)) && began.elapsed() < Duration::from_secs(10) {
        desk.step(Instant::now(), &mut out);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(out.contains(&state(1, Translation::Ready)));
    desk.take(done(1, 0, "uno dos tres"), Instant::now(), &mut out);
    let began = Instant::now();
    for _ in 0..1000 {
        desk.step(Instant::now(), &mut out);
    }
    assert!(began.elapsed() < Duration::from_millis(500), "steps never wait");
    drop(desk);
    assert!(began.elapsed() < Duration::from_secs(1), "nor does the end");
}
