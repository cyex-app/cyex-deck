//! L43 Global hotkeys through the desktop on Wayland: the XDG GlobalShortcuts portal
//! (org.freedesktop.portal.GlobalShortcuts, version 1; KDE Plasma 6, GNOME 48+, Hyprland).
//! Windows and X11 keep `tauri-plugin-global-shortcut` (`hotkeys`); there this module only
//! says no. The trigger strings and request paths are built here and tested on Windows;
//! the D-Bus glue is in `linux.rs`.

#[cfg(not(windows))]
mod linux;

/// One shortcut for the portal: our action id, what the desktop shows, the key we'd like.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub id: String,
    pub description: String,
    /// In the portal's syntax (`CTRL+SHIFT+k`), from `trigger`.
    pub trigger: String,
}

/// Whether global hotkeys go through the portal in this session: Linux on Wayland. Reads the
/// session variables only, so it never waits.
pub fn wanted() -> bool {
    #[cfg(windows)]
    {
        false
    }
    #[cfg(not(windows))]
    {
        let var = |k: &str| std::env::var(k).ok();
        crate::sys::workarea::wayland(
            var("WAYLAND_DISPLAY").as_deref(),
            var("XDG_SESSION_TYPE").as_deref(),
            var("GDK_BACKEND").as_deref(),
        )
    }
}

/// Whether the desktop has the portal (asks the session bus; Linux's platform probe only).
#[cfg_attr(windows, allow(dead_code))]
pub fn available() -> bool {
    #[cfg(windows)]
    {
        false
    }
    #[cfg(not(windows))]
    {
        linux::available()
    }
}

/// Replaces the bound set. `on_press(id)` runs on the listener thread for each press; `done`
/// gets the ids the desktop didn't bind, once it answered (the user may be asked first). A
/// set replaced before its turn is dropped without `done`. `app_id` names us to the portal.
pub fn bind(
    app_id: &str,
    mut bindings: Vec<Binding>,
    on_press: impl Fn(&str) + Send + Sync + 'static,
    done: impl FnOnce(Vec<String>) + Send + 'static,
) {
    // Same set, same order, so an unchanged set is seen as unchanged.
    bindings.sort_by(|a, b| a.id.cmp(&b.id));
    #[cfg(windows)]
    {
        let _ = (app_id, on_press);
        done(bindings.into_iter().map(|b| b.id).collect());
    }
    #[cfg(not(windows))]
    {
        linux::bind(linux::Job {
            app_id: app_id.to_owned(),
            bindings,
            on_press: std::sync::Arc::new(on_press),
            done: Box::new(done),
        });
    }
}

/// `Ctrl+Shift+K` (the UI's names) in the XDG shortcuts syntax: `CTRL+SHIFT+k`, modifiers
/// CTRL, ALT, SHIFT, LOGO and an xkb keysym name. Same rule as the plugin path: a key needs
/// Ctrl, Alt or Win, or it would swallow typing everywhere.
pub fn trigger(combo: &str) -> Option<String> {
    let parts: Vec<&str> = combo.split('+').collect();
    let (key, mods) = parts.split_last()?;
    if !mods
        .iter()
        .any(|m| matches!(*m, "Ctrl" | "Alt" | "Win" | "Super"))
    {
        return None;
    }
    let mut out = String::new();
    for m in mods {
        out.push_str(match *m {
            "Ctrl" => "CTRL",
            "Alt" => "ALT",
            "Shift" => "SHIFT",
            "Win" | "Super" => "LOGO",
            _ => return None,
        });
        out.push('+');
    }
    out.push_str(&keysym(key)?);
    Some(out)
}

/// The UI's key name (`K`, `5`, `F5`, `ArrowUp`, `=`) as an xkb keysym name.
fn keysym(key: &str) -> Option<String> {
    let key = key
        .strip_prefix("Key")
        .or_else(|| key.strip_prefix("Digit"))
        .filter(|k| k.len() == 1)
        .unwrap_or(key);
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphanumeric() {
            return Some(c.to_ascii_lowercase().to_string());
        }
        let name = match c {
            '=' => "equal",
            '-' => "minus",
            ',' => "comma",
            '.' => "period",
            '/' => "slash",
            ';' => "semicolon",
            '\'' => "apostrophe",
            '[' => "bracketleft",
            ']' => "bracketright",
            '\\' => "backslash",
            '`' => "grave",
            _ => return None,
        };
        return Some(name.to_owned());
    }
    if let Some(n) = key.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
        return (1..=24).contains(&n).then(|| format!("F{n}"));
    }
    let name = match key {
        "Space" => "space",
        "Enter" => "Return",
        "Escape" => "Escape",
        "Tab" => "Tab",
        "Backspace" => "BackSpace",
        "Delete" => "Delete",
        "Insert" => "Insert",
        "Home" => "Home",
        "End" => "End",
        "PageUp" => "Page_Up",
        "PageDown" => "Page_Down",
        "ArrowUp" => "Up",
        "ArrowDown" => "Down",
        "ArrowLeft" => "Left",
        "ArrowRight" => "Right",
        "Pause" => "Pause",
        "PrintScreen" => "Print",
        "ScrollLock" => "Scroll_Lock",
        _ => return None,
    };
    Some(name.to_owned())
}

