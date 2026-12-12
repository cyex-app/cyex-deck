//! V108-N03 `GET /schedule`: a channel's planned streams. Public data, any user token
//! works. 404 when the channel has no schedule. GQL (`gql::schedule`) is the batch route
//! for many channels; this one is the documented fallback for one.

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use ts_rs::TS;

use super::{Auth, get, request};
use crate::http::{empty, json};
use crate::{Error, Http, Result};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all(serialize = "camelCase"))]
#[ts(rename_all = "camelCase", export, rename = "DashSegment")]
pub struct Segment {
    pub id: String,
    /// RFC 3339.
    pub start_time: String,
    pub end_time: Option<String>,
    #[serde(default)]
    pub title: String,
    /// Set when this stream is skipped; the time it is back to normal.
    pub canceled_until: Option<String>,
    pub category: Option<Category>,
    #[serde(default)]
    pub is_recurring: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export, rename = "DashSegmentCategory")]
pub struct Category {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all(serialize = "camelCase"))]
#[ts(rename_all = "camelCase", export, rename = "DashVacation")]
pub struct Vacation {
    pub start_time: String,
    pub end_time: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export, rename = "DashSchedule")]
pub struct Schedule {
    /// `null` when the channel has only a vacation set.
    #[serde(default, deserialize_with = "list_or_empty")]
    pub segments: Vec<Segment>,
    pub vacation: Option<Vacation>,
}

fn list_or_empty<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Vec<Segment>, D::Error> {
    Ok(Option::<Vec<Segment>>::deserialize(d)?.unwrap_or_default())
}

#[derive(Deserialize)]
struct Answer {
    data: Option<Schedule>,
}

/// Up to `first` (1..=25) planned streams from now. Empty when the channel has no schedule.
pub async fn schedule(http: &Http, auth: Auth<'_>, broadcaster_id: &str, first: u8) -> Result<Schedule> {
    let req = get(http, auth, "/schedule")
        .query(&[("broadcaster_id", broadcaster_id)])
        .query(&[("first", first.clamp(1, 25))]);
    match json::<Answer>(req).await {
        Ok(a) => Ok(a.data.unwrap_or_default()),
        Err(Error::Api { status: 404, .. }) => Ok(Schedule::default()),
        Err(e) => Err(e),
    }
}

/// V114-20 A segment to create (every field but `is_canceled`) or change (only the set ones;
/// whether it repeats can't be changed). An empty `category_id` is left out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashSegmentEdit")]
pub struct SegmentEdit {
    pub title: Option<String>,
    pub category_id: Option<String>,
    /// RFC 3339.
    pub start_time: Option<String>,
    /// IANA name, e.g. `Europe/Berlin`: where the recurring stream keeps its clock time.
    pub timezone: Option<String>,
    /// Minutes, 30 to 1380.
    pub duration: Option<u32>,
    pub is_recurring: Option<bool>,
    /// Skips (or brings back) this one stream.
    pub is_canceled: Option<bool>,
}

impl SegmentEdit {
    fn body(&self) -> Value {
        let mut m = Map::new();
        let mut put = |k: &str, v: Value| {
            m.insert(k.into(), v);
        };
        if let Some(t) = &self.title {
            put("title", json!(t));
        }
        // Twitch has no way to clear a category, so an empty one sends nothing.
        if let Some(c) = self.category_id.as_ref().filter(|c| !c.is_empty()) {
            put("category_id", json!(c));
        }
        if let Some(t) = &self.start_time {
            put("start_time", json!(t));
        }
        if let Some(z) = &self.timezone {
            put("timezone", json!(z));
        }
        if let Some(d) = self.duration {
            // Twitch takes the minutes as text.
            put("duration", json!(d.to_string()));
        }
        if let Some(r) = self.is_recurring {
            put("is_recurring", json!(r));
        }
        if let Some(c) = self.is_canceled {
            put("is_canceled", json!(c));
        }
        Value::Object(m)
    }
}

