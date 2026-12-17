//! V106-02 The built-in themes beside plain dark and light, picked in the top theme
//! selector by id (`appearance.themeId`). Fixed: never edited, never in `themes`.
use std::sync::LazyLock;

use cyex_core::color::{DEFAULT_ACCENT, Theme};

use super::appearance::{Appearance, CustomTheme, Wallpaper};

/// V115-01 The two neutral themes; Mono dark is what a new install starts on.
pub const MONO_DARK: &str = "monodark";
pub const MONO_LIGHT: &str = "monolight";

pub const BUILTIN_IDS: [&str; 7] = [MONO_DARK, MONO_LIGHT, "midnight", "forest", "dusk", "ocean", "ember"];

fn theme(id: &str, name: &str, base: Theme, accent: &str, colors: &[(&str, &str)]) -> CustomTheme {
    CustomTheme {
        id: id.into(),
        name: name.into(),
        base,
        colors: colors
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        accent: accent.into(),
        wallpaper: Wallpaper::default(),
        link: Default::default(),
    }
}

static BUILTINS: LazyLock<Vec<CustomTheme>> = LazyLock::new(|| {
    vec![
        // V115-01 Greys only, the accent a grey too (so buttons, selection and links are neutral).
        // Status colors (red, yellow, green, cyan) are the base's own.
        theme(
            MONO_DARK,
            "Mono dark",
            Theme::Dark,
            "#e6e6e6",
            &[
                ("bg", "#1c1c1c"),
                ("surface", "#242424"),
                ("elevated", "#2d2d2d"),
                ("border", "#333333"),
                ("text", "#ebebeb"),
                ("muted", "#b5b5b5"),
                ("dim", "#9e9e9e"),
                // V116-05 A soft red for your name and replies, a lavender for the other highlights.
                ("mention", "#f28b82"),
                ("highlight", "#b8a9ff"),
            ],
        ),
        theme(
            MONO_LIGHT,
            "Mono light",
            Theme::Light,
            "#1f1f1f",
            &[
                ("bg", "#f2f2f2"),
                ("surface", "#ffffff"),
                ("elevated", "#ffffff"),
                ("border", "#dadada"),
                ("text", "#1a1a1a"),
                ("muted", "#4d4d4d"),
                ("dim", "#616161"),
                ("mention", "#b3261e"),
                ("highlight", "#5b46c0"),
            ],
        ),
        theme(
            "midnight",
            "Midnight",
            Theme::Dark,
            DEFAULT_ACCENT,
            &[
                ("bg", "#0e0f13"),
                ("surface", "#15171c"),
                ("elevated", "#1c1f26"),
                ("border", "#23262e"),
                ("text", "#e6e8ee"),
                ("muted", "#a9adb8"),
                ("dim", "#868b97"),
            ],
        ),
        theme(
            "forest",
            "Forest",
            Theme::Dark,
            "#2fb37a",
            &[
                ("bg", "#151b18"),
                ("surface", "#1b231f"),
                ("elevated", "#222b26"),
                ("border", "#2a342e"),
                ("text", "#e3ebe6"),
                ("muted", "#a8b5ad"),
                ("dim", "#86948b"),
            ],
        ),
        theme(
            "dusk",
            "Dusk",
            Theme::Dark,
            "#d4679f",
            &[
                ("bg", "#18141c"),
                ("surface", "#1f1a25"),
                ("elevated", "#27212e"),
                ("border", "#2f2838"),
                ("text", "#ece6f1"),
                ("muted", "#b6acbf"),
                ("dim", "#958b9f"),
            ],
        ),
        theme(
            "ocean",
            "Ocean",
            Theme::Dark,
            "#1fb5cc",
            &[
                ("bg", "#0b1620"),
                ("surface", "#10202a"),
                ("elevated", "#162a34"),
                ("border", "#1d343f"),
                ("text", "#e1eef3"),
                ("muted", "#a1b8c0"),
                ("dim", "#7f98a1"),
            ],
        ),
        theme(
            "ember",
            "Ember",
            Theme::Dark,
            "#ec8a2c",
            &[
                ("bg", "#1a1613"),
                ("surface", "#221d19"),
                ("elevated", "#2a2420"),
                ("border", "#352d27"),
                ("text", "#f1e9e2"),
                ("muted", "#beb1a6"),
                ("dim", "#9b8e83"),
            ],
        ),
    ]
});