/// Where the portal puts the Request for `token`: our unique name without the `:` and with
/// `.` as `_`. Known before the call, so its Response can't be missed.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn request_path(unique_name: &str, token: &str) -> String {
    let sender = unique_name.trim_start_matches(':').replace('.', "_");
    format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
}

/// A handle or session token: unique for this connection, object-path safe.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn token(n: u64) -> String {
    format!("cyex_deck_{n}")
}

/// The ids of `wanted` the desktop didn't bind. `bound` is the answer's list of
/// (id, trigger_description); a shortcut listed with an empty description has no key.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn unbound(wanted: &[Binding], bound: &[(String, Option<String>)]) -> Vec<String> {
    wanted
        .iter()
        .filter(|w| {
            !bound
                .iter()
                .any(|(id, keys)| *id == w.id && keys.as_deref().is_none_or(|k| !k.trim().is_empty()))
        })
        .map(|w| w.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(id: &str) -> Binding {
        Binding {
            id: id.into(),
            description: String::new(),
            trigger: String::new(),
        }
    }

    #[test]
    fn l43_triggers_in_portal_syntax() {
        assert_eq!(trigger("Ctrl+Shift+K").as_deref(), Some("CTRL+SHIFT+k"));
        assert_eq!(trigger("Ctrl+KeyK").as_deref(), Some("CTRL+k"));
        assert_eq!(trigger("Ctrl+Alt+F5").as_deref(), Some("CTRL+ALT+F5"));
        assert_eq!(trigger("Win+Shift+O").as_deref(), Some("LOGO+SHIFT+o"));
        assert_eq!(trigger("Alt+1").as_deref(), Some("ALT+1"));
        assert_eq!(trigger("Ctrl+Digit1").as_deref(), Some("CTRL+1"));
        assert_eq!(trigger("Ctrl+=").as_deref(), Some("CTRL+equal"));
        assert_eq!(trigger("Ctrl+-").as_deref(), Some("CTRL+minus"));
        assert_eq!(trigger("Ctrl+Space").as_deref(), Some("CTRL+space"));
        assert_eq!(trigger("Alt+ArrowDown").as_deref(), Some("ALT+Down"));
        assert_eq!(trigger("Ctrl+PageUp").as_deref(), Some("CTRL+Page_Up"));
        assert_eq!(trigger("Ctrl+Enter").as_deref(), Some("CTRL+Return"));
    }

    #[test]
    fn l43_triggers_refuse_what_the_plugin_refuses() {
        assert_eq!(trigger("K"), None);
        assert_eq!(trigger("Shift+K"), None);
        assert_eq!(trigger("Ctrl+Nope"), None);
        assert_eq!(trigger("Ctrl+F25"), None);
        assert_eq!(trigger("Ctrl+F0"), None);
        assert_eq!(trigger("Hyper+Ctrl+K"), None);
        assert_eq!(trigger(""), None);
        assert_eq!(trigger("Ctrl+"), None);
    }

    #[test]
    fn l43_request_path_from_unique_name() {
        assert_eq!(
            request_path(":1.42", "cyex_deck_3"),
            "/org/freedesktop/portal/desktop/request/1_42/cyex_deck_3"
        );
        assert_eq!(token(7), "cyex_deck_7");
    }

    #[test]
    fn l43_unbound_ids() {
        let wanted = [b("global.show"), b("global.streamer"), b("global.clickThrough")];
        let bound = [
            ("global.show".to_owned(), Some("Ctrl+Shift+K".to_owned())),
            ("global.streamer".to_owned(), Some(String::new())),
        ];
        assert_eq!(
            unbound(&wanted, &bound),
            ["global.streamer", "global.clickThrough"]
        );
        // No description given: listed counts as bound.
        assert!(unbound(&[b("global.show")], &[("global.show".into(), None)]).is_empty());
        assert!(unbound(&[], &[]).is_empty());
    }

    #[test]
    fn l43_windows_never_uses_the_portal() {
        #[cfg(windows)]
        {
            assert!(!wanted());
            assert!(!available());
            let got = std::sync::Arc::new(std::sync::Mutex::new(None));
            let mine = got.clone();
            bind(
                "app.cyex.deck",
                vec![b("global.show")],
                |_| {},
                move |f| *mine.lock().unwrap() = Some(f),
            );
            assert_eq!(got.lock().unwrap().clone(), Some(vec!["global.show".to_owned()]));
        }
    }
}
