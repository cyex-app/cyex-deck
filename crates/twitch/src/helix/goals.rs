//! V114-18 The streamer's read-only progress: creator goals (`GET /goals`,
//! `channel:read:goals`), the hype train (`GET /hypetrain/status`, `channel:read:hype_train`)
//! and the charity campaign (`GET /charity/campaigns`, `channel:read:charity`). Every field
//! is optional, so a changed answer shows less instead of failing.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Auth, Data, get};
use crate::http::json;
use crate::{Http, Result};

/// One creator goal.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "CreatorGoal")]
pub struct Goal {
    /// `follower`, `subscription`, `subscription_count`, `new_subscription`,
    /// `new_subscription_count`, `new_bit` or `new_cheerer`.
    pub kind: String,
    pub description: String,
    #[ts(type = "number")]
    pub current: u64,
    #[ts(type = "number")]
    pub target: u64,
}

#[derive(Deserialize)]
struct GoalRaw {
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    current_amount: u64,
    #[serde(default)]
    target_amount: u64,
}

pub async fn goals(http: &Http, auth: Auth<'_>, broadcaster_id: &str) -> Result<Vec<Goal>> {
    let req = get(http, auth, "/goals").query(&[("broadcaster_id", broadcaster_id)]);
    let d: Data<GoalRaw> = json(req).await?;
    Ok(d
        .data
        .into_iter()
        .map(|g| Goal { kind: g.kind, description: g.description, current: g.current_amount, target: g.target_amount })
        .collect())
}

/// The running hype train.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "HypeNow")]
pub struct Hype {
    #[ts(type = "number")]
    pub level: u64,
    /// Points toward the next level.
    #[ts(type = "number")]
    pub progress: u64,
    /// Points the level needs.
    #[ts(type = "number")]
    pub goal: u64,
    #[ts(type = "number")]
    pub total: u64,
    /// RFC 3339.
    pub expires_at: String,
    /// `regular`, `treasure` or `golden_kappa`.
    pub kind: String,
}

#[derive(Deserialize)]
struct HypeNowRaw {
    #[serde(default)]
    level: u64,
    #[serde(default)]
    progress: u64,
    #[serde(default)]
    goal: u64,
    #[serde(default)]
    total: u64,
    #[serde(default)]
    expires_at: String,
    #[serde(default, rename = "type")]
    kind: String,
}

/// The train now (none when quiet) and the best one so far.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "HypeStatus")]
pub struct HypeStatus {
    pub current: Option<Hype>,
    /// Highest level ever reached; 0 when none.
    #[ts(type = "number")]
    pub best_level: u64,
}

#[derive(Deserialize)]
struct HypeRaw {
    #[serde(default)]
    current: Option<HypeNowRaw>,
    #[serde(default)]
    all_time_high: Option<Best>,
}

#[derive(Deserialize)]
struct Best {
    #[serde(default)]
    level: u64,
}

pub async fn hype_train(http: &Http, auth: Auth<'_>, broadcaster_id: &str) -> Result<HypeStatus> {
    let req = get(http, auth, "/hypetrain/status").query(&[("broadcaster_id", broadcaster_id)]);
    let d: Data<HypeRaw> = json(req).await?;
    Ok(d.data.into_iter().next().map_or_else(HypeStatus::default, |r| HypeStatus {
        current: r
            .current
            .filter(|c| c.level > 0 || c.goal > 0 || !c.expires_at.is_empty())
            .map(|c| Hype {
                level: c.level,
                progress: c.progress,
                goal: c.goal,
                total: c.total,
                expires_at: c.expires_at,
                kind: c.kind,
            }),
        best_level: r.all_time_high.map_or(0, |b| b.level),
    }))
}

/// The charity campaign running now.
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "CharityNow")]
pub struct Charity {
    pub name: String,
    /// Whole currency units (Twitch sends minor units and decimal places).
    pub current: f64,
    pub target: f64,
    /// `USD`, `EUR`, …
    pub currency: String,
}

#[derive(Deserialize)]
struct CharityRaw {
    #[serde(default)]
    charity_name: String,
    #[serde(default)]
    current_amount: Money,
    #[serde(default)]
    target_amount: Money,
}

#[derive(Default, Deserialize)]
struct Money {
    #[serde(default)]
    value: f64,
    #[serde(default)]
    decimal_places: u32,
    #[serde(default)]
    currency: String,
}

impl Money {
    fn units(&self) -> f64 {
        self.value / 10f64.powi(i32::try_from(self.decimal_places.min(6)).unwrap_or(2))
    }
}

pub async fn charity(http: &Http, auth: Auth<'_>, broadcaster_id: &str) -> Result<Option<Charity>> {
    let req = get(http, auth, "/charity/campaigns").query(&[("broadcaster_id", broadcaster_id)]);
    let d: Data<CharityRaw> = json(req).await?;
    Ok(d.data.into_iter().next().map(|c| Charity {
        name: c.charity_name,
        current: c.current_amount.units(),
        target: c.target_amount.units(),
        currency: if c.target_amount.currency.is_empty() { c.current_amount.currency } else { c.target_amount.currency },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v114_18_goals_parse() {
        let d: Data<GoalRaw> = serde_json::from_str(
            r#"{"data":[{"id":"1","broadcaster_id":"2","type":"follower","description":"Hit 100","current_amount":40,
            "target_amount":100,"created_at":"2026-01-01T00:00:00Z"}]}"#,
        )
        .unwrap();
        assert_eq!((d.data[0].kind.as_str(), d.data[0].current_amount, d.data[0].target_amount), ("follower", 40, 100));
    }

    #[test]
    fn v114_18_hype_train_quiet_and_running() {
        let quiet: Data<HypeRaw> =
            serde_json::from_str(r#"{"data":[{"current":null,"all_time_high":{"level":7,"total":9000}}]}"#).unwrap();
        assert!(quiet.data[0].current.is_none());
        assert_eq!(quiet.data[0].all_time_high.as_ref().map(|b| b.level), Some(7));
        let busy: Data<HypeRaw> = serde_json::from_str(
            r#"{"data":[{"current":{"id":"x","level":2,"total":700,"progress":300,"goal":500,
            "started_at":"a","expires_at":"2026-01-01T00:05:00Z","type":"treasure"}}]}"#,
        )
        .unwrap();
        let c = busy.data[0].current.as_ref().unwrap();
        assert_eq!((c.level, c.progress, c.goal, c.kind.as_str()), (2, 300, 500, "treasure"));
    }

    #[test]
    fn v114_18_charity_amounts_are_in_whole_units() {
        let d: Data<CharityRaw> = serde_json::from_str(
            r#"{"data":[{"charity_name":"Help","current_amount":{"value":123450,"decimal_places":2,"currency":"USD"},
            "target_amount":{"value":500000,"decimal_places":2,"currency":"USD"}}]}"#,
        )
        .unwrap();
        assert!((d.data[0].current_amount.units() - 1234.5).abs() < 1e-9);
        assert!((d.data[0].target_amount.units() - 5000.0).abs() < 1e-9);
    }
}