/// V114-20 Adds a planned stream (`channel:manage:schedule`).
pub async fn create_segment(http: &Http, auth: Auth<'_>, broadcaster_id: &str, edit: &SegmentEdit) -> Result<()> {
    let req = request(http, auth, Method::POST, "/schedule/segment")
        .query(&[("broadcaster_id", broadcaster_id)])
        .json(&edit.body());
    empty(req).await
}

/// V114-20 Changes one planned stream; a repeating one changes for every week.
pub async fn update_segment(http: &Http, auth: Auth<'_>, broadcaster_id: &str, id: &str, edit: &SegmentEdit) -> Result<()> {
    let req = request(http, auth, Method::PATCH, "/schedule/segment")
        .query(&[("broadcaster_id", broadcaster_id), ("id", id)])
        .json(&edit.body());
    empty(req).await
}

/// V114-20 Removes one planned stream (a repeating one with all its weeks).
pub async fn delete_segment(http: &Http, auth: Auth<'_>, broadcaster_id: &str, id: &str) -> Result<()> {
    let req = request(http, auth, Method::DELETE, "/schedule/segment")
        .query(&[("broadcaster_id", broadcaster_id), ("id", id)]);
    empty(req).await
}

/// V114-20 Vacation on, between two instants (RFC 3339, in `timezone`), or off.
pub async fn set_vacation(
    http: &Http,
    auth: Auth<'_>,
    broadcaster_id: &str,
    window: Option<(&str, &str, &str)>,
) -> Result<()> {
    let mut req = request(http, auth, Method::PATCH, "/schedule/settings").query(&[("broadcaster_id", broadcaster_id)]);
    req = match window {
        Some((start, end, tz)) => req.query(&[
            ("is_vacation_enabled", "true"),
            ("vacation_start_time", start),
            ("vacation_end_time", end),
            ("timezone", tz),
        ]),
        None => req.query(&[("is_vacation_enabled", "false")]),
    };
    empty(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_parses_with_a_vacation_and_a_skipped_stream() {
        let a: Answer = serde_json::from_str(
            r#"{"data":{"segments":[
              {"id":"e","start_time":"2026-10-30T18:00:00Z","end_time":"2026-10-30T22:00:00Z","title":"Ranked",
               "canceled_until":null,"category":{"id":"509658","name":"Just Chatting"},"is_recurring":true},
              {"id":"f","start_time":"2026-10-31T18:00:00Z","end_time":null,"title":"","canceled_until":"2026-11-01T00:00:00Z",
               "category":null,"is_recurring":false}],
             "broadcaster_id":"1","broadcaster_name":"X","broadcaster_login":"x",
             "vacation":{"start_time":"2026-11-02T00:00:00Z","end_time":"2026-11-09T00:00:00Z"}},"pagination":{}}"#,
        )
        .unwrap();
        let s = a.data.unwrap();
        assert_eq!(s.segments.len(), 2);
        assert_eq!(s.segments[0].category.as_ref().unwrap().name, "Just Chatting");
        assert!(s.segments[1].canceled_until.is_some() && s.segments[1].category.is_none());
        assert_eq!(s.vacation.unwrap().end_time, "2026-11-09T00:00:00Z");
    }

    #[test]
    fn v114_20_a_segment_body_has_only_the_set_fields() {
        let create = SegmentEdit {
            title: Some("Ranked".into()),
            category_id: Some("509658".into()),
            start_time: Some("2026-12-14T18:00:00Z".into()),
            timezone: Some("Europe/Berlin".into()),
            duration: Some(240),
            is_recurring: Some(true),
            ..Default::default()
        };
        let b = create.body();
        assert_eq!(b["duration"], "240");
        assert_eq!(b["is_recurring"], true);
        assert!(b.get("is_canceled").is_none());
        let skip = SegmentEdit { is_canceled: Some(true), ..Default::default() };
        assert_eq!(skip.body(), json!({ "is_canceled": true }));
    }

    #[test]
    fn a_null_segment_list_is_empty() {
        let a: Answer = serde_json::from_str(
            r#"{"data":{"segments":null,"vacation":{"start_time":"a","end_time":"b"}}}"#,
        )
        .unwrap();
        assert!(a.data.unwrap().segments.is_empty());
    }
}
