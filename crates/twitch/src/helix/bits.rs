//! V114-21 The Bits leaderboard (`GET /bits/leaderboard`, `bits:read`, the broadcaster's own
//! token): the top cheerers of a period. Twitch counts day, week, month and year in PST.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Auth, Data, get};
use crate::http::json;
use crate::{Http, Result};

/// A leaderboard period. Week, month and year need a start; `all` doesn't.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashBitsPeriod")]
pub enum Period {
    Week,
    Month,
    Year,
    All,
}

impl Period {
    fn name(self) -> &'static str {
        match self {
            Self::Week => "week",
            Self::Month => "month",
            Self::Year => "year",
            Self::All => "all",
        }
    }
}

/// One ranked cheerer.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all(serialize = "camelCase"))]
#[ts(rename_all = "camelCase", export, rename = "DashLeader")]
pub struct Leader {
    pub user_id: String,
    #[serde(default)]
    pub user_login: String,
    #[serde(default)]
    pub user_name: String,
    pub rank: u32,
    #[ts(type = "number")]
    pub score: u64,
}

/// The top `count` (1 to 100) of `period`. `now` (RFC 3339) is the start Twitch needs for a
/// period: it takes the period that holds that instant.
pub async fn leaderboard(
    http: &Http,
    auth: Auth<'_>,
    period: Period,
    now: &str,
    count: u8,
) -> Result<Vec<Leader>> {
    let mut req = get(http, auth, "/bits/leaderboard")
        .query(&[("period", period.name()), ("count", &count.clamp(1, 100).to_string())]);
    if period != Period::All {
        req = req.query(&[("started_at", now)]);
    }
    let d: Data<Leader> = json(req).await?;
    Ok(d.data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v114_21_reads_the_ranks() {
        let d: Data<Leader> = serde_json::from_str(
            r#"{"data":[{"user_id":"1","user_login":"a","user_name":"A","rank":1,"score":12000},
                        {"user_id":"2","user_login":"b","user_name":"B","rank":2,"score":300}],
                "date_range":{"started_at":"","ended_at":""},"total":2}"#,
        )
        .unwrap();
        assert_eq!(d.data.len(), 2);
        assert_eq!((d.data[0].rank, d.data[0].score), (1, 12000));
    }

    #[test]
    fn v114_21_periods_are_twitchs_words() {
        assert_eq!([Period::Week, Period::Month, Period::Year, Period::All].map(Period::name), ["week", "month", "year", "all"]);
    }
}
