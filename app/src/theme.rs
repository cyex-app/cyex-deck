//! The theme in use (3.3, U8): plain dark or light, or a custom theme with its palette,
//! accent and wallpaper. Wallpaper files live in `wallpapers\` next to the settings and
//! are served to the page as `cyexpic://`.

use std::fs;
use std::path::{Path, PathBuf};

use cyex_core::color::{self, AccentTokens, Theme};
use cyex_core::palette::{self, Palette};
use cyex_settings::Partition;
use cyex_settings::schema::{Appearance, Corners, CustomTheme, WallpaperArea, WallpaperFit};
use serde::Serialize;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::window::Color;
use tauri::{AppHandle, Manager, UriSchemeContext, Wry};
use ts_rs::TS;

use crate::settings::Settings;

pub const SCHEME: &str = "cyexpic";
/// Bigger pictures aren't worth the memory a full-window background costs.
const MAX_WALLPAPER_BYTES: u64 = 20 * 1024 * 1024;

/// Everything a window needs to paint the theme.
#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ThemeLook {
    pub corners: Corners,
    pub glass: bool,
    pub theme: Theme,
    /// Set for built-in and custom themes; plain dark and light use `tokens.css` as is.
    pub palette: Option<Palette>,
    pub accent: AccentTokens,
    pub wallpaper: Option<WallpaperLook>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WallpaperLook {
    pub url: String,
    pub area: WallpaperArea,
    pub dim: u8,
    pub blur: u8,
    pub fit: WallpaperFit,
}

pub fn look(app: &AppHandle) -> ThemeLook {
    let a: Appearance = app.state::<Settings>().read(Partition::Appearance);
    look_of(&a)
}

fn look_of(a: &Appearance) -> ThemeLook {
    let Some(t) = a.active_theme() else {
        return ThemeLook {
            corners: a.corners,
            glass: a.glass,
            theme: a.theme,
            palette: None,
            accent: color::accent_tokens_on(&a.accent, a.theme, a.theme.builtin_backgrounds()),
            wallpaper: None,
        };
    };
    let p = palette::palette(t.base, &t.colors);
    let w = &t.wallpaper;
    let url = if w.is_link() {
        Some(w.source.clone())
    } else if w.is_file() {
        Some(picture_url(&w.source))
    } else {
        None
    };
    ThemeLook {
        corners: a.corners,
        glass: a.glass,
        theme: t.base,
        accent: palette::accent(&p, t.base, a.active_accent()),
        palette: Some(p),
        wallpaper: url.map(|url| WallpaperLook {
            url,
            area: w.area,
            dim: w.dim,
            blur: w.blur,
            fit: w.fit,
        }),
    }
}

/// The page background as a window color, so new windows don't flash before the UI paints.
pub fn background(app: &AppHandle) -> Color {
    let look = look(app);
    let bg = look
        .palette
        .as_ref()
        .and_then(|p| color::Rgb::parse(&p.bg))
        .unwrap_or(look.theme.builtin_backgrounds()[0]);
    Color(bg.r, bg.g, bg.b, 0xff)
}

/// Name colors and the accent are made readable against the custom theme's backgrounds.
pub fn on_settings(app: &AppHandle) {
    let a: Appearance = app.state::<Settings>().read(Partition::Appearance);
    for base in [Theme::Dark, Theme::Light] {
        let custom = a
            .active_theme()
            .filter(|t| t.base == base)
            .map(|t| palette::palette(t.base, &t.colors).backgrounds());
        color::set_backgrounds(base, custom);
    }
}

