//! Windows pop-ups for live alerts (2.2), whispers, Twitch's bell (1.26) and mentions
//! (V104-01). A click brings the main window up and tells it what to open. Toasts are
//! silent; the app plays its own sound when that's on (V1051-01). Windows only shows local
//! pictures, so avatars are cached in the local app data folder.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::sys::notify::{self, Click, Toast};
use crate::windows::{self, MAIN};

const OPEN_EVENT: &str = "notify:open";
const AVATAR_MAX: usize = 512 * 1024;

/// What a click opens in the main window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase", tag = "kind")]
#[ts(export, rename = "NotifyOpen")]
pub enum Open {
    Channel {
        login: String,
    },
    Whisper {
        login: String,
    },
    /// V104-02 A global mention: that channel's `#channel` window (V102-05), read
    /// anonymously.
    Room {
        login: String,
    },
    /// Twitch's bell: the window decides between a channel, an in-app Twitch page and
    /// the browser.
    Link {
        url: String,
    },
    /// V108-C37 A drop came in: the miner's page.
    Drops,
    /// V108-C37 A settings page.
    Settings {
        page: String,
    },
    /// V108-C39 A live alert's "Go to tab": that channel's tab (a new one if it was closed since).
    Tab {
        login: String,
    },
    /// V108-C39 A live alert's "Open tab": adds the channel's tab and stays where you are.
    Background {
        login: String,
    },
    /// V115-ST12 The Stats view, on a page (`milestones`).
    Stats {
        page: Option<String>,
    },
}

impl Open {
    /// Whether doing this brings the main window forward. Opening a tab in the background doesn't.
    pub fn raises(&self) -> bool {
        !matches!(self, Open::Background { .. })
    }
}

pub struct Pop {
    pub title: String,
    pub text: String,
    /// Picture URL, shown round.
    pub avatar: Option<String>,
    pub open: Open,
    /// V108-C39 One button under the text: its label and what it opens.
    pub action: Option<(String, Open)>,
}

/// V108-C39 The live alert's tab button: "Go to tab" when the channel has one, else "Open tab".
pub fn tab_action(login: &str, has_tab: bool) -> (String, Open) {
    let login = login.to_owned();
    if has_tab {
        ("Go to tab".into(), Open::Tab { login })
    } else {
        ("Open tab".into(), Open::Background { login })
    }
}

/// Shows a toast. Pictures are fetched first, so this returns before it shows. Streamer
/// mode (U4) can keep them off the screen.
pub fn show(app: &AppHandle, pop: Pop) {
    if crate::streamer::hides(app, |s| s.no_notifications) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let avatar = match &pop.avatar {
            Some(url) => cached_avatar(&app, url).await,
            None => None,
        };
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let click_app = app.clone();
            let open = pop.open.clone();
            let action = pop.action.clone();
            let toast = Toast {
                title: &pop.title,
                body: &pop.text,
                image: avatar.as_deref(),
                button: pop.action.as_ref().map(|(label, _)| label.as_str()),
            };
            let on_click = move |click| {
                // The body gives no button; a button press opens the action's target.
                let what = match (click, &action) {
                    (Click::Button, Some((_, o))) => o.clone(),
                    _ => open.clone(),
                };
                if what.raises() {
                    windows::show_main(&click_app);
                }
                let _ = click_app.emit_to(MAIN, OPEN_EVENT, what);
            };
            // V117-21 Linux without a notification daemon (bare Hyprland or sway): the same
            // words as an in-app card instead of nothing.
            #[cfg(target_os = "linux")]
            if !notify::deliver(&toast, on_click) {
                in_app(&app, &pop);
            }
            #[cfg(not(target_os = "linux"))]
            if let Err(e) = notify::show(&toast, on_click) {
                eprintln!("toasts: {e}");
            }
        })
        .await;
    });
}

/// V117-21 The pop-up as a card in the app's corner. A live alert already drew its own card
/// (the one with a tab button) when that kind is on, so it isn't drawn twice.
#[cfg(target_os = "linux")]
fn in_app(app: &AppHandle, pop: &Pop) {
    use cyex_settings::Partition;
    use cyex_settings::schema::Notifications;
    if pop.action.is_some() {
        let n: Notifications = app.state::<crate::settings::Settings>().read(Partition::Notifications);
        if n.cards.live {
            return;
        }
    }
    crate::cards::show(
        app,
        crate::cards::Card {
            kind: crate::cards::Kind::Notice,
            title: pop.title.clone(),
            text: pop.text.clone(),
            image: pop.avatar.clone(),
            open: pop.open.clone(),
        },
    );
}

