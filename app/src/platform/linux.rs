//! L33 L34 The two D-Bus questions behind `Platform`. Never compiled on Windows.

use zbus::blocking::Connection;

use super::Probes;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// Runs on the probe thread: a tray exists when something owns the watcher name (GNOME has
/// none without an extension), and toasts take buttons when the server lists "actions".
pub(super) fn probe() -> Probes {
    Probes { tray: tray_watcher(), toast_buttons: crate::sys::notify::buttons_supported() }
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