pub fn init(app: &AppHandle) {
    on_settings(app);
    // Pictures no theme uses any more (deleted themes, replaced wallpapers).
    let a: Appearance = app.state::<Settings>().read(Partition::Appearance);
    // V110-F82 Not when Appearance just fell back to defaults: no theme names the pictures then.
    let sweep = !app.state::<Settings>().appearance_untrusted();
    if let Some(dir) = wallpapers_dir(app).filter(|_| sweep) {
        // V109-T01 Earlier versions kept for "Go back" count as in use.
        let used: Vec<&str> = a
            .themes
            .iter()
            .flat_map(|t| std::iter::once(t).chain(t.link.history.iter().map(|c| &c.theme)))
            .map(|t| t.wallpaper.source.as_str())
            .collect();
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !used.contains(&name.as_str()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

fn wallpapers_dir(app: &AppHandle) -> Option<PathBuf> {
    crate::paths::config(app).ok().map(|d| d.join("wallpapers"))
}

/// V109-T01 Where a wallpaper file the app copied in lives (`Wallpaper::is_file` names only).
pub fn wallpaper_path(app: &AppHandle, file: &str) -> Option<PathBuf> {
    let probe = cyex_settings::schema::Wallpaper {
        source: file.to_owned(),
        ..Default::default()
    };
    probe.is_file().then(|| wallpapers_dir(app)).flatten().map(|d| d.join(file))
}

/// The page's address for a wallpaper file (L3 `scheme.rs`: the form differs per system).
fn picture_url(file: &str) -> String {
    crate::scheme::scheme_url(SCHEME, file)
}

/// Copies a picture the user picked into the wallpapers folder; returns its new name.
pub fn add_wallpaper(app: &AppHandle, path: &Path) -> Result<String, String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
        .ok_or("Pick a PNG, JPG, WebP or GIF picture.")?;
    let size = fs::metadata(path).map_err(|_| "Couldn’t read that file.")?.len();
    if size > MAX_WALLPAPER_BYTES {
        return Err("That picture is over 20 MB. Pick a smaller one.".into());
    }
    let dir = wallpapers_dir(app).ok_or("Couldn’t find the app data folder.")?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!("{}.{ext}", cyex_settings::schema::random_id());
    fs::copy(path, dir.join(&name)).map_err(|_| "Couldn’t copy that picture.")?;
    Ok(name)
}

/// V110-A7 Keeps a downloaded picture (already checked for kind and size) in the wallpapers
/// folder; returns its new name.
pub fn save_wallpaper(app: &AppHandle, bytes: &[u8], ext: &str) -> Result<String, String> {
    if bytes.len() as u64 > MAX_WALLPAPER_BYTES || !matches!(ext, "png" | "jpg" | "webp" | "gif") {
        return Err("That picture can’t be a wallpaper.".into());
    }
    let dir = wallpapers_dir(app).ok_or("Couldn’t find the app data folder.")?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!("{}.{ext}", cyex_settings::schema::random_id());
    fs::write(dir.join(&name), bytes).map_err(|_| "Couldn’t save the picture.")?;
    Ok(name)
}

/// `cyexpic://localhost/<file>`: a wallpaper file, nothing else.
pub fn handle(ctx: UriSchemeContext<'_, Wry>, request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let name = request.uri().path().trim_start_matches('/').to_owned();
    let probe = cyex_settings::schema::Wallpaper {
        source: name.clone(),
        ..Default::default()
    };
    let file = probe
        .is_file()
        .then(|| wallpapers_dir(ctx.app_handle()))
        .flatten()
        .and_then(|dir| fs::read(dir.join(&name)).ok());
    match file {
        Some(bytes) => {
            let mime = match name.rsplit('.').next() {
                Some("png") => "image/png",
                Some("webp") => "image/webp",
                Some("gif") => "image/gif",
                _ => "image/jpeg",
            };
            Response::builder()
                .header(header::CONTENT_TYPE, mime)
                .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
                .body(bytes)
                .unwrap_or_default()
        }
        None => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Vec::new())
            .unwrap_or_default(),
    }
}

/// A theme ready to add: cleaned, with a fresh id. V109-T01 A copy is never shared or tied
/// to a link (the caller links an import after this).
pub fn fresh(theme: CustomTheme) -> CustomTheme {
    let mut theme = theme.content();
    theme.id = cyex_settings::schema::random_id();
    theme.sanitize();
    theme
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyex_settings::Schema;
    use std::collections::BTreeMap;

    /// V110-G2 A wallpaper file is drawn from the picture scheme: the page's policy has to
    /// allow images from there, or a picked file never shows (L3: both forms, `scheme.rs`).
    #[test]
    fn v110_g2_the_page_may_draw_wallpaper_files() {
        let conf = include_str!("../tauri.conf.json");
        let img = conf.split("img-src").nth(1).and_then(|r| r.split(';').next()).unwrap();
        let origin = picture_url("a.png");
        let origin = origin.trim_end_matches("/a.png");
        assert!(img.split_whitespace().any(|s| s == origin), "{img}");
    }

    #[test]
    fn plain_themes_have_no_palette() {
        let look = look_of(&Appearance { theme_id: String::new(), ..Appearance::default() });
        assert!(look.palette.is_none() && look.wallpaper.is_none());
        assert_eq!(look.accent.accent, "#145aff");
    }

    #[test]
    fn custom_theme_brings_palette_and_wallpaper() {
        let mut t = fresh(CustomTheme {
            name: "Paper".into(),
            base: Theme::Light,
            colors: BTreeMap::from([("bg".into(), "#f4efe6".into())]),
            ..CustomTheme::default()
        });
        t.wallpaper.source = "abc.webp".into();
        let mut a = Appearance {
            theme_id: t.id.clone(),
            themes: vec![t],
            ..Appearance::default()
        };
        a.sanitize();
        let look = look_of(&a);
        assert_eq!(look.theme, Theme::Light);
        assert_eq!(look.palette.unwrap().bg, "#f4efe6");
        assert_eq!(look.wallpaper.unwrap().url, picture_url("abc.webp"));
    }

    /// V116-05 A built-in is read from code on every start, so an install that picked Mono dark
    /// long ago gets its mention and highlight colors; a copy saved as the user's own keeps what
    /// it has (nothing for an older copy, the same colors for a new one), and a plain theme sets none.
    #[test]
    fn v116_05_mono_marks_reach_existing_installs_and_copies_keep_theirs() {
        let mut a: Appearance = serde_json::from_str(r##"{"themeId":"monodark","accents":{"monodark":"#ff0000"}}"##).unwrap();
        a.sanitize();
        let p = look_of(&a).palette.unwrap();
        assert_eq!(p.tokens["hl-mention"], "#f28b82");
        assert_eq!(p.tokens["hl-rule"], "#b8a9ff");
        assert_eq!(a.active_accent(), "#ff0000", "their accent pick stays");

        let old: CustomTheme = serde_json::from_str(r##"{"id":"mine","name":"Mine","base":"dark","colors":{"bg":"#101010"}}"##).unwrap();
        let mut copy = CustomTheme { colors: builtin_themes_colors("monolight"), ..fresh(old.clone()) };
        copy.base = Theme::Light;
        let mut b = Appearance { theme_id: old.id.clone(), themes: vec![old], ..Appearance::default() };
        b.sanitize();
        assert!(!look_of(&b).palette.unwrap().tokens.contains_key("hl-mention"), "an older copy has none");
        let id = copy.id.clone();
        let mut c = Appearance { theme_id: id, themes: vec![copy], ..Appearance::default() };
        c.sanitize();
        assert_eq!(look_of(&c).palette.unwrap().tokens["hl-mention"], "#b3261e");

        let plain = look_of(&Appearance { theme_id: String::new(), ..Appearance::default() });
        assert!(plain.palette.is_none());
    }

    fn builtin_themes_colors(id: &str) -> BTreeMap<String, String> {
        cyex_settings::schema::builtin_theme(id).unwrap().colors.clone()
    }

    #[test]
    fn builtin_brings_its_palette() {
        let mut a: Appearance = serde_json::from_str(r#"{"themeId":"ember"}"#).unwrap();
        a.sanitize();
        let look = look_of(&a);
        assert_eq!(look.palette.unwrap().bg, "#1a1613");
        assert!(look.wallpaper.is_none());
    }
}
