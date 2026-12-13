//! V115-ST1 Local days, hours and weekdays. Everything is stored in UTC ms; the offset in
//! force at each instant comes from an injected function, so DST and odd offsets (+05:30)
//! are tested without touching the machine's zone.

use time::{Date, Month, OffsetDateTime, UtcOffset};

/// Seconds east of UTC in force at a UTC ms.
pub type Offset = dyn Fn(i64) -> i32 + Send + Sync;

pub const HOUR_MS: i64 = 3_600_000;
pub const DAY_MS: i64 = 24 * HOUR_MS;

/// The machine's offset at that instant; UTC when it can't be read.
pub fn system_offset(ms: i64) -> i32 {
    OffsetDateTime::from_unix_timestamp(ms.div_euclid(1000))
        .ok()
        .and_then(|t| UtcOffset::local_offset_at(t).ok())
        .map_or(0, UtcOffset::whole_seconds)
}

fn utc(ms: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(ms.div_euclid(1000)).unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

/// The local wall clock at a UTC ms, as if it were UTC.
fn local(ms: i64, off: &Offset) -> OffsetDateTime {
    utc(ms + i64::from(off(ms)) * 1000)
}

pub fn day_key(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
}

pub fn parse_day(s: &str) -> Option<Date> {
    let mut it = s.splitn(3, '-');
    let y: i32 = it.next()?.parse().ok()?;
    let m: u8 = it.next()?.parse().ok()?;
    let d: u8 = it.next()?.parse().ok()?;
    Date::from_calendar_date(y, Month::try_from(m).ok()?, d).ok()
}

/// `yyyy-mm` of a day.
pub fn month_of(d: Date) -> String {
    format!("{:04}-{:02}", d.year(), u8::from(d.month()))
}

/// First day of a `yyyy-mm`.
pub fn parse_month(s: &str) -> Option<Date> {
    let (y, m) = s.split_once('-')?;
    Date::from_calendar_date(y.parse().ok()?, Month::try_from(m.parse::<u8>().ok()?).ok()?, 1).ok()
}

/// The UTC month a piece is filed under.
pub fn utc_month(ms: i64) -> String {
    month_of(utc(ms).date())
}

pub fn local_day(ms: i64, off: &Offset) -> Date {
    local(ms, off).date()
}

/// V115-ST25 The local day and hour (0..24) at a UTC ms, with the offset in force then.
pub fn local_day_hour(ms: i64, off: &Offset) -> (Date, u8) {
    let t = local(ms, off);
    (t.date(), t.hour())
}

/// 0 = Monday.
pub fn weekday(d: Date) -> u8 {
    d.weekday().number_days_from_monday()
}

/// `yyyy/mm/dd` for texts.
pub fn ui_day(d: Date) -> String {
    format!("{:04}/{:02}/{:02}", d.year(), u8::from(d.month()), d.day())
}

/// UTC ms of a local midnight. Two passes find the offset in force then (DST days included).
pub fn day_start(d: Date, off: &Offset) -> i64 {
    let naive = d.midnight().assume_utc().unix_timestamp() * 1000;
    let first = naive - i64::from(off(naive)) * 1000;
    naive - i64::from(off(first)) * 1000
}

/// The month after `yyyy-mm`'s first day.
pub fn next_month(d: Date) -> Date {
    let (y, m) = if d.month() == Month::December { (d.year() + 1, Month::January) } else { (d.year(), d.month().next()) };
    Date::from_calendar_date(y, m, 1).unwrap_or(d)
}

pub fn prev_month(d: Date) -> Date {
    let (y, m) = if d.month() == Month::January { (d.year() - 1, Month::December) } else { (d.year(), d.month().previous()) };
    Date::from_calendar_date(y, m, 1).unwrap_or(d)
}

/// One local hour's share of an interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slice {
    pub day: Date,
    /// 0 = Monday.
    pub weekday: u8,
    pub hour: u8,
    pub ms: i64,
}

