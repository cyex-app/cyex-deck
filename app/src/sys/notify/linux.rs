//! The Linux side of `notify` (L7): org.freedesktop.Notifications over zbus' blocking API.
//! One shared session connection and one listener thread for every toast. Never compiled on
//! Windows; the message building and key mapping live in `mod.rs` and are tested there.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::Value;

use super::{Click, Toast, Waiting, build_spec, click_for, from_owner};

const DEST: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const APP_NAME: &str = "cyex deck";

type Handler = Box<dyn Fn(Click) + Send>;
type Pending = Arc<Mutex<Waiting<Handler>>>;

/// L140 How long a call to the notification server may take; a stuck server can't hold a
/// toast, or the platform probe, past it (as `shortcuts::available`).
const CALL_TIMEOUT: Duration = Duration::from_secs(5);

struct Bus {
    conn: Connection,
    pending: Pending,
    /// Whether the server takes buttons and clicks; V118-107 empty until it answered once.
    actions: OnceLock<bool>,
}

impl Bus {
    /// V118-107 A server that wasn't up yet (sway, Hyprland) is asked again at the next toast.
    fn actions(&self) -> bool {
        if let Some(known) = self.actions.get() {
            return *known;
        }
        let caps = self
            .conn
            .call_method(Some(DEST), PATH, Some(DEST), "GetCapabilities", &())
            .ok()
            .and_then(|m| m.body().deserialize::<Vec<String>>().ok());
        caps.is_some_and(|c| *self.actions.get_or_init(|| c.iter().any(|c| c == "actions")))
    }
}

static BUS: OnceLock<Result<Bus, String>> = OnceLock::new();

fn bus() -> Result<&'static Bus, String> {
    BUS.get_or_init(connect).as_ref().map_err(Clone::clone)
}

fn connect() -> Result<Bus, String> {
    let conn = zbus::blocking::connection::Builder::session()
        .and_then(|b| b.method_timeout(CALL_TIMEOUT).build())
        .map_err(|e| e.to_string())?;
    let pending: Pending = Arc::new(Mutex::new(Waiting::new()));
    let signals = MessageIterator::for_match_rule(
        "type='signal',interface='org.freedesktop.Notifications'",
        &conn,
        None,
    )
    .map_err(|e| e.to_string())?;
    let map = pending.clone();
    let conn2 = conn.clone();
    std::thread::Builder::new()
        .name("notify-signals".into())
        .spawn(move || listen(signals, &map, &conn2))
        .map_err(|e| e.to_string())?;
    Ok(Bus { conn, pending, actions: OnceLock::new() })
}

/// L8 The unique bus name that owns a well-known one now.
pub(crate) fn name_owner(conn: &Connection, name: &str) -> Option<String> {
    conn.call_method(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        Some("org.freedesktop.DBus"),
        "GetNameOwner",
        &name,
    )
    .ok()
    .and_then(|m| m.body().deserialize::<String>().ok())
}

/// Runs for the life of the app: a click calls its toast's handler once; a close forgets it.
/// L8 Only the notification server's own signals count (looked up again if it restarted).
fn listen(signals: MessageIterator, pending: &Pending, conn: &Connection) {
    let mut owner = name_owner(conn, DEST);
    for msg in signals {
        let Ok(msg) = msg else { continue };
        let header = msg.header();
        let sender = header.sender().map(|s| s.as_str().to_owned());
        if !from_owner(sender.as_deref(), owner.as_deref()) {
            owner = name_owner(conn, DEST);
            if !from_owner(sender.as_deref(), owner.as_deref()) {
                continue;
            }
        }
        let Some(member) = header.member().map(|m| m.as_str().to_owned()) else { continue };
        let body = msg.body();
        match member.as_str() {
            "ActionInvoked" => {
                let Ok((id, key)) = body.deserialize::<(u32, String)>() else { continue };
                let Some(click) = click_for(&key) else { continue };
                let ready = pending.lock().ok().and_then(|mut p| p.clicked(id, click));
                if let Some((handler, click)) = ready {
                    handler(click);
                }
            }
            "NotificationClosed" => {
                let Ok((id, _reason)) = body.deserialize::<(u32, u32)>() else { continue };
                if let Ok(mut p) = pending.lock() {
                    p.closed(id);
                }
            }
            _ => {}
        }
    }
}

/// V117-21 The notification daemon's name when one can take a toast: the process that owns
/// the bus name (its `comm`, e.g. "mako"), or "on demand" when the bus can start one. None on
/// a bare compositor. One or two bus calls, each bounded by `CALL_TIMEOUT`.
pub(crate) fn daemon_name() -> Option<String> {
    let conn = &bus().ok()?.conn;
    let owner = name_owner(conn, DEST);
    if let Some(owner) = owner {
        let pid = conn
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "GetConnectionUnixProcessID",
                &owner.as_str(),
            )
            .ok()
            .and_then(|m| m.body().deserialize::<u32>().ok());
        let comm = pid
            .and_then(|p| std::fs::read_to_string(format!("/proc/{p}/comm")).ok())
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        return Some(comm.unwrap_or_else(|| "running".into()));
    }
    // Mako, dunst and others are often started by the bus on the first call.
    let activatable = conn
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "ListActivatableNames",
            &(),
        )
        .ok()
        .and_then(|m| m.body().deserialize::<Vec<String>>().ok())
        .is_some_and(|names| names.iter().any(|n| n == DEST));
    activatable.then(|| "starts on demand".into())
}

pub fn buttons_supported() -> bool {
    bus().is_ok_and(Bus::actions)
}

pub fn show(toast: &Toast<'_>, on_click: impl Fn(Click) + Send + 'static) -> Result<(), String> {
    let bus = bus()?;
    let spec = build_spec(toast, bus.actions());
    let actions: Vec<&str> = spec.actions.iter().map(String::as_str).collect();
    let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
    // L71 The installed desktop file (`app.cyex.deck.desktop`) gives the server our name and
    // icon; without one the server guesses from the process (the binary's name).
    hints.insert("desktop-entry", Value::from(cyex_core::app::ID));
    if let Some(path) = &spec.image_path {
        hints.insert("image-path", Value::from(path.as_str()));
    }
    // L140 No lock over the call (a stuck server held every click): a click that beats the
    // insert waits in `Waiting`.
    let reply = bus
        .conn
        .call_method(
            Some(DEST),
            PATH,
            Some(DEST),
            "Notify",
            &(APP_NAME, 0u32, spec.icon.as_str(), spec.summary.as_str(), spec.body.as_str(), actions, hints, -1i32),
        )
        .map_err(|e| e.to_string())?;
    let id: u32 = reply.body().deserialize().map_err(|e| e.to_string())?;
    let ready = bus.pending.lock().map_err(|e| e.to_string())?.added(id, Box::new(on_click));
    if let Some((handler, click)) = ready {
        handler(click);
    }
    Ok(())
}
