//! L1 One desktop toast: title, text, a round picture, one button, and what a click does.
//! `toasts` decides what to show and when; this is only the OS call (WinRT on Windows,
//! org.freedesktop.Notifications on Linux, L7).

use std::path::Path;

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

/// What to put on the screen. `body` and `image` may be empty or missing.
pub struct Toast<'a> {
    pub title: &'a str,
    pub body: &'a str,
    /// A local picture file, shown round.
    pub image: Option<&'a Path>,
    /// The label of the one button under the text.
    pub button: Option<&'a str>,
}

/// Where the user clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Body,
    Button,
}

/// Shows `toast`; `on_click` runs on the OS's thread when it's clicked. Silent.
#[cfg_attr(not(windows), allow(dead_code))] // V117-21 Linux goes through `deliver`.
pub fn show(toast: &Toast<'_>, on_click: impl Fn(Click) + Send + 'static) -> Result<(), String> {
    imp::show(toast, on_click)
}

/// L7 Whether a toast can carry a button here. Windows always; Linux asks the notification
/// server once (some servers show text only).
#[cfg_attr(windows, allow(dead_code))] // Only Linux's platform probe asks (L33).
pub fn buttons_supported() -> bool {
    #[cfg(windows)]
    {
        true
    }
    #[cfg(not(windows))]
    {
        imp::buttons_supported()
    }
}

/// L8 Whether a signal came from the owner of a well-known name (the unique name that
/// `GetNameOwner` gave). Anything else on the bus can send the same member names.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn from_owner(sender: Option<&str>, owner: Option<&str>) -> bool {
    matches!((sender, owner), (Some(s), Some(o)) if s == o)
}

#[cfg(target_os = "linux")]
pub(crate) use imp::name_owner;

/// L7 What goes over D-Bus for one toast, already in the server's terms.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Spec {
    pub icon: String,
    pub summary: String,
    pub body: String,
    /// (key, label) pairs, flattened as the spec wants.
    pub actions: Vec<String>,
    pub image_path: Option<String>,
}

/// L7 Servers may read the body as markup, so `&`, `<`, `>` are escaped.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn escape_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

/// L7 The action keys: "default" is the body, "action" the button.
#[cfg(any(target_os = "linux", test))]
pub(crate) const KEY_BODY: &str = "default";
#[cfg(any(target_os = "linux", test))]
pub(crate) const KEY_BUTTON: &str = "action";

/// L7 Builds the call's pieces. Without action support there are no actions at all.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn build_spec(toast: &Toast<'_>, actions_supported: bool) -> Spec {
    let image_path = toast.image.map(|p| p.to_string_lossy().into_owned());
    let mut actions = Vec::new();
    if actions_supported {
        actions.extend([KEY_BODY.to_owned(), String::new()]);
        if let Some(label) = toast.button {
            actions.extend([KEY_BUTTON.to_owned(), label.to_owned()]);
        }
    }
    Spec {
        icon: image_path.clone().unwrap_or_default(),
        summary: toast.title.to_owned(),
        body: escape_markup(toast.body),
        actions,
        image_path,
    }
}

/// L7 What an ActionInvoked key means; unknown keys are ignored.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn click_for(key: &str) -> Option<Click> {
    match key {
        KEY_BODY => Some(Click::Body),
        KEY_BUTTON => Some(Click::Button),
        _ => None,
    }
}

/// L140 Click handlers by toast id, and clicks that came before their toast's id was known:
/// `Notify` runs without the lock now, so a fast click can beat the insert. Keeps at most
/// `EARLY` such clicks (a server may send every app's clicks to every listener).
#[cfg(any(target_os = "linux", test))]
pub(crate) struct Waiting<H> {
    handlers: std::collections::HashMap<u32, H>,
    early: std::collections::VecDeque<(u32, Click)>,
}

#[cfg(any(target_os = "linux", test))]
const EARLY: usize = 16;

#[cfg(any(target_os = "linux", test))]
impl<H> Waiting<H> {
    pub(crate) fn new() -> Self {
        Waiting { handlers: std::collections::HashMap::new(), early: std::collections::VecDeque::new() }
    }

    /// A click on toast `id`: its handler to run, or kept until the toast is added.
    pub(crate) fn clicked(&mut self, id: u32, click: Click) -> Option<(H, Click)> {
        if let Some(h) = self.handlers.remove(&id) {
            return Some((h, click));
        }
        if self.early.len() == EARLY {
            self.early.pop_front();
        }
        self.early.push_back((id, click));
        None
    }

    /// Toast `id` closed: forgets it.
    pub(crate) fn closed(&mut self, id: u32) {
        self.handlers.remove(&id);
        self.early.retain(|(i, _)| *i != id);
    }

