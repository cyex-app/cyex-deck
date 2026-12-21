//! The Linux side of `shortcuts` (L43): org.freedesktop.portal.GlobalShortcuts over zbus'
//! blocking API. One worker thread owns the session (a new one per changed set); one listener
//! thread reads the portal's signals: request answers, presses, a closed session. Never
//! compiled on Windows; triggers, request paths and the unbound list live in `mod.rs`.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use super::{Binding, request_path, token, unbound};

const DEST: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const IFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
const REQUEST: &str = "org.freedesktop.portal.Request";
const SESSION: &str = "org.freedesktop.portal.Session";
const REGISTRY: &str = "org.freedesktop.host.portal.Registry";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// CreateSession answers at once; BindShortcuts may wait on the desktop's dialog.
const QUICK: Duration = Duration::from_secs(10);
const DIALOG: Duration = Duration::from_secs(120);

type Press = Arc<dyn Fn(&str) + Send + Sync>;
type Answer = (u32, HashMap<String, OwnedValue>);

pub(super) struct Job {
    pub app_id: String,
    pub bindings: Vec<Binding>,
    pub on_press: Press,
    pub done: Box<dyn FnOnce(Vec<String>) + Send>,
}

impl Job {
    fn fail(self) {
        (self.done)(self.bindings.into_iter().map(|b| b.id).collect());
    }
}

/// L52 The platform probe waits this long at most: a hung portal backend can't hold it.
const PROBE: Duration = Duration::from_secs(2);

/// The portal's `version` property; absent (no portal, or one without this interface) is no.
/// L52 Only a portal already running is asked (the call would start one otherwise, which takes
/// seconds at login), and each call gives up after `PROBE`.
pub(super) fn available() -> bool {
    let Ok(conn) = zbus::blocking::connection::Builder::session().and_then(|b| b.method_timeout(PROBE).build()) else {
        return false;
    };
    let running = conn
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "NameHasOwner",
            &DEST,
        )
        .ok()
        .and_then(|m| m.body().deserialize::<bool>().ok())
        .unwrap_or(false);
    if !running {
        return false;
    }
    conn.call_method(Some(DEST), PATH, Some(PROPERTIES), "Get", &(IFACE, "version"))
        .ok()
        .and_then(|m| m.body().deserialize::<OwnedValue>().ok())
        .and_then(|v| version(&v))
        .is_some_and(|v| v >= 1)
}

fn version(v: &Value<'_>) -> Option<u32> {
    match v {
        Value::U32(n) => Some(*n),
        Value::Value(inner) => version(inner),
        _ => None,
    }
}

static JOBS: OnceLock<Option<Sender<Job>>> = OnceLock::new();

pub(super) fn bind(job: Job) {
    let jobs = JOBS.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("shortcuts-portal".into())
            .spawn(move || work(&rx))
            .ok()
            .map(|_| tx)
    });
    match jobs {
        Some(tx) => {
            if let Err(mpsc::SendError(job)) = tx.send(job) {
                job.fail();
            }
        }
        None => job.fail(),
    }
}

fn work(jobs: &Receiver<Job>) {
    let mut portal: Option<Portal> = None;
    // The last set the desktop answered for, and what it left unbound.
    let mut last: Option<(Vec<Binding>, Vec<String>)> = None;
    while let Ok(mut job) = jobs.recv() {
        // Settings can change faster than the desktop answers; only the newest set counts.
        while let Ok(newer) = jobs.try_recv() {
            job = newer;
        }
        if portal.is_none() {
            portal = Portal::open(&job.app_id).ok();
        }
        let Some(p) = portal.as_mut() else {
            job.fail();
            continue;
        };
        // Any hotkey change lands here; an unchanged global set keeps its session (no dialog).
        if let Some((bindings, failed)) = &last
            && *bindings == job.bindings
            && p.swap_press(job.on_press.clone())
        {
            (job.done)(failed.clone());
            continue;
        }
        p.close();
        last = None;
        if job.bindings.is_empty() {
            last = Some((Vec::new(), Vec::new()));
            (job.done)(Vec::new());
            continue;
        }
        match p.start(&job.bindings, job.on_press.clone()) {
            Ok(failed) => {
                last = Some((job.bindings, failed.clone()));
                (job.done)(failed);
            }
            Err(_) => {
                p.close();
                job.fail();
            }
        }
    }
}