/// Splits `[s, e)` at local hours (and so at midnight) with the offset in force at each
/// instant.
pub fn slices(s: i64, e: i64, off: &Offset, mut f: impl FnMut(Slice)) {
    let mut t = s;
    while t < e {
        let o = i64::from(off(t)) * 1000;
        let lt = t + o;
        let boundary = lt.div_euclid(HOUR_MS) * HOUR_MS + HOUR_MS - o;
        // An offset change can put the boundary behind us; one hour on is always progress.
        let end = if boundary > t { boundary.min(e) } else { (t + HOUR_MS).min(e) };
        let at = utc(lt);
        f(Slice { day: at.date(), weekday: at.weekday().number_days_from_monday(), hour: at.hour(), ms: end - t });
        t = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(y: i32, m: u8, d: u8, h: u8, min: u8) -> i64 {
        Date::from_calendar_date(y, Month::try_from(m).unwrap(), d)
            .unwrap()
            .with_hms(h, min, 0)
            .unwrap()
            .assume_utc()
            .unix_timestamp()
            * 1000
    }

    fn collect(s: i64, e: i64, off: &Offset) -> Vec<(String, u8, u8, i64)> {
        let mut v = Vec::new();
        slices(s, e, off, |x| v.push((day_key(x.day), x.weekday, x.hour, x.ms / 60_000)));
        v
    }

    #[test]
    fn fixed_offset_hours_and_weekday() {
        let plus1 = |_| 3600;
        // 2026-12-13 is a Sunday: 21:30 UTC = 22:30 local.
        let v = collect(ms(2026, 12, 13, 21, 30), ms(2026, 12, 13, 22, 10), &plus1);
        assert_eq!(v, vec![("2026-12-13".into(), 6, 22, 30), ("2026-12-13".into(), 6, 23, 10)]);
    }

    #[test]
    fn a_piece_over_midnight_splits_into_two_days() {
        let utc0 = |_| 0;
        let v = collect(ms(2026, 12, 13, 23, 40), ms(2026, 12, 14, 0, 20), &utc0);
        assert_eq!(v, vec![("2026-12-13".into(), 6, 23, 20), ("2026-12-14".into(), 0, 0, 20)]);
    }

    #[test]
    fn half_hour_offsets_split_at_local_hours() {
        let india = |_| 5 * 3600 + 1800;
        // 18:00 UTC = 23:30 local: 30 min on the 13th, 30 on the 14th.
        let v = collect(ms(2026, 12, 13, 18, 0), ms(2026, 12, 13, 19, 0), &india);
        assert_eq!(v, vec![("2026-12-13".into(), 6, 23, 30), ("2026-12-14".into(), 0, 0, 30)]);
        assert_eq!(day_key(local_day(ms(2026, 12, 13, 18, 30), &india)), "2026-12-14");
    }

    #[test]
    fn dst_change_keeps_each_instant_in_its_own_hour() {
        // Central Europe 2026-03-29: 01:00 UTC clocks go from 02:00 to 03:00.
        let change = ms(2026, 3, 29, 1, 0);
        let cet = move |t: i64| if t < change { 3600 } else { 7200 };
        let v = collect(ms(2026, 3, 29, 0, 30), ms(2026, 3, 29, 1, 30), &cet);
        assert_eq!(v, vec![("2026-03-29".into(), 6, 1, 30), ("2026-03-29".into(), 6, 3, 30)]);
        // The 23-hour day.
        let d = parse_day("2026-03-29").unwrap();
        let len = day_start(d.next_day().unwrap(), &cet) - day_start(d, &cet);
        assert_eq!(len, 23 * HOUR_MS);
    }

    #[test]
    fn v115_st25_local_day_hour_over_midnight_and_dst() {
        let plus1 = |_| 3600;
        // 22:59 UTC = 23:59 local Sunday; 23:00 UTC = 00:00 Monday.
        let (d, h) = local_day_hour(ms(2026, 12, 13, 22, 59), &plus1);
        assert_eq!((day_key(d), h, weekday(d)), ("2026-12-13".into(), 23, 6));
        let (d, h) = local_day_hour(ms(2026, 12, 13, 23, 0), &plus1);
        assert_eq!((day_key(d), h, weekday(d)), ("2026-12-14".into(), 0, 0));
        // DST 2026-03-29: 00:59 UTC is 01:59 CET, 01:00 UTC is 03:00 CEST (02:00 never happens).
        let change = ms(2026, 3, 29, 1, 0);
        let cet = move |t: i64| if t < change { 3600 } else { 7200 };
        assert_eq!(local_day_hour(ms(2026, 3, 29, 0, 59), &cet).1, 1);
        assert_eq!(local_day_hour(change, &cet).1, 3);
        // +05:30: 18:29 UTC is 23:59, 18:30 is the next day's 00:00.
        let india = |_| 5 * 3600 + 1800;
        assert_eq!(local_day_hour(ms(2026, 12, 13, 18, 29), &india).1, 23);
        let (d, h) = local_day_hour(ms(2026, 12, 13, 18, 30), &india);
        assert_eq!((day_key(d), h), ("2026-12-14".into(), 0));
    }

    #[test]
    fn utc_month_boundary() {
        let plus2 = |_| 7200;
        let t = ms(2026, 11, 30, 23, 30);
        assert_eq!(utc_month(t), "2026-11");
        assert_eq!(day_key(local_day(t, &plus2)), "2026-12-01");
    }

    #[test]
    fn days_and_months_parse() {
        let d = parse_day("2026-12-13").unwrap();
        assert_eq!(day_key(d), "2026-12-13");
        assert_eq!(ui_day(d), "2026/12/13");
        assert_eq!(month_of(d), "2026-12");
        assert_eq!(month_of(next_month(parse_month("2026-12").unwrap())), "2027-01");
        assert_eq!(month_of(prev_month(parse_month("2026-01").unwrap())), "2025-12");
        assert!(parse_day("2026-13-01").is_none());
    }
}