    /// Toast `id` is up with handler `h`: a click that already came runs it now.
    pub(crate) fn added(&mut self, id: u32, h: H) -> Option<(H, Click)> {
        match self.early.iter().position(|(i, _)| *i == id) {
            Some(at) => self.early.remove(at).map(|(_, click)| (h, click)),
            None => {
                self.handlers.insert(id, h);
                None
            }
        }
    }
}

/// V117-21 How long "no notification daemon" is believed before the bus is asked again.
#[cfg(any(target_os = "linux", test))]
const RECHECK: std::time::Duration = std::time::Duration::from_secs(30);

/// V117-21 What was last learnt about the notification daemon.
#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Debug, PartialEq, Eq)]
enum Seen {
    Unknown,
    /// Something answers on the bus (its name, for the debug report).
    Up(String),
    /// None found, or a send failed, at that moment.
    Down(std::time::Instant),
}

/// V117-21 Where one toast went.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Via {
    /// The desktop's notification daemon took it.
    System,
    /// No daemon (bare Hyprland or sway without mako or dunst): the caller draws an in-app card.
    InApp,
}

/// V117-21 The notification daemon, asked once and remembered. Down is believed for `RECHECK`,
/// so a missing daemon costs one cheap bus question every 30 s at most, not one per toast.
#[cfg(any(target_os = "linux", test))]
pub(crate) struct Watch {
    seen: std::sync::Mutex<Seen>,
}

#[cfg(any(target_os = "linux", test))]
impl Watch {
    pub(crate) const fn new() -> Self {
        Watch { seen: std::sync::Mutex::new(Seen::Unknown) }
    }

