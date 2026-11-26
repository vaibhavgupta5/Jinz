use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use chrono_tz::{Asia::Kolkata, Tz};

pub const IST: Tz = Kolkata;

/// Convert a UTC instant to IST.
pub fn to_ist(t: DateTime<Utc>) -> DateTime<Tz> {
    t.with_timezone(&IST)
}

/// Start of the given IST calendar day, as UTC.
pub fn ist_day_start(day: NaiveDate) -> DateTime<Utc> {
    IST.from_local_datetime(&day.and_hms_opt(0, 0, 0).expect("valid time"))
        .single()
        .expect("IST has no DST gaps")
        .with_timezone(&Utc)
}

/// The IST calendar day containing this instant.
pub fn ist_day_of(t: DateTime<Utc>) -> NaiveDate {
    to_ist(t).date_naive()
}

/// Start and end (exclusive) of the IST day containing `t`, as UTC.
pub fn ist_day_bounds(t: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>) {
    let start = ist_day_start(ist_day_of(t));
    (start, start + Duration::days(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_utc_is_next_day_in_ist() {
        // 20:00 UTC on 1 Jan is 01:30 IST on 2 Jan.
        let t = Utc.with_ymd_and_hms(2026, 1, 1, 20, 0, 0).unwrap();
        assert_eq!(ist_day_of(t), NaiveDate::from_ymd_opt(2026, 1, 2).unwrap());
    }

    #[test]
    fn day_bounds_are_24h_and_start_at_ist_midnight() {
        let t = Utc.with_ymd_and_hms(2026, 3, 10, 12, 0, 0).unwrap();
        let (s, e) = ist_day_bounds(t);
        assert_eq!(e - s, Duration::hours(24));
        assert_eq!(s, Utc.with_ymd_and_hms(2026, 3, 9, 18, 30, 0).unwrap());
    }
}
