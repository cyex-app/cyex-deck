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

/// L72 Calls `f` each time something takes the tray watcher name (GNOME's tray host starts
/// late at login and comes back after an unlock), until `f` says it's done. One thread,
/// asleep on the bus in between.
pub(super) fn on_watcher(mut f: impl FnMut() -> bool + Send + 'static) {
    let spawned = std::thread::Builder::new().name("tray-watcher".into()).spawn(move || {
        let Ok(conn) = Connection::session() else { return };
        let rule = format!(
            "type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0='{WATCHER}'"
        );
        let Ok(signals) = zbus::blocking::MessageIterator::for_match_rule(rule.as_str(), &conn, None) else { return };
        // It may have come between the probe and the subscription.
        if tray_watcher() && f() {
            return;
        }
        for msg in signals {
            let Ok(msg) = msg else { continue };
            let Ok((name, _old, new)) = msg.body().deserialize::<(String, String, String)>() else { continue };
            if super::watcher_appeared(&name, &new) && f() {
                return;
            }
        }
    });
    if let Err(e) = spawned {
        eprintln!("tray: watcher thread: {e}");
    }
}