    fn get(&self) -> Seen {
        self.seen.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn set(&self, s: Seen) {
        *self.seen.lock().unwrap_or_else(|p| p.into_inner()) = s;
    }

    /// The daemon's name when it is believed up, else asks `probe` (unless it was found
    /// missing less than `RECHECK` ago). Never holds the lock over `probe`.
    pub(crate) fn daemon(&self, now: std::time::Instant, probe: impl FnOnce() -> Option<String>) -> Option<String> {
        match self.get() {
            Seen::Up(name) => Some(name),
            Seen::Down(at) if now.saturating_duration_since(at) < RECHECK => None,
            Seen::Down(_) | Seen::Unknown => match probe() {
                Some(name) => {
                    self.set(Seen::Up(name.clone()));
                    Some(name)
                }
                None => {
                    self.set(Seen::Down(now));
                    None
                }
            },
        }
    }

    /// Sends through the daemon when there is one; a missing daemon or a failed send means
    /// `InApp` (and the next toast asks again after `RECHECK`).
    pub(crate) fn deliver(
        &self,
        now: std::time::Instant,
        probe: impl FnOnce() -> Option<String>,
        send: impl FnOnce() -> Result<(), String>,
    ) -> Via {
        if self.daemon(now, probe).is_none() {
            return Via::InApp;
        }
        match send() {
            Ok(()) => Via::System,
            Err(e) => {
                eprintln!("notify: {e}");
                self.set(Seen::Down(now));
                Via::InApp
            }
        }
    }
}

#[cfg(target_os = "linux")]
static WATCH: Watch = Watch::new();

/// V117-21 Shows `toast` through the notification daemon; false when there is none (or the send
/// failed), so the caller shows its in-app card instead. Blocking bus calls: call it off the UI thread.
#[cfg(target_os = "linux")]
pub fn deliver(toast: &Toast<'_>, on_click: impl Fn(Click) + Send + 'static) -> bool {
    WATCH.deliver(std::time::Instant::now(), imp::daemon_name, || imp::show(toast, on_click)) == Via::System
}

/// V117-21 The debug report's line: "notifications: mako" or "notifications: none, in-app cards".
#[cfg(target_os = "linux")]
pub fn status_line() -> String {
    match WATCH.daemon(std::time::Instant::now(), imp::daemon_name) {
        Some(name) => format!("notifications: {name}"),
        None => "notifications: none, in-app cards".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    #[test]
    fn v117_21_a_daemon_present_sends_through_the_system() {
        let w = Watch::new();
        let sent = Cell::new(0);
        let via = w.deliver(Instant::now(), || Some("mako".into()), || {
            sent.set(sent.get() + 1);
            Ok(())
        });
        assert_eq!((via, sent.get()), (Via::System, 1));
        assert_eq!(w.get(), Seen::Up("mako".into()));
    }

    #[test]
    fn v117_21_no_daemon_means_an_in_app_card_and_no_send() {
        let w = Watch::new();
        let sent = Cell::new(0);
        let via = w.deliver(Instant::now(), || None, || {
            sent.set(1);
            Ok(())
        });
        assert_eq!((via, sent.get()), (Via::InApp, 0));
    }

    #[test]
    fn v117_21_a_send_error_falls_back_and_marks_the_daemon_down() {
        let w = Watch::new();
        let t = Instant::now();
        assert_eq!(w.deliver(t, || Some("dunst".into()), || Err("gone".into())), Via::InApp);
        assert!(matches!(w.get(), Seen::Down(_)));
        // Believed down until RECHECK: no probe, no send.
        let probed = Cell::new(false);
        let via = w.deliver(t + Duration::from_secs(5), || { probed.set(true); Some("dunst".into()) }, || Ok(()));
        assert_eq!((via, probed.get()), (Via::InApp, false));
    }

    #[test]
    fn v117_21_a_daemon_that_starts_later_is_found_after_the_recheck() {
        let w = Watch::new();
        let t = Instant::now();
        assert_eq!(w.deliver(t, || None, || Ok(())), Via::InApp);
        let later = t + RECHECK + Duration::from_secs(1);
        assert_eq!(w.deliver(later, || Some("mako".into()), || Ok(())), Via::System);
    }

    #[test]
    fn v117_21_a_known_daemon_is_not_asked_again() {
        let w = Watch::new();
        let t = Instant::now();
        w.deliver(t, || Some("mako".into()), || Ok(()));
        let probed = Cell::new(false);
        let via = w.deliver(t, || { probed.set(true); None }, || Ok(()));
        assert_eq!((via, probed.get()), (Via::System, false));
        assert_eq!(w.daemon(t, || None).as_deref(), Some("mako"));
    }

    #[test]
    fn l140_a_click_after_the_insert_runs_its_handler() {
        let mut w = Waiting::new();
        assert_eq!(w.added(7, "a"), None);
        assert_eq!(w.clicked(7, Click::Button), Some(("a", Click::Button)));
        assert_eq!(w.clicked(7, Click::Button), None);
    }

    #[test]
    fn l140_a_click_before_the_insert_is_kept_for_it() {
        let mut w = Waiting::new();
        assert_eq!(w.clicked(7, Click::Body), None);
        assert_eq!(w.added(7, "a"), Some(("a", Click::Body)));
        // Used once: the next toast with that id waits again.
        assert_eq!(w.added(7, "b"), None);
    }

    #[test]
    fn l140_a_close_forgets_and_early_clicks_stay_bounded() {
        let mut w = Waiting::new();
        w.added(1, "a");
        w.closed(1);
        assert_eq!(w.clicked(1, Click::Body), None);
        w.closed(1);
        assert_eq!(w.added(1, "b"), None);
        for id in 100..100 + EARLY as u32 + 5 {
            w.clicked(id, Click::Body);
        }
        assert_eq!(w.early.len(), EARLY);
        assert_eq!(w.added(100, "c"), None);
        assert_eq!(w.added(100 + EARLY as u32 + 4, "d"), Some(("d", Click::Body)));
    }

    #[test]
    fn markup_is_escaped() {
        assert_eq!(escape_markup("a<b>&c"), "a&lt;b&gt;&amp;c");
        assert_eq!(escape_markup("plain"), "plain");
    }

    #[test]
    fn spec_with_button_and_image() {
        let img = PathBuf::from("/tmp/a.png");
        let t = Toast { title: "T", body: "x & y", image: Some(&img), button: Some("Open") };
        let s = build_spec(&t, true);
        assert_eq!(s.actions, ["default", "", "action", "Open"]);
        assert_eq!(s.body, "x &amp; y");
        assert_eq!(s.icon, "/tmp/a.png");
        assert_eq!(s.image_path.as_deref(), Some("/tmp/a.png"));
    }

    #[test]
    fn spec_without_support_has_no_actions() {
        let t = Toast { title: "T", body: "", image: None, button: Some("Open") };
        let s = build_spec(&t, false);
        assert!(s.actions.is_empty());
        assert_eq!(s.icon, "");
        assert_eq!(s.image_path, None);
    }

    #[test]
    fn spec_without_button_keeps_body_click() {
        let t = Toast { title: "T", body: "", image: None, button: None };
        assert_eq!(build_spec(&t, true).actions, ["default", ""]);
    }

    #[test]
    fn l8_only_the_owner_counts() {
        assert!(from_owner(Some(":1.42"), Some(":1.42")));
        assert!(!from_owner(Some(":1.43"), Some(":1.42")));
        assert!(!from_owner(None, Some(":1.42")));
        assert!(!from_owner(Some(":1.42"), None));
    }

    #[test]
    fn keys_map_to_clicks() {
        assert_eq!(click_for("default"), Some(Click::Body));
        assert_eq!(click_for("action"), Some(Click::Button));
        assert_eq!(click_for("other"), None);
    }
}
