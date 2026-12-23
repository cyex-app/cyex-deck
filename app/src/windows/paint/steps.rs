//! V118-26 The last things the app's pages did, kept in Rust so they outlive a page that hangs, and
//! written to `paint.log` with the hang. The page tells its steps as it goes (`ui/src/lib/steps.ts`,
//! Linux only, a few a second at most) over a WebKit message handler: an `invoke` needs the page's
//! main thread once more to go out, so the step a page hangs in would never arrive. What Rust sent
//! each chat view comes from the flusher. Kinds and counts only: no names, no text.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Steps kept, and how many a hang writes.
const KEPT: usize = 120;
const SHOWN: usize = 60;

/// What a page did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PageStep {
    /// Starts to apply a chat batch: events, lines the chat has.
    Batch,
    /// Puts queued history lines above: lines, chunks left.
    History,
    /// Slides new lines in: px.
    Glide,
    /// A new line grew after it was drawn: px the list is from its end.
    Grown,
    /// The chat list has another height: px, before.
    Height,
    /// The number of drawn lines changes: lines, before.
    Window,
    /// Draws older lines, or a jump's: lines drawn.
    Older,
    /// A tab's chat went out of sight (1) or came back (0).
    Away,
    /// The page is shown (1) or hidden (0).
    Shown,
    /// A chat's emotes are in and its lines are read again.
    Emotes,
    /// V118-59 A player gets a new source: 1 for sound only, 1 for live.
    Load,
    /// V118-59 A player's first picture: ms since its load.
    Playing,
    /// V118-59 A player goes.
    Gone,
    /// V118-59 A player's picture stands still: ms still buffered.
    Stall,
}

impl PageStep {
    /// By the name `ui/src/lib/steps.ts` sends.
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "batch" => Self::Batch,
            "history" => Self::History,
            "glide" => Self::Glide,
            "grown" => Self::Grown,
            "height" => Self::Height,
            "window" => Self::Window,
            "older" => Self::Older,
            "away" => Self::Away,
            "shown" => Self::Shown,
            "emotes" => Self::Emotes,
            "load" => Self::Load,
            "playing" => Self::Playing,
            "gone" => Self::Gone,
            "stall" => Self::Stall,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
enum What {
    Page { main: bool, kind: PageStep, a: i32, b: i32, skipped: u32 },
    /// Sent to a chat view: messages, changed lines, history lines, other events, in so many batches.
    Sent { view: u32, lines: u32, updates: u32, history: u32, other: u32, batches: u32 },
}

#[derive(Default)]
struct Ring(VecDeque<(Instant, What)>);

impl Ring {
    fn add(&mut self, at: Instant, what: What) {
        // Batches to the same view in a row are one step: a busy chat gets 20 a second.
        if let (What::Sent { view, lines, updates, history, other, batches }, Some((t, What::Sent { view: v, lines: l, updates: u, history: h, other: o, batches: b }))) =
            (&what, self.0.back_mut())
            && view == v
            && at.saturating_duration_since(*t) < Duration::from_secs(1)
        {
            (*l, *u, *h, *o, *b) = (*l + lines, *u + updates, *h + history, *o + other, *b + batches);
            return;
        }
        if self.0.len() == KEPT {
            self.0.pop_front();
        }
        self.0.push_back((at, what));
    }