#[derive(Default)]
struct Shared {
    /// Request path → where its Response goes.
    waiting: Mutex<HashMap<String, Sender<Answer>>>,
    /// The live session and what its presses run.
    live: Mutex<Option<(OwnedObjectPath, Press)>>,
}

struct Portal {
    conn: Connection,
    shared: Arc<Shared>,
    sender: String,
    next: u64,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Portal {
    fn open(app_id: &str) -> Result<Portal, String> {
        let conn = Connection::session().map_err(|e| e.to_string())?;
        // Host apps name themselves before any other portal call (portal 1.19+). Older
        // portals lack it; the desktop then guesses the app from the process.
        let _ = conn.call_method(
            Some(DEST),
            PATH,
            Some(REGISTRY),
            "Register",
            &(app_id, HashMap::<&str, Value<'_>>::new()),
        );
        let sender = conn
            .unique_name()
            .map(|n| n.as_str().to_owned())
            .ok_or("no unique name")?;
        // Subscribed before the first call, so no Response can come early.
        let rule = format!("type='signal',sender='{DEST}'");
        let signals =
            MessageIterator::for_match_rule(rule.as_str(), &conn, None).map_err(|e| e.to_string())?;
        let shared = Arc::new(Shared::default());
        let mine = shared.clone();
        std::thread::Builder::new()
            .name("shortcuts-signals".into())
            .spawn(move || listen(signals, &mine))
            .map_err(|e| e.to_string())?;
        Ok(Portal {
            conn,
            shared,
            sender,
            next: 0,
        })
    }

    /// Hands presses of the live session to `press`; false when no session is live.
    fn swap_press(&self, press: Press) -> bool {
        match lock(&self.shared.live).as_mut() {
            Some((_, p)) => {
                *p = press;
                true
            }
            None => false,
        }
    }

    fn close(&self) {
        let old = lock(&self.shared.live).take();
        if let Some((session, _)) = old {
            let _ = self
                .conn
                .call_method(Some(DEST), session.as_str(), Some(SESSION), "Close", &());
        }
    }

    fn next_token(&mut self) -> String {
        self.next += 1;
        token(self.next)
    }

    /// A fresh handle token, its request path and the channel its Response will come on.
    fn expect(&mut self) -> (String, String, Receiver<Answer>) {
        let tok = self.next_token();
        let path = request_path(&self.sender, &tok);
        let (tx, rx) = mpsc::channel();
        lock(&self.shared.waiting).insert(path.clone(), tx);
        (tok, path, rx)
    }

    fn answer(
        &self,
        path: &str,
        rx: &Receiver<Answer>,
        wait: Duration,
    ) -> Result<HashMap<String, OwnedValue>, String> {
        let got = rx.recv_timeout(wait);
        lock(&self.shared.waiting).remove(path);
        match got {
            Ok((0, results)) => Ok(results),
            Ok((code, _)) => Err(format!("answered {code}")),
            Err(_) => {
                let _ = self
                    .conn
                    .call_method(Some(DEST), path, Some(REQUEST), "Close", &());
                Err("no answer".into())
            }
        }
    }

    /// CreateSession then BindShortcuts. Returns the ids the desktop left unbound.
    fn start(&mut self, bindings: &[Binding], press: Press) -> Result<Vec<String>, String> {
        let session = self.create_session()?;
        *lock(&self.shared.live) = Some((session.clone(), press));
        self.bind_shortcuts(&session, bindings)
    }

    fn create_session(&mut self) -> Result<OwnedObjectPath, String> {
        let (tok, path, rx) = self.expect();
        let session_tok = self.next_token();
        let options: HashMap<&str, Value<'_>> = HashMap::from([
            ("handle_token", Value::from(tok.as_str())),
            ("session_handle_token", Value::from(session_tok.as_str())),
        ]);
        if let Err(e) = self
            .conn
            .call_method(Some(DEST), PATH, Some(IFACE), "CreateSession", &options)
        {
            lock(&self.shared.waiting).remove(&path);
            return Err(e.to_string());
        }
        let results = self.answer(&path, &rx, QUICK)?;
        results
            .get("session_handle")
            .and_then(|v| object_path(v))
            .ok_or_else(|| "no session handle".into())
    }

