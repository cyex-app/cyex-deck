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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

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
