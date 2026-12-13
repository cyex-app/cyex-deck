//! V115-ST1 One line of `watch\<yyyy-mm>.jsonl`: a piece of watching.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::model::WatchKind;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    /// Start and end, UTC ms.
    pub s: i64,
    pub e: i64,
    #[serde(serialize_with = "kind_out", deserialize_with = "kind_in")]
    pub k: WatchKind,
    /// Channel key: id, or `@login`.
    pub c: String,
    /// Category name; null = none.
    pub g: Option<String>,
    /// Stream key.
    pub t: String,
    /// Media seconds; absent while "Parts of streams" is off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b: Option<f64>,
}

impl Piece {
    pub fn ms(&self) -> i64 {
        self.e - self.s
    }

    /// The part `[s, e)` of this piece, media moved in step.
    pub fn cut(&self, s: i64, e: i64) -> Piece {
        let len = self.ms().max(1) as f64;
        let at = |t: i64| match (self.a, self.b) {
            (Some(a), Some(b)) => Some(a + (b - a) * ((t - self.s) as f64 / len)),
            _ => None,
        };
        Piece { s, e, a: at(s), b: at(e), ..self.clone() }
    }

    pub fn media(&self) -> Option<(f64, f64)> {
        match (self.a, self.b) {
            (Some(a), Some(b)) if b >= a => Some((a, b)),
            _ => None,
        }
    }
}

fn kind_out<S: Serializer>(k: &WatchKind, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(k.letter())
}

fn kind_in<'de, D: Deserializer<'de>>(d: D) -> Result<WatchKind, D::Error> {
    let s = String::deserialize(d)?;
    WatchKind::from_letter(&s).ok_or_else(|| serde::de::Error::custom("kind"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_matches_the_spec() {
        let p = Piece {
            s: 1_765_612_800_000,
            e: 1_765_612_860_000,
            k: WatchKind::Live,
            c: "71092938".into(),
            g: Some("Just Chatting".into()),
            t: "71092938:1765612000".into(),
            a: Some(800.0),
            b: Some(860.0),
        };
        let line = serde_json::to_string(&p).unwrap();
        assert_eq!(
            line,
            r#"{"s":1765612800000,"e":1765612860000,"k":"l","c":"71092938","g":"Just Chatting","t":"71092938:1765612000","a":800.0,"b":860.0}"#
        );
        assert_eq!(serde_json::from_str::<Piece>(&line).unwrap(), p);
        let bare = Piece { a: None, b: None, g: None, ..p };
        assert!(!serde_json::to_string(&bare).unwrap().contains("\"a\""));
    }

    #[test]
    fn cut_moves_media_in_step() {
        let p = Piece { s: 0, e: 60_000, k: WatchKind::Vod, c: "1".into(), g: None, t: "v1".into(), a: Some(100.0), b: Some(160.0) };
        let c = p.cut(30_000, 60_000);
        assert_eq!((c.a, c.b), (Some(130.0), Some(160.0)));
    }
}
