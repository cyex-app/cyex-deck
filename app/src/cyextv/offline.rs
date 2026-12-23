//! V118-34 Offline screens: one lookup per channel in 30 s, however many tiles or windows ask,
//! failures included. The page asks when it shows an offline channel, never for a list.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cyex_emotes::cyextv::offline::{self, OfflineScreen};
use cyex_settings::Partition;
use cyex_settings::schema::{OfflineScreens, Player};
use tauri::{AppHandle, Manager};
use tokio::sync::OnceCell;

use crate::settings::Settings;

/// As long as cyex.tv lets an answer be kept.
const KEEP: Duration = Duration::from_secs(30);

type Answer = Arc<OnceCell<Option<OfflineScreen>>>;

#[derive(Default)]
pub struct Lookups(Mutex<HashMap<String, (Instant, Answer)>>);

impl Lookups {
    /// The answer that is kept or on its way for `id`, else a new one to fill. Old ones go.
    fn slot(&self, id: &str, now: Instant) -> Answer {
        let mut all = self.0.lock().unwrap_or_else(|p| p.into_inner());
        all.retain(|_, (at, _)| now.duration_since(*at) < KEEP);
        all.entry(id.to_owned()).or_insert_with(|| (now, Answer::default())).1.clone()
    }
}

/// The channel's screen; none with the setting off (nothing is asked then).
pub async fn offline_screen(app: &AppHandle, channel_id: &str) -> Option<OfflineScreen> {
    let wanted = app.state::<Settings>().read_arc::<Player>(Partition::Player).offline_screens;
    if !cyex_core::CYEXTV_READY || wanted == OfflineScreens::Off || !offline::valid_id(channel_id) {
        return None;
    }
    let slot = app.state::<Lookups>().slot(channel_id, Instant::now());
    slot.get_or_init(|| offline::channel(channel_id)).await.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn v118_34_one_ask_per_channel_in_30_s_none_kept_too() {
        let l = Lookups::default();
        let t = Instant::now();
        let a = l.slot("1", t);
        assert!(Arc::ptr_eq(&a, &l.slot("1", t)), "a second tile waits for the same answer");
        a.get_or_init(|| async { None }).await;
        assert!(l.slot("1", t + Duration::from_secs(29)).initialized(), "a failure is kept as well");
        assert!(!l.slot("2", t).initialized());
        assert!(!l.slot("1", t + Duration::from_secs(30)).initialized());
        assert_eq!(l.0.lock().unwrap().len(), 1, "old ones go");
    }
}
