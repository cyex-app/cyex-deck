//! V116-10 Discord activity (from V108-N26): while a live stream plays, your Discord profile can
//! say you watch Twitch, or which channel, with a "Get cyex deck" button. Off by default
//! (Settings → General). Nothing is shared in streamer mode, while paused from the tray, for a
//! VOD or clip, or with a build that has no Discord app ID (`DISCORD_CLIENT_ID`, read by
//! build.rs). The only I/O is the local Discord pipe or socket (`transport`), on its own
//! thread (`worker`); nothing goes over the network. Not to be confused with `crate::discord`,
//! the go-live webhook (V114-38).
//!
//! Who decides what: the main window says what plays (`set_on_air`), the rest is read here
//! (settings, streamer mode, the pause), and `decide::decide` gives nothing, generic or channel.

mod activity;
mod decide;
mod frame;
mod plan;
mod status;
mod transport;
mod worker;

use std::sync::Mutex;
use std::sync::mpsc::{self, Sender};

use cyex_settings::Partition;
use cyex_settings::schema::{DiscordActivity, General};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

pub use decide::OnAir;
use decide::{Inputs, Shown, decide};
pub use status::DiscordStatus;
use worker::Msg;

use crate::settings::Settings;

/// The Discord application's ID, from the build (public, like the Twitch client IDs; kept out of
/// the code). Without it the feature is greyed out in Settings and never connects.
const CLIENT_ID: Option<&str> = match option_env!("DISCORD_CLIENT_ID") {
    Some(s) if !s.is_empty() => Some(s),
    _ => None,
};

/// Whether this build can talk to Discord at all.
pub fn available() -> bool {
    CLIENT_ID.is_some()
}

struct State {
    on_air: Option<OnAir>,
    /// Paused from the tray: until resumed, sharing is turned off, or the app restarts (not saved).
    paused: bool,
    /// What the worker was last told, so the same thing isn't sent twice.
    told: Option<Option<Shown>>,
    probing: bool,
    worker: Option<Sender<Msg>>,
}

static STATE: Mutex<State> = Mutex::new(State {
    on_air: None,
    paused: false,
    told: None,
    probing: false,
    worker: None,
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn tell(st: &mut State, m: Msg) {
    let Some(id) = CLIENT_ID else { return };
    if st.worker.is_none() {
        if matches!(m, Msg::Show(None) | Msg::Probe(false)) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("discord-activity".into())
            .spawn(move || worker::run(&rx, id, &transport::System));
        if spawned.is_err() {
            return;
        }
        st.worker = Some(tx);
    }
    if let Some(tx) = st.worker.as_ref() {
        let _ = tx.send(m);
    }
}

fn setting(app: &AppHandle) -> DiscordActivity {
    app.try_state::<Settings>()
        .map(|s| s.read_arc::<General>(Partition::General).discord.clone())
        .unwrap_or_default()
}

/// Works the decision out again and tells the worker what changed. Called when what plays,
/// a setting, streamer mode or the pause changes.
pub fn refresh(app: &AppHandle) {
    let setting = setting(app);
    // Unknown streamer mode (before it starts) counts as on: nothing is shared.
    let streamer = crate::streamer::active_or_unknown(app);
    let (share, paused) = {
        let mut st = state();
        if !setting.share {
            st.paused = false;
        }
        let shown = decide(&Inputs {
            setting: &setting,
            streamer,
            paused: st.paused,
            on_air: st.on_air.as_ref(),
        });
        let probe = setting.share && available();
        if st.probing != probe {
            st.probing = probe;
            tell(&mut st, Msg::Probe(probe));
        }
        if st.told.as_ref() != Some(&shown) {
            st.told = Some(shown.clone());
            tell(&mut st, Msg::Show(shown));
        }
        (setting.share, st.paused)
    };
    crate::tray::set_discord(app, share && available(), paused);
}

/// What plays in the main window now (`None`: nothing, or a view that isn't a tab).
pub fn set_on_air(app: &AppHandle, on_air: Option<OnAir>) {
    state().on_air = on_air;
    refresh(app);
}

/// The tray's Pause / Resume.
pub fn set_paused(app: &AppHandle, paused: bool) {
    state().paused = paused;
    refresh(app);
}

pub fn toggle_paused(app: &AppHandle) {
    let paused = state().paused;
    set_paused(app, !paused);
}

/// What Settings shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiscordActivityState {
    /// This build has a Discord app ID.
    pub available: bool,
    pub link: DiscordStatus,
    pub paused: bool,
}

pub fn snapshot() -> DiscordActivityState {
    DiscordActivityState {
        available: available(),
        link: status::get(),
        paused: state().paused,
    }
}