pub fn builtin_themes() -> &'static [CustomTheme] {
    &BUILTINS
}

/// V116-05 The other half of a pair (Mono dark and Mono light), for "dark" and "light" asked
/// while a Mono theme is in use. `None` for every other theme.
pub fn mono_counterpart(id: &str, light: bool) -> Option<&'static str> {
    matches!(id, MONO_DARK | MONO_LIGHT).then_some(if light { MONO_LIGHT } else { MONO_DARK })
}

pub fn builtin_theme(id: &str) -> Option<&'static CustomTheme> {
    BUILTINS.iter().find(|t| t.id == id)
}

pub fn is_builtin_id(id: &str) -> bool {
    BUILTIN_IDS.contains(&id)
}

/// Q2 The old "New from a preset" copies, each with the built-in id it moves to (`""` = dark).
pub(super) fn old_presets() -> [(CustomTheme, &'static str); 3] {
    [
        (
            theme(
                "",
                "Midnight",
                Theme::Dark,
                DEFAULT_ACCENT,
                &[
                    ("bg", "#0e0f13"),
                    ("surface", "#15171c"),
                    ("elevated", "#1c1f26"),
                    ("border", "#23262e"),
                    ("text", "#e6e8ee"),
                    ("muted", "#a9adb8"),
                    ("dim", "#868b97"),
                ],
            ),
            "midnight",
        ),
        (
            theme(
                "",
                "Forest",
                Theme::Dark,
                "#2fb37a",
                &[
                    ("bg", "#151b18"),
                    ("surface", "#1b231f"),
                    ("elevated", "#222b26"),
                    ("border", "#2a342e"),
                    ("text", "#e3ebe6"),
                    ("muted", "#a8b5ad"),
                    ("dim", "#86948b"),
                ],
            ),
            "forest",
        ),
        (
            theme(
                "",
                "Paper",
                Theme::Light,
                "#b5541c",
                &[
                    ("bg", "#f4efe6"),
                    ("surface", "#fbf8f2"),
                    ("elevated", "#fffdf8"),
                    ("border", "#e2dacb"),
                    ("text", "#2a2520"),
                    ("muted", "#5c544b"),
                    ("dim", "#71685d"),
                ],
            ),
            "",
        ),
    ]
}

fn is_untouched_copy(t: &CustomTheme, p: &CustomTheme) -> bool {
    t.name == p.name
        && t.base == p.base
        && t.colors == p.colors
        && t.accent == p.accent
        && t.wallpaper.source.is_empty()
}

/// Q2 Removes copies nobody edited; the one in use moves to its built-in (Paper to dark).
pub(super) fn move_old_presets(a: &mut Appearance) {
    let olds = old_presets();
    let mut theme_id = std::mem::take(&mut a.theme_id);
    a.themes.retain(|t| {
        let Some((_, to)) = olds.iter().find(|(p, _)| is_untouched_copy(t, p)) else {
            return true;
        };
        if theme_id == t.id {
            theme_id = (*to).to_owned();
            if to.is_empty() {
                a.theme = Theme::Dark;
            }
        }
        false
    });
    a.theme_id = theme_id;
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyex_core::color::{Rgb, contrast};
    use cyex_core::palette;

    #[test]
    fn ids_match_the_list() {
        let ids: Vec<&str> = builtin_themes().iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, BUILTIN_IDS);
    }

    /// V116-05 The picker and the command list start with Mono dark, then Mono light.
    #[test]
    fn mono_themes_come_first_dark_then_light() {
        let ids: Vec<&str> = builtin_themes().iter().map(|t| t.id.as_str()).collect();
        assert_eq!(&ids[..2], [MONO_DARK, MONO_LIGHT]);
        assert_eq!(builtin_themes()[0].base, Theme::Dark);
        assert_eq!(builtin_themes()[1].base, Theme::Light);
    }

    #[test]
    fn mono_pairs_swap_and_others_have_none() {
        assert_eq!(mono_counterpart(MONO_DARK, true), Some(MONO_LIGHT));
        assert_eq!(mono_counterpart(MONO_LIGHT, true), Some(MONO_LIGHT));
        assert_eq!(mono_counterpart(MONO_LIGHT, false), Some(MONO_DARK));
        assert_eq!(mono_counterpart(MONO_DARK, false), Some(MONO_DARK));
        assert_eq!(mono_counterpart("midnight", true), None);
        assert_eq!(mono_counterpart("", false), None);
    }

    fn rgb(hex: &str) -> Rgb {
        Rgb::parse(hex).unwrap()
    }

    /// The color of a tint: `share` of `mark` over `ground` (what `color-mix` paints).
    fn tint(ground: Rgb, mark: Rgb, share: f64) -> Rgb {
        ground.mix(mark, share)
    }

    /// V116-05 Mono themes color mentions and highlights, calmly: the line tint (18 %, Line.svelte)
    /// keeps body text at AA on every page color, the two tints differ from each other and from the
    /// alternate-row stripe, and the one color reads as small marks and text (4.5).
    #[test]
    fn mono_marks_are_readable_and_distinct() {
        for id in [MONO_DARK, MONO_LIGHT] {
            let t = builtin_theme(id).unwrap();
            let p = palette::palette(t.base, &t.colors);
            let (mention, highlight) = (rgb(&p.tokens["hl-mention"]), rgb(&p.tokens["hl-rule"]));
            assert_eq!(p.tokens["hl-first"], p.tokens["hl-rule"], "{id}");
            let grounds = [rgb(&p.tokens["bg"]), rgb(&p.tokens["surface"]), rgb(&p.tokens["elevated"])];
            let text = rgb(&p.tokens["text"]);
            let muted = rgb(&p.tokens["muted"]);
            for mark in [mention, highlight] {
                // Not grey.
                assert!(mark.chroma() >= 0.25, "{id} {}", mark.to_hex());
                for g in grounds {
                    assert!(contrast(mark, g) >= 4.5, "{id} mark {} on {}", mark.to_hex(), g.to_hex());
                    // 18 % is the line tint, 7 % the event tint, 38 % a matched word.
                    for share in [0.07, 0.18] {
                        let on = tint(g, mark, share);
                        assert!(contrast(text, on) >= 4.5, "{id} text on {} ({share})", on.to_hex());
                        assert!(contrast(muted, on) >= 4.5, "{id} muted on {} ({share})", on.to_hex());
                    }
                    assert!(contrast(text, tint(g, mark, 0.38)) >= 4.5, "{id} word tint");
                }
            }
            // Distinct from each other and from the stripe (text at 1.5 % over the ground).
            for g in grounds {
                let (a, b) = (tint(g, mention, 0.18), tint(g, highlight, 0.18));
                let stripe = g.mix(text, 0.015);
                let apart = |x: Rgb, y: Rgb| {
                    let d = |p: u8, q: u8| u32::from(p.abs_diff(q));
                    d(x.r, y.r) + d(x.g, y.g) + d(x.b, y.b)
                };
                assert!(apart(a, b) >= 20, "{id} red vs lavender tint");
                assert!(apart(a, stripe) >= 20 && apart(b, stripe) >= 20, "{id} tint vs stripe");
            }
            // The mention color leans red, the highlight leans blue-violet.
            assert!(mention.r > mention.b && mention.r > mention.g, "{id}");
            assert!(highlight.b > highlight.g && highlight.b >= highlight.r, "{id}");
        }
    }

    #[test]
    fn cyex_and_other_themes_set_no_marks() {
        for t in builtin_themes().iter().filter(|t| t.id != MONO_DARK && t.id != MONO_LIGHT) {
            assert!(!t.colors.contains_key("mention") && !t.colors.contains_key("highlight"), "{}", t.id);
        }
    }

    #[test]
    fn builtins_pass_unadjusted() {
        for t in builtin_themes() {
            let p = palette::palette(t.base, &t.colors);
            assert!(p.adjusted.is_empty(), "{}", t.id);
            assert_eq!(palette::accent(&p, t.base, &t.accent).accent, t.accent, "{}", t.id);
        }
    }

    #[test]
    fn builtins_survive_sanitize() {
        for t in builtin_themes() {
            let mut c = t.clone();
            c.sanitize();
            assert_eq!(&c, t);
        }
    }
}
