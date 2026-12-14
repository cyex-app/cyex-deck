//! V114-41 `/settheme <dark|light|system|name>`: switches the app's theme from chat. A name is
//! a built-in or a theme of your own (case-insensitive). `system` takes the OS's dark or light
//! once (the app has no live "follow the system" mode). V116-05 While a Mono theme is in use,
//! `dark`, `light` and `system` stay in that pair (Mono dark and Mono light).

use cyex_core::color::Theme;
use cyex_settings::Partition;
use cyex_settings::schema::{Appearance, builtin_themes, mono_counterpart};
use tauri::{AppHandle, Manager};

use crate::settings::Settings;

/// What the command picks.
#[derive(Debug, PartialEq, Eq)]
pub enum Pick {
    Plain(Theme),
    /// A built-in or custom theme by id, with its base.
    Id(String, Theme),
}

/// Every name the command takes, in the picker's order: Mono dark, Mono light, cyex dark,
/// cyex light, system, the other built-ins, then your own.
pub fn names(a: &Appearance) -> Vec<String> {
    let (mono, rest): (Vec<_>, Vec<_>) = builtin_themes()
        .iter()
        .partition(|t| mono_counterpart(&t.id, false).is_some());
    let mut out: Vec<String> = mono.iter().map(|t| t.name.clone()).collect();
    out.extend(["cyex dark", "cyex light", "system"].map(String::from));
    out.extend(rest.iter().map(|t| t.name.clone()));
    out.extend(a.themes.iter().map(|t| t.name.clone()));
    out
}

/// `dark` or `light` in the pair that's in use: a Mono theme asks for the other Mono theme.
fn stay_in_pair(a: &Appearance, light: bool) -> Option<Pick> {
    let id = mono_counterpart(&a.theme_id, light)?;
    Some(Pick::Id(id.to_owned(), if light { Theme::Light } else { Theme::Dark }))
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
    if same("dark") {
        return Ok(stay_in_pair(a, false).unwrap_or(Pick::Plain(Theme::Dark)));
    }
    if same("light") {
        return Ok(stay_in_pair(a, true).unwrap_or(Pick::Plain(Theme::Light)));
    }
    if same("cyex dark") {
        return Ok(Pick::Plain(Theme::Dark));
    }
    if same("cyex light") {
        return Ok(Pick::Plain(Theme::Light));
    }
    if same("system") {
        return match os_dark {
            Some(dark) => Ok(stay_in_pair(a, !dark).unwrap_or(Pick::Plain(if dark { Theme::Dark } else { Theme::Light }))),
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

    fn plain() -> Appearance {
        Appearance { theme_id: String::new(), ..Appearance::default() }
    }

    #[test]
    fn plain_and_system() {
        let a = plain();
        assert_eq!(resolve(&a, " Dark ", None), Ok(Pick::Plain(Theme::Dark)));
        assert_eq!(resolve(&a, "LIGHT", None), Ok(Pick::Plain(Theme::Light)));
        assert_eq!(resolve(&a, "cyex dark", None), Ok(Pick::Plain(Theme::Dark)));
        assert_eq!(resolve(&a, "system", Some(false)), Ok(Pick::Plain(Theme::Light)));
        assert_eq!(resolve(&a, "system", Some(true)), Ok(Pick::Plain(Theme::Dark)));
        assert!(resolve(&a, "system", None).is_err());
        assert!(resolve(&a, "", None).is_err());
    }

    /// V116-05 From a Mono theme, dark, light and system stay in the Mono pair; the cyex names
    /// always mean the cyex themes.
    #[test]
    fn dark_and_light_pair_up() {
        let mono = |id: &str| Appearance { theme_id: id.into(), ..Appearance::default() };
        let (md, ml) = (Pick::Id("monodark".into(), Theme::Dark), Pick::Id("monolight".into(), Theme::Light));
        assert_eq!(resolve(&mono("monodark"), "light", None), Ok(ml));
        assert_eq!(resolve(&mono("monolight"), "dark", None), Ok(md));
        assert_eq!(resolve(&mono("monodark"), "system", Some(false)), Ok(Pick::Id("monolight".into(), Theme::Light)));
        assert_eq!(resolve(&mono("monolight"), "system", Some(true)), Ok(Pick::Id("monodark".into(), Theme::Dark)));
        assert_eq!(resolve(&mono("monodark"), "cyex light", None), Ok(Pick::Plain(Theme::Light)));
        assert_eq!(resolve(&mono("midnight"), "light", None), Ok(Pick::Plain(Theme::Light)));
        assert_eq!(resolve(&plain(), "dark", None), Ok(Pick::Plain(Theme::Dark)));
    }

    #[test]
    fn names_follow_the_pickers_order() {
        let mut a = plain();
        a.themes.push(mine("abc", "My Theme", Theme::Light));
        let n = names(&a);
        assert_eq!(
            n[..6],
            ["Mono dark", "Mono light", "cyex dark", "cyex light", "system", "Midnight"].map(String::from)
        );
        assert_eq!(n.last().unwrap(), "My Theme");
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
