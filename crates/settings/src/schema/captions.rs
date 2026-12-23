use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::font_or_default;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CaptionSource {
    Stream,
    OnDevice,
    #[default]
    #[serde(other)]
    Auto,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CaptionShow {
    En,
    #[default]
    #[serde(other)]
    Original,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CaptionAlign {
    Start,
    End,
    #[default]
    #[serde(other)]
    Center,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CaptionOutline {
    None,
    Thin,
    #[default]
    #[serde(other)]
    Thick,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CaptionContrast {
    Adaptive,
    Solid,
    #[default]
    #[serde(other)]
    Custom,
}

/// Captions pass 4: which model set captions use (global only, never per tile).
/// Standard = the light pack per language; accurate = one large model for every language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CaptionModel {
    Accurate,
    #[default]
    #[serde(other)]
    Standard,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct CaptionPlace {
    pub x: f64,
    pub y: f64,
}

impl Default for CaptionPlace {
    fn default() -> Self {
        Self { x: 0.5, y: 1.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Captions {
    pub source: CaptionSource,
    pub spoken: String,
    pub show: CaptionShow,
    pub place: CaptionPlace,
    pub width: f64,
    pub max_lines: f64,
    pub align: CaptionAlign,
    pub font: String,
    pub size: f64,
    pub weight: f64,
    pub color: String,
    pub outline: CaptionOutline,
    pub back: String,
    pub back_opacity: f64,
    pub contrast: CaptionContrast,
    // captions pass 4
    pub model: CaptionModel,
}

impl Default for Captions {
    fn default() -> Self {
        Self {
            source: CaptionSource::Auto,
            spoken: "auto".into(),
            show: CaptionShow::Original,
            place: CaptionPlace::default(),
            width: 0.76,
            max_lines: 2.0,
            // V118-36 Centred, every new word would push the whole line sideways.
            align: CaptionAlign::Start,
            font: "app".into(),
            size: 1.0,
            weight: 600.0,
            color: "#ffffff".into(),
            outline: CaptionOutline::Thick,
            back: "#000000".into(),
            back_opacity: 0.0,
            contrast: CaptionContrast::Custom,
            model: CaptionModel::Standard,
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct CaptionLook {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source: Option<CaptionSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub spoken: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub show: Option<CaptionShow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub place: Option<CaptionPlace>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub max_lines: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub align: Option<CaptionAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub weight: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub outline: Option<CaptionOutline>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub back: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub back_opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub contrast: Option<CaptionContrast>,
}

fn hex(value: &mut String, fallback: &str) {
    if value.len() != 7 || !value.starts_with('#') || !value.bytes().skip(1).all(|b| b.is_ascii_hexdigit()) {
        *value = fallback.into();
    }
}

impl Captions {
    pub(super) fn sanitize(&mut self) {
        self.place.x = self.place.x.clamp(0.0, 1.0);
        self.place.y = self.place.y.clamp(0.0, 1.0);
        self.width = self.width.clamp(0.2, 1.0);
        self.max_lines = self.max_lines.round().clamp(1.0, 3.0);
        self.size = self.size.clamp(0.5, 3.0);
        self.back_opacity = self.back_opacity.clamp(0.0, 1.0);
        if !matches!(self.weight, 400.0 | 600.0 | 700.0) {
            self.weight = 600.0;
        }
        if !(2..=8).contains(&self.spoken.len()) || !self.spoken.bytes().all(|b| b.is_ascii_alphabetic()) {
            self.spoken = "auto".into();
        }
        self.spoken.make_ascii_lowercase();
        self.font = font_or_default(&self.font);
        if self.font.is_empty() {
            self.font = "app".into();
        }
        hex(&mut self.color, "#ffffff");
        hex(&mut self.back, "#000000");
    }
}

impl CaptionLook {
    pub(super) fn sanitize(&mut self) {
        // Validate only supplied fields. Missing fields keep following the user's defaults.
        let mut c = Captions::default();
        macro_rules! validate {
            ($($field:ident),+) => {
                $(if let Some(value) = &self.$field { c.$field.clone_from(value); })+
                c.sanitize();
                $(if self.$field.is_some() { self.$field = Some(c.$field); })+
            };
        }
        validate!(spoken, place, width, max_lines, font, size, weight, color, back, back_opacity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{General, Schema, Tile};
    use serde_json::{from_value, json, to_value};

    #[test]
    fn old_and_malformed_settings() {
        let old: General = from_value(json!({})).unwrap();
        assert_eq!(old.captions, Captions::default());
        let tile: Tile = from_value(json!({})).unwrap();
        assert!(!tile.captions && tile.caption_look.is_none());
        let mut general: General = from_value(json!({"captions":{
            "place":{"x":-1,"y":3},"maxLines":7,"size":-2,"width":8,"weight":433,
            "backOpacity":-0.4,"color":"bad","font":"unknown","source":"other",
            "spoken":"q".repeat(1000),"contrast":"bad"
        }})).unwrap();
        general.sanitize();
        let c = general.captions;
        assert_eq!(c.place, CaptionPlace { x: 0.0, y: 1.0 });
        assert_eq!((c.max_lines, c.size, c.width, c.back_opacity), (3.0, 0.5, 1.0, 0.0));
        assert_eq!(Captions { place: CaptionPlace::default(), max_lines: 2.0, size: 1.0,
            width: 0.76, ..c }, Captions::default());
        let mut patch: CaptionLook = from_value(json!({"size":9,"spoken":"FR"})).unwrap();
        patch.sanitize();
        assert_eq!(to_value(patch).unwrap(), json!({"size":3.0,"spoken":"fr"}));
    }

    // S1 (captions pass 4) the model setting: standard by default, accurate round trips,
    // anything else reads back as standard.
    #[test]
    fn s1_model_setting() {
        assert_eq!(Captions::default().model, CaptionModel::Standard);
        let g: General = from_value(json!({"captions":{"model":"accurate"}})).unwrap();
        assert_eq!(g.captions.model, CaptionModel::Accurate);
        assert_eq!(serde_json::to_value(&g.captions).unwrap()["model"], json!("accurate"));
        for v in [json!("huge"), json!(3), json!(null)] {
            let g: General = from_value(json!({"captions":{"model":v}})).unwrap_or_default();
            assert_eq!(g.captions.model, CaptionModel::Standard, "{v}");
        }
        let g: General = from_value(json!({"captions":{"size":2.0}})).unwrap();
        assert_eq!(g.captions.model, CaptionModel::Standard, "missing = standard");
    }
}