    fn bind_shortcuts(
        &mut self,
        session: &OwnedObjectPath,
        bindings: &[Binding],
    ) -> Result<Vec<String>, String> {
        let (tok, path, rx) = self.expect();
        let shortcuts: Vec<(&str, HashMap<&str, Value<'_>>)> = bindings
            .iter()
            .map(|b| {
                let props = HashMap::from([
                    ("description", Value::from(b.description.as_str())),
                    ("preferred_trigger", Value::from(b.trigger.as_str())),
                ]);
                (b.id.as_str(), props)
            })
            .collect();
        let options: HashMap<&str, Value<'_>> = HashMap::from([("handle_token", Value::from(tok.as_str()))]);
        let body = (session.clone(), shortcuts, "", options);
        if let Err(e) = self
            .conn
            .call_method(Some(DEST), PATH, Some(IFACE), "BindShortcuts", &body)
        {
            lock(&self.shared.waiting).remove(&path);
            return Err(e.to_string());
        }
        let results = self.answer(&path, &rx, DIALOG)?;
        let bound = results
            .get("shortcuts")
            .map(|v| bound_shortcuts(v))
            .unwrap_or_default();
        Ok(unbound(bindings, &bound))
    }
}

/// `session_handle` is a string in the spec; some portals send an object path.
fn object_path(v: &Value<'_>) -> Option<OwnedObjectPath> {
    match v {
        Value::Str(s) => OwnedObjectPath::try_from(s.as_str()).ok(),
        Value::ObjectPath(p) => Some(OwnedObjectPath::from(p.clone())),
        Value::Value(inner) => object_path(inner),
        _ => None,
    }
}

/// The answer's `a(sa{sv})` as (id, trigger_description).
fn bound_shortcuts(v: &Value<'_>) -> Vec<(String, Option<String>)> {
    let Value::Array(list) = v else {
        return match v {
            Value::Value(inner) => bound_shortcuts(inner),
            _ => Vec::new(),
        };
    };
    list.inner()
        .iter()
        .filter_map(|item| {
            let Value::Structure(s) = item else { return None };
            let [Value::Str(id), Value::Dict(props)] = s.fields() else {
                return None;
            };
            let keys = props.iter().find_map(|(k, v)| match k {
                Value::Str(k) if k.as_str() == "trigger_description" => Some(text(v)),
                _ => None,
            });
            Some((id.as_str().to_owned(), keys.flatten()))
        })
        .collect()
}

fn text(v: &Value<'_>) -> Option<String> {
    match v {
        Value::Str(s) => Some(s.as_str().to_owned()),
        Value::Value(inner) => text(inner),
        _ => None,
    }
}

/// Runs for the life of the connection.
fn listen(signals: MessageIterator, shared: &Shared) {
    for msg in signals {
        let Ok(msg) = msg else { continue };
        let header = msg.header();
        let (Some(iface), Some(member), Some(path)) = (header.interface(), header.member(), header.path())
        else {
            continue;
        };
        match (iface.as_str(), member.as_str()) {
            (REQUEST, "Response") => {
                let Ok(answer) = msg.body().deserialize::<Answer>() else {
                    continue;
                };
                let tx = lock(&shared.waiting).remove(path.as_str());
                if let Some(tx) = tx {
                    let _ = tx.send(answer);
                }
            }
            (IFACE, "Activated") => {
                type Activated = (OwnedObjectPath, String, u64, HashMap<String, OwnedValue>);
                let Ok((session, id, _, _)) = msg.body().deserialize::<Activated>() else {
                    continue;
                };
                let press = lock(&shared.live)
                    .as_ref()
                    .filter(|(s, _)| *s == session)
                    .map(|(_, p)| p.clone());
                if let Some(press) = press {
                    press(&id);
                }
            }
            (SESSION, "Closed") => {
                let mut live = lock(&shared.live);
                if live.as_ref().is_some_and(|(s, _)| s.as_str() == path.as_str()) {
                    *live = None;
                }
            }
            _ => {}
        }
    }
}
