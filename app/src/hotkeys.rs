//! S2 Global hotkeys: bindings in the hotkeys partition whose action starts with
//! `global.`, registered with Windows so they work while another app is in front. In-app
//! hotkeys stay in the UI (`ui/src/lib/hotkeys.svelte.ts`). L43 On Wayland the desktop's
//! GlobalShortcuts portal binds them instead (`sys::shortcuts`); X11 keeps the plugin.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use cyex_settings::Partition;
use cyex_settings::schema::Hotkeys;
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::settings::Settings;
use crate::sys::shortcuts;

/// Combos Windows wouldn't give us (another app holds them), for Settings → Hotkeys.
const FAILED_EVENT: &str = "hotkeys:failed";

#[derive(Default)]
pub struct Bound {
    /// Shortcut id → action.
    actions: Mutex<HashMap<u32, String>>,
    failed: Mutex<Vec<String>>,
}

pub fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let action = app
                .state::<Bound>()
                .actions
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get(&shortcut.id())
                .cloned();
            if let Some(action) = action {
                run(app, &action);
            }
        })
        .build()
}

pub fn init(app: &AppHandle) {
    app.manage(Bound::default());
    apply(app);
}

/// Registers the global bindings again after Settings → Hotkeys changed.
pub fn apply(app: &AppHandle) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let hotkeys: Hotkeys = app.state::<Settings>().read(Partition::Hotkeys);
    if shortcuts::wanted() {
        apply_portal(app, &hotkeys);
        return;
    }
    let mut bound = HashMap::new();
    let mut failed = Vec::new();
    for (action, combo) in &hotkeys.bindings {
        if !action.starts_with("global.") || combo.is_empty() {
            continue;
        }
        match parse(combo) {
            Some(s) if gs.register(s).is_ok() => {
                bound.insert(s.id(), action.clone());
            }
            _ => failed.push(combo.clone()),
        }
    }
    let state = app.state::<Bound>();
    *state.actions.lock().unwrap_or_else(|p| p.into_inner()) = bound;
    report(app, failed);
}

fn report(app: &AppHandle, failed: Vec<String>) {
    let state = app.state::<Bound>();
    *state.failed.lock().unwrap_or_else(|p| p.into_inner()) = failed.clone();
    let _ = app.emit(FAILED_EVENT, failed);
}

/// L43 Hands the global bindings to the portal. The desktop may ask the user first, so the
/// failed list goes out when it answered; presses run on the main thread, like the plugin's.
fn apply_portal(app: &AppHandle, hotkeys: &Hotkeys) {
    app.state::<Bound>().actions.lock().unwrap_or_else(|p| p.into_inner()).clear();
    let mut wanted = Vec::new();
    let mut combos = HashMap::new();
    let mut failed = Vec::new();
    for (action, combo) in &hotkeys.bindings {
        if !action.starts_with("global.") || combo.is_empty() {
            continue;
        }
        match shortcuts::trigger(combo) {
            Some(trigger) => {
                combos.insert(action.clone(), combo.clone());
                wanted.push(shortcuts::Binding { id: action.clone(), description: description(action).to_owned(), trigger });
            }
            None => failed.push(combo.clone()),
        }
    }
    let press = app.clone();
    let done = app.clone();
    shortcuts::bind(
        &app.config().identifier,
        wanted,
        move |action| {
            let app = press.clone();
            let action = action.to_owned();
            let _ = press.run_on_main_thread(move || run(&app, &action));
        },
        move |unbound| {
            failed.extend(unbound.iter().filter_map(|id| combos.get(id).cloned()));
            report(&done, failed);
        },
    );
}

/// What the desktop shows next to the key (same words as Settings → Hotkeys).
fn description(action: &str) -> &'static str {
    match action {
        "global.show" => "Show or hide cyex deck",
        "global.streamer" => "Streamer mode on or off",
        "global.clickThrough" => "Overlay click-through on or off",
        _ => "cyex deck",
    }
}

/// Combos that couldn't be registered last time.
pub fn failed(app: &AppHandle) -> Vec<String> {
    app.state::<Bound>()
        .failed
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

/// `Ctrl+Shift+K` (the UI's names) into a shortcut. `Win` is the Windows key.
fn parse(combo: &str) -> Option<Shortcut> {
    let parts: Vec<&str> = combo
        .split('+')
        .map(|p| if p == "Win" { "Super" } else { p })
        .collect();
    // A lone key (or Shift plus one) would swallow typing everywhere.
    let (_, mods) = parts.split_last()?;
    if !mods.iter().any(|m| matches!(*m, "Ctrl" | "Alt" | "Super")) {
        return None;
    }
    parts.join("+").parse().ok()
}

/// V113-16 Set while Settings → Hotkeys listens for a combo: pressing a global combo there picks
/// it instead of running it (the OS still sees it as bound).
static PAUSED: AtomicBool = AtomicBool::new(false);

pub fn pause(on: bool) {
    PAUSED.store(on, Ordering::Relaxed);
}

fn paused() -> bool {
    PAUSED.load(Ordering::Relaxed)
}

fn run(app: &AppHandle, action: &str) {
    if paused() {
        return;
    }
    match action {
        "global.show" => crate::windows::toggle_main(app),
        "global.streamer" => crate::streamer::toggle(app),
        "global.clickThrough" => crate::windows::overlay::toggle_click_through(app),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v113_16_pause_holds_until_lifted() {
        pause(true);
        assert!(paused());
        pause(false);
        assert!(!paused());
    }

    #[test]
    fn parses_ui_combos() {
        assert!(parse("Ctrl+Shift+K").is_some());
        assert!(parse("Ctrl+Alt+F5").is_some());
        assert!(parse("Win+Shift+O").is_some());
        assert_eq!(parse("Ctrl+K"), parse("Ctrl+KeyK"));
        assert!(parse("K").is_none());
        assert!(parse("Shift+K").is_none());
        assert!(parse("Ctrl+Nope").is_none());
    }

    #[test]
    fn l43_every_global_action_has_words() {
        for a in ["global.show", "global.streamer", "global.clickThrough"] {
            assert_ne!(description(a), "cyex deck", "{a}");
        }
    }
}
