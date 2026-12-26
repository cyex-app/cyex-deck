//! L33 L34 L43 The D-Bus questions behind `Platform`. Never compiled on Windows.
//! L52 Asked in two parts: tray and toast buttons first, the portal after (`platform::probes`).

use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::Value;

use super::tray_host::{Act, TrayHost};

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

/// How long the bus or a tray watcher may take to answer.
const ANSWER: Duration = Duration::from_secs(5);

fn session() -> zbus::Result<Connection> {
    zbus::blocking::connection::Builder::session()?.method_timeout(ANSWER).build()
}

fn tray_watcher() -> bool {
    session().ok().and_then(|conn| watcher_owned(&conn)).unwrap_or(false)
}

/// `None`: the bus didn't answer.
fn watcher_owned(conn: &Connection) -> Option<bool> {
    conn.call_method(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        Some("org.freedesktop.DBus"),
        "NameHasOwner",
        &WATCHER,
    )
    .ok()
    .and_then(|m| m.body().deserialize::<bool>().ok())
}

/// The same, asked again for a few seconds: one missed answer isn't a missing tray, a bus that
/// never answers is.
fn watcher_there(conn: &Connection) -> bool {
    for _ in 0..5 {
        if let Some(owned) = watcher_owned(conn) {
            return owned;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    false
}

/// V119-03 Whether the watcher says something shows its icons; `None` without an answer.
fn has_host(conn: &Connection) -> Option<bool> {
    let m = conn
        .call_method(
            Some(WATCHER),
            "/StatusNotifierWatcher",
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(WATCHER, "IsStatusNotifierHostRegistered"),
        )
        .ok()?;
    let body = m.body();
    body.deserialize::<Value<'_>>().ok()?.downcast_ref::<bool>().ok()
}

/// The signals after which the tray may have come or gone: the watcher's name changing hands
/// (GNOME's tray host starts late at login and comes back after an unlock, L72), and hosts
/// coming and going under a watcher that stays (KDE, V119-03).
const SIGNALS: [&str; 3] = ["NameOwnerChanged", "StatusNotifierHostRegistered", "StatusNotifierHostUnregistered"];

fn subscribe(conn: &Connection) -> zbus::Result<()> {
    for member in SIGNALS {
        let rule = if member == "NameOwnerChanged" {
            format!("type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='{member}',arg0='{WATCHER}'")
        } else {
            format!("type='signal',interface='{WATCHER}',member='{member}'")
        };
        conn.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "AddMatch", &rule.as_str())?;
    }
    Ok(())
}

/// L72 V119-03 Follows the tray until the app ends: `act` hears each change. `window` says
/// whether the session is locked or asleep and whether the main window is hidden; asked only
/// while the tray is away. Two threads, both asleep in between: one waits on the bus.
pub(super) fn follow_tray(there: bool, window: impl Fn() -> (bool, bool) + Send + 'static, act: impl Fn(Act) + Send + 'static) {
    let spawned = std::thread::Builder::new().name("tray-host".into()).spawn(move || {
        let Ok(conn) = session() else { return };
        let signals = MessageIterator::from(&conn);
        if let Err(e) = subscribe(&conn) {
            eprintln!("tray: can't follow it: {e}");
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let listener = std::thread::Builder::new().name("tray-signals".into()).spawn(move || {
            for msg in signals.flatten() {
                let ours = msg.header().member().is_some_and(|m| SIGNALS.contains(&m.as_str()));
                if ours && tx.send(()).is_err() {
                    return;
                }
            }
        });
        if let Err(e) = listener {
            eprintln!("tray: signal thread: {e}");
            return;
        }
        let mut tray = TrayHost::new(there);
        // Asked once here: it may have changed between the start's question and the signals.
        loop {
            let owned = watcher_there(&conn);
            let host = if owned { has_host(&conn) } else { None };
            if let Some(a) = tray.answer(owned, host, Instant::now()) {
                act(a);
            }
            // Until the next signal; while the tray is away, also until the window's turn.
            loop {
                let heard = match tray.wait(Instant::now()) {
                    Some(left) => rx.recv_timeout(left),
                    None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                match heard {
                    Ok(()) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {
                        let (away, hidden) = window();
                        if let Some(a) = tray.look(away, hidden, Instant::now()) {
                            act(a);
                        }
                    }
                }
            }
        }
    });
    if let Err(e) = spawned {
        eprintln!("tray: watcher thread: {e}");
    }
}
