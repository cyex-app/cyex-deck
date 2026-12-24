//! Pop-out panels (1.51): any panel opens in its own frameless window, addressed by a
//! route like `streammanager` or `chat/12345`. One window per route.

use std::collections::HashMap;
use std::sync::Mutex;

use cyex_settings::Partition;
use cyex_settings::schema::Windows;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl};

use super::geometry;
use crate::icons;
use crate::settings::Settings;

const CHANGED_EVENT: &str = "panels:changed";
const DEFAULT_SIZE: (f64, f64) = (480.0, 640.0);
pub(super) const MIN_SIZE: (f64, f64) = (320.0, 240.0);

/// Window label → route, for the panels open right now.
#[derive(Default)]
pub struct PanelRegistry(Mutex<HashMap<String, String>>, Opening);

/// V118-S4 Pop-outs being made right now, and whether they were asked to close meanwhile. A close
/// in the middle of it left an invisible, empty window behind, and the next open showed that.
#[derive(Default)]
struct Opening(Mutex<HashMap<String, bool>>);

impl Opening {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, bool>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// False when it is being made already; a close asked for before is off then.
    fn begin(&self, label: &str) -> bool {
        self.lock().insert(label.to_owned(), false).is_none()
    }

    /// True when `label` is being made: it closes once it is there.
    fn close_later(&self, label: &str) -> bool {
        self.lock().get_mut(label).map(|c| *c = true).is_some()
    }

    /// It is there, or couldn't be made. True when it has to close.
    fn end(&self, label: &str) -> bool {
        self.lock().remove(label).unwrap_or(false)
    }
}

impl PanelRegistry {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn insert(&self, label: &str, route: &str) {
        self.lock().insert(label.to_owned(), route.to_owned());
    }
}

pub fn label_for(route: &str) -> String {
    let safe: String = route
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("panel-{safe}")
}

/// V103-22 Pop-outs that can show a channel's regular chat: a tab, a tile's chat, a
/// `#channel` chat.
pub fn shows_chats(route: &str) -> bool {
    matches!(route.split('/').next(), Some("tab" | "chat" | "room"))
}

/// V103-08 Settings stay in the main window: a `settings` pop-out saved in a layout, or
/// asked for by anything else, doesn't open.
pub fn pops_out(route: &str) -> bool {
    route != "settings"
}

pub fn route_of(app: &AppHandle, label: &str) -> Option<String> {
    app.state::<PanelRegistry>().lock().get(label).cloned()
}

/// Open panels as (route, window). Cards (usercards, role lists) aren't panels for layouts.
pub fn open_panels(app: &AppHandle) -> Vec<(String, tauri::WebviewWindow)> {
    let routes: Vec<(String, String)> = app
        .state::<PanelRegistry>()
        .lock()
        .iter()
        .filter(|(_, route)| !super::usercard::is_card(route))
        .map(|(label, route)| (label.clone(), route.clone()))
        .collect();
    routes
        .into_iter()
        .filter_map(|(label, route)| app.get_webview_window(&label).map(|w| (route, w)))
        .collect()
}

/// Every open panel as (route, label), usercards and overlays too.
pub fn open_panels_all(app: &AppHandle) -> Vec<(String, String)> {
    app.state::<PanelRegistry>()
        .lock()
        .iter()
        .map(|(label, route)| (route.clone(), label.clone()))
        .collect()
}

/// Routes of the open pop-outs, cards left out.
pub fn routes(app: &AppHandle) -> Vec<String> {
    let mut routes: Vec<String> = app
        .state::<PanelRegistry>()
        .lock()
        .values()
        .filter(|r| !super::usercard::is_card(r))
        .cloned()
        .collect();
    routes.sort();
    routes
}

/// Tells every window which panels are popped out, so the main window can show a
/// popped-out tab as such and take it back when its window closes (3.14).
fn notify(app: &AppHandle) {
    let _ = app.emit(CHANGED_EVENT, routes(app));
}

pub fn forget(app: &AppHandle, label: &str) {
    let removed = app.state::<PanelRegistry>().lock().remove(label);
    if removed.is_some_and(|r| !super::usercard::is_card(&r)) {
        notify(app);
    }
}

/// 3.14 Closing a pop-out docks its panel back.
pub fn close(app: &AppHandle, route: &str) -> tauri::Result<()> {
    let label = label_for(route);
    if app.state::<PanelRegistry>().1.close_later(&label) {
        return Ok(());
    }
    match app.get_webview_window(&label) {
        Some(w) => w.close(),
        None => Ok(()),
    }
}

/// Opens the panel, or focuses it if it's already open. Restores its last position
/// and pinned state. L80 Created where it can share the main window's web process (Linux).
pub fn open_panel(app: &AppHandle, route: &str, title: &str, size: Option<(f64, f64)>) -> tauri::Result<()> {
    let (route, title) = (route.to_owned(), title.to_owned());
    crate::sys::webview::for_shared_process(app, move |app| open_panel_here(app, &route, &title, size))
}

/// Test copies running beside the user's app (mocks builds with `CYEX_MULTI`) never take the focus:
/// the test shows the window itself.
fn quiet() -> bool {
    #[cfg(feature = "mocks")]
    return std::env::var_os("CYEX_MULTI").is_some();
    #[cfg(not(feature = "mocks"))]
    false
}

