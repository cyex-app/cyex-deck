//! V115-ST12 A milestone crossed while counting: one corner card per 10 min, only when
//! "Milestones" is Corner card and streamer mode doesn't hide stats. The rest are on the page.

use std::time::{Duration, Instant};

use cyex_settings::schema::MilestoneShow;
use cyex_stats::WatchMilestone;
use tauri::{AppHandle, Manager};

use crate::cards::{Card, Kind};
use crate::toasts::Open;

const GAP: Duration = Duration::from_secs(600);

/// Whether a card may show now; marks it shown.
fn turn(last: &mut Option<Instant>, now: Instant) -> bool {
    if last.is_some_and(|t| now.duration_since(t) < GAP) {
        return false;
    }
    *last = Some(now);
    true
}

pub fn reached(app: &AppHandle, mut list: Vec<WatchMilestone>) {
    if list.is_empty() || super::settings(app).milestones != MilestoneShow::Card {
        return;
    }
    if crate::streamer::hides(app, |s| s.hide_stats) {
        return;
    }
    let Some(state) = app.try_state::<super::State>() else { return };
    if !turn(&mut super::lock(&state.last_card), Instant::now()) {
        return;
    }
    // One card for what came at once; the page lists them all.
    let Some(m) = list.pop() else { return };
    crate::cards::show(
        app,
        Card { kind: Kind::Milestone, title: m.title, text: m.text, image: m.image, open: Open::Stats { page: Some("milestones".into()) } },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_card_per_ten_minutes() {
        let mut last = None;
        let t = Instant::now();
        assert!(turn(&mut last, t));
        assert!(!turn(&mut last, t + Duration::from_secs(599)));
        assert!(turn(&mut last, t + Duration::from_secs(600)));
    }
}
