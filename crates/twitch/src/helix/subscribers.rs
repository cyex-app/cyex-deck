//! V114-21 Your subscribers (`GET /subscriptions`, `channel:read:subscriptions`, the
//! broadcaster's own token): who, which tier, gifted by whom. One page of up to 100 at a
//! time; `stats::subscriptions` reads only the totals.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Auth, Pagination, get};
use crate::Http;
use crate::Result;
use crate::http::json;

/// One subscriber.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all(serialize = "camelCase"))]
#[ts(rename_all = "camelCase", export, rename = "DashSub")]
pub struct Sub {
    pub user_id: String,
    #[serde(default)]
    pub user_login: String,
    #[serde(default)]
    pub user_name: String,
    /// `1000`, `2000` or `3000`.
    #[serde(default)]
    pub tier: String,
    #[serde(default)]
    pub plan_name: String,
    #[serde(default)]
    pub is_gift: bool,
    #[serde(default)]
    pub gifter_login: String,
    #[serde(default)]
    pub gifter_name: String,
}

/// A page of subscribers and the channel's totals.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashSubPage")]
pub struct SubPage {
    pub subs: Vec<Sub>,
    #[ts(type = "number")]
    pub total: u64,
    #[ts(type = "number")]
    pub points: u64,
    /// Where the next page starts; none at the end.
    pub cursor: Option<String>,
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    data: Vec<Sub>,
    #[serde(default)]
    total: u64,
    #[serde(default)]
    points: u64,
    #[serde(default)]
    pagination: Pagination,
}

/// Up to 100 subscribers after `cursor`.
pub async fn subscribers(http: &Http, auth: Auth<'_>, broadcaster_id: &str, cursor: Option<&str>) -> Result<SubPage> {
    let mut req = get(http, auth, "/subscriptions").query(&[("broadcaster_id", broadcaster_id), ("first", "100")]);
    if let Some(c) = cursor {
        req = req.query(&[("after", c)]);
    }
    let a: Answer = json(req).await?;
    Ok(SubPage {
        subs: a.data,
        total: a.total,
        points: a.points,
        cursor: a.pagination.cursor.filter(|c| !c.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v114_21_reads_a_page_with_a_gift_and_a_cursor() {
        let a: Answer = serde_json::from_str(
            r#"{"data":[
              {"broadcaster_id":"1","broadcaster_login":"b","broadcaster_name":"B","gifter_id":"","gifter_login":"","gifter_name":"",
               "is_gift":false,"plan_name":"Channel Subscription (b)","tier":"1000","user_id":"9","user_name":"Nine","user_login":"nine"},
              {"broadcaster_id":"1","gifter_id":"7","gifter_login":"seven","gifter_name":"Seven","is_gift":true,
               "plan_name":"x","tier":"3000","user_id":"8","user_name":"Eight","user_login":"eight"}],
             "pagination":{"cursor":"abc"},"total":512,"points":640}"#,
        )
        .unwrap();
        assert_eq!((a.total, a.points), (512, 640));
        assert_eq!(a.data.len(), 2);
        assert!(a.data[1].is_gift && a.data[1].gifter_name == "Seven" && a.data[1].tier == "3000");
        assert_eq!(a.pagination.cursor.as_deref(), Some("abc"));
    }

    #[test]
    fn v114_21_an_empty_channel_has_no_rows_and_no_cursor() {
        let a: Answer = serde_json::from_str(r#"{"data":[],"pagination":{},"total":0,"points":0}"#).unwrap();
        assert!(a.data.is_empty() && a.pagination.cursor.is_none());
    }
}