fn open_panel_here(app: &AppHandle, route: &str, title: &str, size: Option<(f64, f64)>) -> tauri::Result<()> {
    if !pops_out(route) {
        return Ok(());
    }
    let label = label_for(route);
    if !app.state::<PanelRegistry>().1.begin(&label) {
        return Ok(());
    }
    let made = make_panel(app, route, title, size);
    if app.state::<PanelRegistry>().1.end(&label)
        && let Some(w) = app.get_webview_window(&label)
    {
        return w.close();
    }
    made
}

fn make_panel(app: &AppHandle, route: &str, title: &str, size: Option<(f64, f64)>) -> tauri::Result<()> {
    let label = label_for(route);
    if let Some(existing) = app.get_webview_window(&label) {
        existing.unminimize()?;
        existing.show()?;
        return existing.set_focus();
    }

    let settings = app.state::<Settings>();
    let key = super::usercard::settings_key(route);
    let saved = settings
        .read::<Windows>(Partition::Windows)
        .panels
        .remove(key)
        .unwrap_or_default();
    let (width, height) = size.unwrap_or(DEFAULT_SIZE);
    let url = WebviewUrl::App(format!("index.html#/panel/{route}").into());
    let overlay = super::overlay::is_overlay(route);
    if shows_chats(route) {
        crate::chat::shown::loading(app, &label);
    }
    let builder = super::builder(app, &label, url)
        .title(title)
        .inner_size(width, height)
        .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
        .always_on_top(saved.pinned && !super::usercard::is_popup(route));
    let builder = if overlay {
        super::overlay::style(builder)
    } else {
        builder
    };
    let (builder, placed) = geometry::on_builder(app, builder, saved.geometry.as_ref(), MIN_SIZE, (width, height));
    let window = builder.build().inspect_err(|_| crate::chat::shown::gone(app, &label))?;
    crate::sys::webview::on_steps(&window, super::paint::steps::page);
    geometry::settle(&window, placed)?;
    // V110-U63 Nothing saved: a cascade off the main window, not centered over its edge. The
    // chat-ish pop-ups below open next to the pointer instead.
    let at_pointer = route.starts_with("room/") || route.starts_with("roles/") || route.starts_with("thread/");
    if saved.geometry.is_none() && !overlay && !at_pointer && !super::usercard::is_popup(route) {
        let open = open_panels(app).len();
        geometry::cascade_from_main(app, &window, open)?;
    }
    super::apply_corners(app, &window, Some(route));
    app.state::<PanelRegistry>()
        .lock()
        .insert(label, route.to_owned());
    notify(app);
    if overlay {
        super::overlay::sync_tray(app);
    }

    if !saved.geometry.is_some_and(|g| g.maximized) && (route.starts_with("room/") || route.starts_with("roles/") || route.starts_with("thread/"))
        && let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor())
        && let Some(at) = super::usercard::near_cursor(app, f64::from(size.width) / scale, f64::from(size.height) / scale)
    {
        // V102-03 A `#channel` chat opens next to where it was clicked, like a usercard,
        // not on top of the last one. V108-C27 The roles list too, V109-C01 a thread.
        window.set_position(at)?;
    }
    icons::apply(&window.as_ref().window());
    crate::sys::frame::attach(&window);
    if !quiet() {
        window.show()?;
        window.set_focus()?;
    }

    // Titles are kept so saved layouts can reopen panels.
    let patch = json!({ "panels": { key: { "title": title } } });
    let _ = settings.patch(app, Partition::Windows, &patch, false);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Opening, label_for, pops_out, shows_chats};

    /// V118-S4 Closed while it opens, opened twice at once.
    #[test]
    fn a_close_waits_for_the_window() {
        let o = Opening::default();
        assert!(!o.close_later("a"), "nothing opens: closed the usual way");
        assert!(o.begin("a"));
        assert!(!o.close_later("b"));
        assert!(o.close_later("a"));
        assert!(!o.begin("a"), "opened again meanwhile: one window");
        assert!(!o.end("a"), "and it stays");
        assert!(o.begin("a"));
        assert!(o.close_later("a"));
        assert!(o.end("a"));
        assert!(!o.close_later("a"));
    }

    #[test]
    fn labels_only_use_safe_characters() {
        assert_eq!(label_for("settings"), "panel-settings");
        assert_eq!(label_for("chat/12345"), "panel-chat_12345");
        assert_eq!(label_for("a b:c"), "panel-a_b_c");
    }

    #[test]
    fn settings_never_pop_out() {
        assert!(!pops_out("settings"));
        assert!(pops_out("streammanager"));
        assert!(pops_out("modview/xqc"));
        // V107-R29 One mod view panel in its own window.
        assert!(pops_out("modpanel/xqc/mass"));
        assert_eq!(label_for("modpanel/xqc/mass"), "panel-modpanel_xqc_mass");
    }

    #[test]
    fn tabs_and_chats_show_regular_chats() {
        assert!(shows_chats("tab/a1") && shows_chats("chat/t1") && shows_chats("room/xqc"));
        assert!(!shows_chats("modview/xqc") && !shows_chats("streammanager") && !shows_chats("overlay/t1"));
        assert!(!shows_chats("usercard/xqc/x") && !shows_chats("chats"));
        // V107-R29 A mod view's own chat, not the channel's regular one (V103-22).
        assert!(!shows_chats("modpanel/xqc/chat"));
    }
}