/// V106-35 Whether the main window's taskbar button is flashing.
static FLASHING: AtomicBool = AtomicBool::new(false);

/// (stop, now flashing). Any cyex window counts (Q7).
fn on_focus(flashing: bool) -> (bool, bool) {
    (flashing, false)
}

/// V106-35 Flashes the taskbar button until any cyex window comes to the front.
pub fn flash(app: &AppHandle) {
    if app_in_front(app) {
        return;
    }
    let Some(w) = app.get_webview_window(MAIN) else {
        return;
    };
    if FLASHING.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return;
    }
    crate::sys::flash::start(&w);
}

/// V106-35 A cyex window came to the front: stops the flash.
pub fn focused(app: &AppHandle) {
    let (stop, _) = on_focus(FLASHING.swap(false, Ordering::SeqCst));
    if !stop {
        return;
    }
    if let Some(w) = app.get_webview_window(MAIN) {
        crate::sys::flash::stop(&w);
    }
}

/// Whether the user is looking at the app right now.
pub fn app_in_front(app: &AppHandle) -> bool {
    app.webview_windows()
        .values()
        .any(|w| w.is_focused().unwrap_or(false))
}

/// V108-F56i Most avatar files kept in the toast cache.
const AVATARS_KEPT: usize = 200;

/// A name that stays the same across runs (the std hasher's doesn't).
fn avatar_name(url: &str) -> String {
    let sum = Sha256::digest(url.as_bytes());
    let hex: String = sum[..8].iter().map(|b| format!("{b:02x}")).collect();
    let ext = if url.ends_with(".jpg") || url.ends_with(".jpeg") { "jpg" } else { "png" };
    format!("{hex}.{ext}")
}

/// Drops all but the newest `keep` files (and stray `.part` ones) in `dir`.
fn prune_avatars(dir: &Path, keep: usize) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = read
        .filter_map(Result::ok)
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    for (_, p) in files.into_iter().skip(keep) {
        let _ = std::fs::remove_file(p);
    }
}

async fn cached_avatar(app: &AppHandle, url: &str) -> Option<PathBuf> {
    static PRUNED: std::sync::Once = std::sync::Once::new();
    let dir = crate::paths::local(app).ok()?.join("toast-avatars");
    PRUNED.call_once(|| prune_avatars(&dir, AVATARS_KEPT));
    let path = dir.join(avatar_name(url));
    // A half-written or empty file counts as missing.
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 0) {
        return Some(path);
    }
    let http = app.state::<crate::auth::Auth>().http.clone();
    let bytes = http.get_bytes(url, AVATAR_MAX).await.ok()?;
    if bytes.is_empty() {
        return None;
    }
    std::fs::create_dir_all(&dir).ok()?;
    cyex_settings::write_atomic(&path, &bytes).ok()?;
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tab_button_follows_the_tab() {
        let (label, open) = tab_action("a", true);
        assert_eq!((label.as_str(), open.clone()), ("Go to tab", Open::Tab { login: "a".into() }));
        assert!(open.raises());
        let (label, open) = tab_action("a", false);
        assert_eq!(label, "Open tab");
        assert!(!open.raises());
    }

    #[test]
    fn avatar_names_are_stable_and_keep_the_extension() {
        assert_eq!(avatar_name("https://x/a.png"), avatar_name("https://x/a.png"));
        assert_ne!(avatar_name("https://x/a.png"), avatar_name("https://x/b.png"));
        assert_eq!(avatar_name("https://x/a.png").len(), 16 + 4);
        assert!(avatar_name("https://x/a.jpeg").ends_with(".jpg"));
    }

    #[test]
    fn the_avatar_folder_keeps_the_newest() {
        let dir = std::env::temp_dir().join(format!("cyex-avatars-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..5 {
            let f = std::fs::File::create(dir.join(format!("{i}.png"))).unwrap();
            f.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000 + i)).unwrap();
        }
        prune_avatars(&dir, 2);
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["3.png", "4.png"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn focus_stops_a_flash_once() {
        assert_eq!(on_focus(true), (true, false));
        assert_eq!(on_focus(false), (false, false));
    }
}
