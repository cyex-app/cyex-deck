//! V115-ST10 VODs the app already read (a channel's Videos page, an opened VOD) link to the
//! streams they recorded: an archive whose channel matches and that was published within
//! 5 min of a recorded start. Local only: no request is made for this.

use cyex_stats::VodFact;
use tauri::AppHandle;

/// One VOD as the app saw it.
pub struct Seen<'a> {
    pub channel_id: &'a str,
    pub login: &'a str,
    pub id: &'a str,
    pub archive: bool,
    pub published_at: &'a str,
    pub length: u32,
}

pub fn learn<'a>(app: &AppHandle, vods: impl IntoIterator<Item = Seen<'a>>) {
    let s = super::settings(app);
    if !s.enabled || !s.watch_time {
        return;
    }
    let mut by_channel: Vec<(String, Vec<VodFact>)> = Vec::new();
    for v in vods.into_iter().filter(|v| v.archive && !v.id.is_empty()) {
        let Some(published_secs) = cyex_stats::keys::rfc3339_secs(v.published_at) else { continue };
        let id = Some(v.channel_id).filter(|i| !i.is_empty());
        let key = cyex_stats::keys::channel_key(id, v.login);
        let fact = VodFact { id: v.id.to_owned(), kind: "archive".into(), published_secs, length_s: f64::from(v.length) };
        match by_channel.iter_mut().find(|(k, _)| *k == key) {
            Some((_, list)) => list.push(fact),
            None => by_channel.push((key, vec![fact])),
        }
    }
    if by_channel.is_empty() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let changed = super::counting(&app, |s| s.watch_time, |store, _| {
            by_channel.iter().fold(false, |any, (k, list)| store.learn_vods(k, list) | any)
        });
        if changed == Some(true) {
            super::changed(&app);
            super::plan_flush(&app);
        }
    });
}
