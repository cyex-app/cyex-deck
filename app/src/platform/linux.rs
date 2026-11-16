//! L33 L34 L43 The D-Bus questions behind `Platform`. Never compiled on Windows.
//! L52 Asked in two parts: tray and toast buttons first, the portal after (`platform::probes`).

use zbus::blocking::Connection;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// Runs first on the probe thread: a tray exists when something owns the watcher name (GNOME
/// has none without an extension), toasts take buttons when the server lists "actions".
pub(super) fn basic() -> (bool, bool) {
    (tray_watcher(), crate::sys::notify::buttons_supported())
}

/// Then: Wayland hotkeys need the GlobalShortcuts portal (`sys::shortcuts::available`, which
/// asks only a portal that is already running, with a short timeout).
pub(super) fn portal() -> bool {
    crate::sys::shortcuts::available()
}

fn tray_watcher() -> bool {
    let Ok(conn) = Connection::session() else { return false };
    conn.call_method(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        Some("org.freedesktop.DBus"),
        "NameHasOwner",
        &WATCHER,
    )
    .ok()
    .and_then(|m| m.body().deserialize::<bool>().ok())
    .unwrap_or(false)
}
