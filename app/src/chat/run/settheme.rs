//! V114-41 `/settheme <dark|light|system|name>`: switches the app's theme from chat. A name is
//! a built-in or a theme of your own (case-insensitive). `system` takes the OS's dark or light
//! once (the app has no live "follow the system" mode).

use cyex_core::color::Theme;
use cyex_settings::Partition;
use cyex_settings::schema::{Appearance, builtin_themes};
use tauri::{AppHandle, Manager};

use crate::settings::Settings;

/// What the command picks.
#[derive(Debug, PartialEq, Eq)]
pub enum Pick {
    Plain(Theme),
    /// A built-in or custom theme by id, with its base.
    Id(String, Theme),
}

/// Every name the command takes: plain ones, built-ins, then your own.
pub fn names(a: &Appearance) -> Vec<String> {
    let mut out: Vec<String> = ["cyex dark", "cyex light", "system"].map(String::from).into();
    out.extend(builtin_themes().iter().map(|t| t.name.clone()));
    out.extend(a.themes.iter().map(|t| t.name.clone()));
    out
}

/// `os_dark` is what the OS asks for now, when known.
pub fn resolve(a: &Appearance, arg: &str, os_dark: Option<bool>) -> Result<Pick, String> {
    let want = arg.trim().trim_matches(['"', '“', '”']).trim();
    if want.is_empty() {
        return Err("Usage: /settheme dark, light, system or a theme’s name".into());
    }
    let same = |n: &str| n.eq_ignore_ascii_case(want);
    // Your own themes win over a built-in with the same name, like the theme list does.
    if let Some(t) = a.themes.iter().find(|t| same(&t.name)) {
        return Ok(Pick::Id(t.id.clone(), t.base));
    }
    if same("dark") || same("cyex dark") {
        return Ok(Pick::Plain(Theme::Dark));
    }
    if same("light") || same("cyex light") {
        return Ok(Pick::Plain(Theme::Light));
    }
    if same("system") {
        return match os_dark {
            Some(false) => Ok(Pick::Plain(Theme::Light)),
            Some(true) => Ok(Pick::Plain(Theme::Dark)),
            None => Err("Couldn’t read the system theme.".into()),
        };
    }
    if let Some(t) = builtin_themes().iter().find(|t| same(&t.name) || same(&t.id)) {
        return Ok(Pick::Id(t.id.clone(), t.base));
    }
    Err(format!("No theme called {want}. Try: {}.", names(a).join(", ")))
}

/// Switches the theme; returns its name for the line.
pub fn run(app: &AppHandle, arg: &str) -> Result<String, String> {
    let settings = app.state::<Settings>();
    let current: Appearance = settings.read(Partition::Appearance);
    let os_dark = app
        .webview_windows()
        .values()
        .next()
        .and_then(|w| w.theme().ok())
        .map(|t| t == tauri::Theme::Dark);
    let pick = resolve(&current, arg, os_dark)?;
    let said = match &pick {
        Pick::Plain(Theme::Dark) => "cyex dark".to_owned(),
        Pick::Plain(Theme::Light) => "cyex light".to_owned(),
        Pick::Id(id, _) => current
            .themes
            .iter()
            .find(|t| &t.id == id)
            .map(|t| t.name.clone())
            .or_else(|| builtin_themes().iter().find(|t| &t.id == id).map(|t| t.name.clone()))
            .unwrap_or_default(),
    };
    settings.update::<Appearance>(app, Partition::Appearance, |a| {
        match pick {
            Pick::Plain(base) => {
                a.theme = base;
                a.theme_id.clear();
            }
            Pick::Id(id, base) => {
                a.theme = base;
                a.theme_id = id;
            }
        }
        true
    })?;
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyex_settings::schema::CustomTheme;

    fn mine(id: &str, name: &str, base: Theme) -> CustomTheme {
        CustomTheme { id: id.into(), name: name.into(), base, ..serde_json::from_str("{}").unwrap() }
    }

    #[test]
    fn plain_and_system() {
        let a = Appearance::default();
        assert_eq!(resolve(&a, " Dark ", None), Ok(Pick::Plain(Theme::Dark)));
        assert_eq!(resolve(&a, "LIGHT", None), Ok(Pick::Plain(Theme::Light)));
        assert_eq!(resolve(&a, "cyex dark", None), Ok(Pick::Plain(Theme::Dark)));
        assert_eq!(resolve(&a, "system", Some(false)), Ok(Pick::Plain(Theme::Light)));
        assert_eq!(resolve(&a, "system", Some(true)), Ok(Pick::Plain(Theme::Dark)));
        assert!(resolve(&a, "system", None).is_err());
        assert!(resolve(&a, "", None).is_err());
    }

    #[test]
    fn built_in_and_own_names() {
        let mut a = Appearance::default();
        assert_eq!(resolve(&a, "midnight", None), Ok(Pick::Id("midnight".into(), Theme::Dark)));
        a.themes.push(mine("abc", "My Theme", Theme::Light));
        assert_eq!(resolve(&a, "\"my theme\"", None), Ok(Pick::Id("abc".into(), Theme::Light)));
        assert!(resolve(&a, "nope", None).unwrap_err().contains("My Theme"));
        assert!(names(&a).contains(&"Ember".to_owned()));
    }
}