    /// The newest steps, oldest first, with how long before `now` each was.
    fn text(&self, now: Instant) -> String {
        let skip = self.0.len().saturating_sub(SHOWN);
        let steps: Vec<String> = self
            .0
            .iter()
            .skip(skip)
            .map(|(at, w)| {
                let ago = now.saturating_duration_since(*at).as_millis();
                match w {
                    What::Page { main, kind, a, b, skipped } => {
                        let who = if *main { "main" } else { "other" };
                        let more = if *skipped > 0 { format!(" +{skipped}") } else { String::new() };
                        format!("-{ago} {who} {kind:?} {a} {b}{more}")
                    }
                    What::Sent { view, lines, updates, history, other, batches } => {
                        let counts = [("lines", lines), ("updates", updates), ("history", history), ("other", other)];
                        let counts: String = counts.iter().filter(|(_, n)| **n > 0).map(|(k, n)| format!(" {k} {n}")).collect();
                        format!("-{ago} sent v{view}{counts} in {batches}")
                    }
                }
            })
            .collect();
        if steps.is_empty() { "none".into() } else { steps.join("; ") }
    }
}

static STEPS: Mutex<Ring> = Mutex::new(Ring(VecDeque::new()));

fn add(what: What) {
    STEPS.lock().unwrap_or_else(|p| p.into_inner()).add(Instant::now(), what);
}

/// A page's step as it comes: `<1 for the main page> <kind> <a> <b> <the same kind left out since>`.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
pub fn page(line: &str) {
    if let Some(what) = read(line) {
        add(what);
    }
}

/// Anything that isn't a step is dropped, so nothing else a page says can reach the log.
fn read(line: &str) -> Option<What> {
    let mut f = line.split(' ');
    let main = f.next()? == "1";
    let kind = PageStep::named(f.next()?)?;
    let (a, b, skipped) = (f.next()?.parse().ok()?, f.next()?.parse().ok()?, f.next()?.parse().ok()?);
    f.next().is_none().then_some(What::Page { main, kind, a, b, skipped })
}

/// A batch goes to a chat view.
pub fn sent(view: u32, events: &[cyex_chat::model::RoomEvent]) {
    use cyex_chat::model::RoomEvent;
    let (mut lines, mut updates, mut history, mut other) = (0, 0, 0, 0);
    for e in events {
        match e {
            RoomEvent::Message { .. } => lines += 1,
            RoomEvent::Update { .. } | RoomEvent::Delete { .. } | RoomEvent::ClearUser { .. } => updates += 1,
            RoomEvent::History { messages } | RoomEvent::Gap { messages } => history += u32::try_from(messages.len()).unwrap_or(u32::MAX),
            _ => other += 1,
        }
    }
    add(What::Sent { view, lines, updates, history, other, batches: 1 });
}

/// V118-59 For the hang's log line and the debug recording (memory that jumped): the last steps, each with how many ms ago it was.
pub fn last() -> String {
    STEPS.lock().unwrap_or_else(|p| p.into_inner()).text(Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent_to(view: u32, lines: u32) -> What {
        What::Sent { view, lines, updates: 0, history: 0, other: 0, batches: 1 }
    }

    #[test]
    fn v118_26_only_steps_are_read() {
        assert_eq!(read("1 glide 44 -2 3"), Some(What::Page { main: true, kind: PageStep::Glide, a: 44, b: -2, skipped: 3 }));
        assert_eq!(read("0 away 1 0 0"), Some(What::Page { main: false, kind: PageStep::Away, a: 1, b: 0, skipped: 0 }));
        for odd in ["", "1", "1 hello 1 2 3", "1 glide x 2 3", "1 glide 1 2", "1 glide 1 2 3 4", "1 glide 1 2 -3"] {
            assert_eq!(read(odd), None, "{odd}");
        }
        // Every name the page can send is known here, and the other way round.
        let ts = include_str!("../../../../ui/src/lib/steps.ts");
        let names = ts.split_once("export type PageStep =").and_then(|(_, r)| r.split_once(';')).expect("the names").0;
        let names: Vec<&str> = names.split('\'').skip(1).step_by(2).collect();
        assert_eq!(names.len(), 14);
        assert!(names.iter().all(|n| PageStep::named(n).is_some()));
    }

    #[test]
    fn v118_26_the_last_steps_read_oldest_first_and_stay_few() {
        let (mut r, t) = (Ring::default(), Instant::now());
        assert_eq!(r.text(t), "none");
        r.add(t, sent_to(3, 2));
        r.add(t + Duration::from_millis(50), sent_to(3, 5));
        r.add(t + Duration::from_millis(60), What::Page { main: true, kind: PageStep::Batch, a: 7, b: 1000, skipped: 0 });
        r.add(t + Duration::from_millis(70), What::Page { main: false, kind: PageStep::Glide, a: 44, b: 0, skipped: 3 });
        r.add(t + Duration::from_millis(80), sent_to(4, 1));
        assert_eq!(
            r.text(t + Duration::from_secs(12)),
            "-12000 sent v3 lines 7 in 2; -11940 main Batch 7 1000; -11930 other Glide 44 0 +3; \
             -11920 sent v4 lines 1 in 1"
        );
        for i in 0..1000 {
            r.add(t + Duration::from_secs(13), What::Page { main: true, kind: PageStep::Height, a: i, b: 0, skipped: 0 });
        }
        assert_eq!(r.0.len(), KEPT);
        let text = r.text(t + Duration::from_secs(13));
        assert_eq!(text.split("; ").count(), SHOWN);
        assert!(text.ends_with("Height 999 0"));
    }
}
