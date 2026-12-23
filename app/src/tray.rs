//! Tray icon (U2): left click shows the app. The menu has Show, streamer mode (U4),
//! overlay click-through (U7, only while an overlay is open), Pause / Resume Discord activity
//! (V116-10, only while sharing is on) and Quit.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Theme, Wry};

use crate::{icons, windows};

/// The menu entries that follow the app's state.
struct Items {
    streamer: CheckMenuItem<Wry>,
    click_through: CheckMenuItem<Wry>,
    menu: Menu<Wry>,
    /// V116-10 In the menu only while Discord activity is on; the label says Pause or Resume.
    discord: MenuItem<Wry>,
    discord_shown: Mutex<bool>,
}

/// V116-10 Where the Discord row goes: after overlay click-through.
const DISCORD_AT: usize = 4;
const PAUSE: &str = "Pause Discord activity";
const RESUME: &str = "Resume Discord activity";

static UP: AtomicBool = AtomicBool::new(false);

/// L34 Whether the icon is really in the notification area. "Minimize/close to tray" only
/// hides the window while it is; otherwise it's a plain minimize or close.
pub fn is_up() -> bool {
    UP.load(Ordering::Relaxed)
}

/// L34 Without a tray watcher (GNOME) no icon is made. On Linux a failed icon isn't fatal
/// either; the app just has no tray that run. Windows as before. L72 V119-03 Linux: a tray that
/// comes later (GNOME's tray host after login or an unlock) still gets the icon, and one that
/// goes away counts as gone.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    // L136 Without the tray library building the icon aborts the app (libappindicator-sys).
    if !crate::sys::indicator::loads() {
        eprintln!("tray: no appindicator library, so no tray icon");
        return Ok(());
    }
    let there = crate::platform::tray_possible();
    let built = if there { build(app) } else { Ok(()) };
    UP.store(there && built.is_ok(), Ordering::Relaxed);
    #[cfg(not(windows))]
    {
        BUILT.store(is_up(), Ordering::Relaxed);
        crate::platform::watch_tray(app, there, changed);
    }
    if cfg!(windows) { built } else { Ok(()) }
}

/// V119-03 The icon exists. Once made it stays: the tray library registers it with the next host.
#[cfg(not(windows))]
static BUILT: AtomicBool = AtomicBool::new(false);

/// V119-03 The tray came (the icon is made if there is none yet) or went. Main thread. Returns
/// whether the icon is up.
#[cfg(not(windows))]
fn changed(app: &AppHandle, there: bool) -> bool {
    let up = there && (BUILT.load(Ordering::Relaxed) || build(app).is_ok());
    if up {
        BUILT.store(true, Ordering::Relaxed);
    }
    UP.store(up, Ordering::Relaxed);
    up
}

fn build(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show cyex deck", true, None::<&str>)?;
    let streamer = CheckMenuItem::with_id(app, "streamer", "Streamer mode", true, false, None::<&str>)?;
    let click_through = CheckMenuItem::with_id(
        app,
        "click-through",
        "Overlay click-through",
        false,
        false,
        None::<&str>,
    )?;
    let discord = MenuItem::with_id(app, "discord", PAUSE, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let (line1, line2) = (
        PredefinedMenuItem::separator(app)?,
        PredefinedMenuItem::separator(app)?,
    );
    let menu = Menu::with_items(app, &[&show, &line1, &streamer, &click_through, &line2, &quit])?;
    app.manage(Items {
        streamer,
        click_through,
        menu: menu.clone(),
        discord,
        discord_shown: Mutex::new(false),
    });
    set_streamer(app, crate::streamer::state(app).active);
    crate::discord_activity::refresh(app);
    let theme = app
        .get_webview_window(windows::MAIN)
        .and_then(|w| w.theme().ok())
        .unwrap_or(Theme::Dark);
    #[cfg(not(windows))]
    let theme = panel_theme(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref(), theme);

    TrayIconBuilder::with_id("main")
        .icon(icons::for_theme(theme))
        .tooltip(cyex_core::app::NAME)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => windows::show_main(app),
            "streamer" => crate::streamer::toggle(app),
            "click-through" => windows::overlay::toggle_click_through(app),
            "discord" => crate::discord_activity::toggle_paused(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                windows::show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn set_streamer(app: &AppHandle, on: bool) {
    if let Some(items) = app.try_state::<Items>() {
        let _ = items.streamer.set_checked(on);
    }
}

pub fn set_overlays(app: &AppHandle, open: bool, click_through: bool) {
    if let Some(items) = app.try_state::<Items>() {
        let _ = items.click_through.set_enabled(open);
        let _ = items.click_through.set_checked(click_through);
    }
}

/// V116-10 Shows the Discord row while sharing is on, worded for the pause state.
pub fn set_discord(app: &AppHandle, visible: bool, paused: bool) {
    let Some(items) = app.try_state::<Items>() else { return };
    let mut shown = items.discord_shown.lock().unwrap_or_else(|p| p.into_inner());
    if visible != *shown {
        let done = if visible { items.menu.insert(&items.discord, DISCORD_AT) } else { items.menu.remove(&items.discord) };
        if done.is_ok() {
            *shown = visible;
        }
    }
    let _ = items.discord.set_text(if paused { RESUME } else { PAUSE });
}

/// L75 The panel the icon sits on. GNOME's top bar is dark in light mode too (and GTK reports
/// a light theme there whatever the color scheme), so GNOME gets the light bars; other
/// desktops follow the window's theme as Windows follows the taskbar's.
#[cfg(any(not(windows), test))]
fn panel_theme(desktop: Option<&str>, window: Theme) -> Theme {
    let gnome = desktop.is_some_and(|d| d.split(':').any(|p| p.eq_ignore_ascii_case("GNOME")));
    if gnome { Theme::Dark } else { window }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l75_gnome_panels_are_dark() {
        assert_eq!(panel_theme(Some("ubuntu:GNOME"), Theme::Light), Theme::Dark);
        assert_eq!(panel_theme(Some("GNOME"), Theme::Light), Theme::Dark);
        assert_eq!(panel_theme(Some("KDE"), Theme::Light), Theme::Light);
        assert_eq!(panel_theme(None, Theme::Light), Theme::Light);
        assert_eq!(panel_theme(Some("XFCE"), Theme::Dark), Theme::Dark);
    }
}
