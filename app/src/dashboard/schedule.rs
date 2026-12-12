//! V114-20 The schedule editor: planned streams and vacation (`channel:manage:schedule`).
//! Reading is public, so the list needs no scope. Times go over as RFC 3339 with the
//! viewer's IANA time zone (a repeating stream keeps its clock time there).

use cyex_twitch::helix::channel::{self, Category};
use cyex_twitch::helix::schedule::{self as api, Schedule, SegmentEdit};
use serde::Deserialize;
use tauri::AppHandle;
use ts_rs::TS;

use super::{fail, own, parse_time};

const MANAGE: &str = "channel:manage:schedule";
/// Twitch's limits for one planned stream.
pub const TITLE_MAX: usize = 140;
pub const MIN_MINUTES: u32 = 30;
pub const MAX_MINUTES: u32 = 1380;
/// How many upcoming streams the list shows (Twitch's page size).
const UPCOMING: u8 = 25;

/// Vacation on between two instants, in `timezone`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DashVacationEdit")]
pub struct VacationEdit {
    pub start_time: String,
    pub end_time: String,
    pub timezone: String,
}

/// Why a segment can't be saved yet, or `Ok`. `create`: every field is needed.
pub fn check_segment(edit: &SegmentEdit, create: bool) -> Result<(), String> {
    if let Some(t) = &edit.title
        && t.trim().chars().count() > TITLE_MAX
    {
        return Err(format!("The title can have up to {TITLE_MAX} characters."));
    }
    if let Some(d) = edit.duration
        && !(MIN_MINUTES..=MAX_MINUTES).contains(&d)
    {
        return Err("A stream lasts 30 minutes to 23 hours.".into());
    }
    if let Some(s) = &edit.start_time
        && parse_time(s).is_none()
    {
        return Err("Pick a start date and time.".into());
    }
    if edit.timezone.as_deref().is_some_and(|z| z.trim().is_empty()) {
        return Err("The time zone is missing.".into());
    }
    if create && (edit.start_time.is_none() || edit.duration.is_none() || edit.timezone.is_none()) {
        return Err("Pick a start, a length and a time zone.".into());
    }
    Ok(())
}

/// Why a vacation can't be saved yet, or `Ok`.
pub fn check_vacation(v: &VacationEdit) -> Result<(), String> {
    let (Some(a), Some(b)) = (parse_time(&v.start_time), parse_time(&v.end_time)) else {
        return Err("Pick a first and a last day.".into());
    };
    if b <= a {
        return Err("The last day comes after the first.".into());
    }
    if v.timezone.trim().is_empty() {
        return Err("The time zone is missing.".into());
    }
    Ok(())
}

pub async fn read(app: &AppHandle, account: Option<&str>) -> Result<Schedule, String> {
    let o = own(app, account, None)?;
    api::schedule(&o.http, o.auth(), &o.id, UPCOMING).await.map_err(|e| fail(&e))
}

pub async fn create(app: &AppHandle, account: Option<&str>, edit: &SegmentEdit) -> Result<(), String> {
    check_segment(edit, true)?;
    let mut edit = edit.clone();
    // A new stream repeats or not; never "unset".
    edit.is_recurring.get_or_insert(false);
    let o = own(app, account, Some(MANAGE))?;
    api::create_segment(&o.http, o.auth(), &o.id, &edit).await.map_err(|e| fail(&e))
}

pub async fn update(app: &AppHandle, account: Option<&str>, id: &str, edit: &SegmentEdit) -> Result<(), String> {
    check_segment(edit, false)?;
    let mut edit = edit.clone();
    // Whether it repeats can't change after it exists.
    edit.is_recurring = None;
    let o = own(app, account, Some(MANAGE))?;
    api::update_segment(&o.http, o.auth(), &o.id, id, &edit).await.map_err(|e| fail(&e))
}

pub async fn delete(app: &AppHandle, account: Option<&str>, id: &str) -> Result<(), String> {
    let o = own(app, account, Some(MANAGE))?;
    api::delete_segment(&o.http, o.auth(), &o.id, id).await.map_err(|e| fail(&e))
}

/// Vacation on (`Some`) or off.
pub async fn vacation(app: &AppHandle, account: Option<&str>, v: Option<&VacationEdit>) -> Result<(), String> {
    if let Some(v) = v {
        check_vacation(v)?;
    }
    let o = own(app, account, Some(MANAGE))?;
    let window = v.map(|v| (v.start_time.as_str(), v.end_time.as_str(), v.timezone.as_str()));
    api::set_vacation(&o.http, o.auth(), &o.id, window).await.map_err(|e| fail(&e))
}

/// Categories matching `query`, for the category box. Any Helix sign-in reads them.
pub async fn categories(app: &AppHandle, account: Option<&str>, query: &str) -> Result<Vec<Category>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let o = own(app, account, None)?;
    channel::search_categories(&o.http, o.auth(), q).await.map_err(|e| fail(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> SegmentEdit {
        SegmentEdit {
            title: Some("Ranked".into()),
            category_id: Some("1".into()),
            start_time: Some("2026-12-14T18:00:00Z".into()),
            timezone: Some("Europe/Berlin".into()),
            duration: Some(240),
            is_recurring: Some(true),
            is_canceled: None,
        }
    }

    #[test]
    fn v114_20_a_new_segment_needs_start_length_and_zone() {
        assert!(check_segment(&full(), true).is_ok());
        let no_zone = SegmentEdit { timezone: None, ..full() };
        assert!(check_segment(&no_zone, true).is_err());
        // A change may send one field.
        assert!(check_segment(&SegmentEdit { is_canceled: Some(true), ..Default::default() }, false).is_ok());
    }

    #[test]
    fn v114_20_limits_and_bad_times_are_caught() {
        assert!(check_segment(&SegmentEdit { duration: Some(29), ..full() }, true).is_err());
        assert!(check_segment(&SegmentEdit { duration: Some(1381), ..full() }, true).is_err());
        assert!(check_segment(&SegmentEdit { duration: Some(30), ..full() }, true).is_ok());
        assert!(check_segment(&SegmentEdit { title: Some("x".repeat(141)), ..full() }, true).is_err());
        assert!(check_segment(&SegmentEdit { title: Some("x".repeat(140)), ..full() }, true).is_ok());
        assert!(check_segment(&SegmentEdit { start_time: Some("tomorrow".into()), ..full() }, true).is_err());
    }

    #[test]
    fn v114_20_vacation_needs_an_order() {
        let v = |a: &str, b: &str| VacationEdit { start_time: a.into(), end_time: b.into(), timezone: "UTC".into() };
        assert!(check_vacation(&v("2026-12-20T00:00:00Z", "2026-12-27T00:00:00Z")).is_ok());
        assert!(check_vacation(&v("2026-12-27T00:00:00Z", "2026-12-20T00:00:00Z")).is_err());
        assert!(check_vacation(&v("", "2026-12-20T00:00:00Z")).is_err());
    }
}
