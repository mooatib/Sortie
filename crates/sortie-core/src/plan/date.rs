//! A calendar date in UTC, parsed from EXIF text or a file time. Hand-written so the core
//! needs no date crate.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A proleptic Gregorian date. The fields are always a real calendar day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CivilDate {
    /// Year, for example 2026.
    pub year: i32,
    /// Month, 1 to 12.
    pub month: u32,
    /// Day of the month, 1 to 31.
    pub day: u32,
}

impl CivilDate {
    /// A date, or `None` if `month` or `day` does not exist in that year.
    pub fn new(year: i32, month: u32, day: u32) -> Option<Self> {
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        Some(Self { year, month, day })
    }

    /// Reads the date part of an EXIF time such as `2024:03:09 14:30:00`. Anything that is not
    /// a real date (`0000:00:00`, garbage, too short) gives `None`.
    pub fn from_exif(text: &str) -> Option<Self> {
        let date = text.trim().get(..10)?;
        let mut parts = date.split(':');
        let year: i32 = parts.next()?.parse().ok()?;
        let month: u32 = parts.next()?.parse().ok()?;
        let day: u32 = parts.next()?.parse().ok()?;
        if parts.next().is_some() || year < 1 {
            return None;
        }
        Self::new(year, month, day)
    }

    /// The UTC date of a file time. Times before 1970 work too.
    pub fn from_system_time(time: SystemTime) -> Option<Self> {
        let days = match time.duration_since(UNIX_EPOCH) {
            Ok(after) => i64::try_from(after.as_secs() / 86_400).ok()?,
            // Before 1970: the error carries how far before. Round towards the earlier day.
            Err(before) => {
                let back = before.duration();
                let whole = back.as_secs() / 86_400;
                let partial = back != Duration::from_secs(whole * 86_400);
                -i64::try_from(whole).ok()? - i64::from(partial)
            }
        };
        Self::from_days_since_epoch(days)
    }

    /// The date `days` after 1970-01-01 (Howard Hinnant's `civil_from_days`).
    pub fn from_days_since_epoch(days: i64) -> Option<Self> {
        let z = days.checked_add(719_468)?;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097); // day of era, 0..146096
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = u32::try_from(doy - (153 * mp + 2) / 5 + 1).ok()?;
        let month = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).ok()?;
        let year = i32::try_from(yoe + era * 400 + i64::from(month <= 2)).ok()?;
        Self::new(year, month, day)
    }
}

/// True in Gregorian leap years.
fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Days in `month` (1 to 12) of `year`.
fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: i64) -> Option<CivilDate> {
        let time = if secs >= 0 {
            UNIX_EPOCH + Duration::from_secs(secs.unsigned_abs())
        } else {
            UNIX_EPOCH - Duration::from_secs(secs.unsigned_abs())
        };
        CivilDate::from_system_time(time)
    }

    fn d(year: i32, month: u32, day: u32) -> Option<CivilDate> {
        Some(CivilDate { year, month, day })
    }

    #[test]
    fn exif_parses_the_date_part() {
        assert_eq!(CivilDate::from_exif("2024:03:09 14:30:00"), d(2024, 3, 9));
        assert_eq!(CivilDate::from_exif("  2024:03:09 "), d(2024, 3, 9));
        assert_eq!(CivilDate::from_exif("2024:03:09"), d(2024, 3, 9));
    }

    #[test]
    fn exif_rejects_invalid_values() {
        for bad in [
            "",
            "0000:00:00 00:00:00",
            "2024:13:01 00:00:00",
            "2024:02:30 00:00:00",
            "2023:02:29 00:00:00",
            "2024-03-09 10:00:00",
            "not a date at all",
            "2024:03",
            "2024:03:0",
        ] {
            assert_eq!(CivilDate::from_exif(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn exif_accepts_leap_day_only_in_leap_years() {
        assert_eq!(CivilDate::from_exif("2024:02:29 00:00:00"), d(2024, 2, 29));
        assert_eq!(CivilDate::from_exif("2000:02:29 00:00:00"), d(2000, 2, 29));
        assert_eq!(CivilDate::from_exif("1900:02:29 00:00:00"), None);
    }

    #[test]
    fn epoch_is_1970_01_01() {
        assert_eq!(at(0), d(1970, 1, 1));
        assert_eq!(at(86_399), d(1970, 1, 1));
        assert_eq!(at(86_400), d(1970, 1, 2));
    }

    #[test]
    fn known_timestamps_convert() {
        assert_eq!(at(951_782_400), d(2000, 2, 29));
        assert_eq!(at(1_709_164_800), d(2024, 2, 29));
        assert_eq!(at(1_709_251_199), d(2024, 2, 29));
        assert_eq!(at(1_709_251_200), d(2024, 3, 1));
        assert_eq!(at(4_102_444_800), d(2100, 1, 1));
    }

    #[test]
    fn before_1970_rounds_to_the_earlier_day() {
        assert_eq!(at(-1), d(1969, 12, 31));
        assert_eq!(at(-86_400), d(1969, 12, 31));
        assert_eq!(at(-86_401), d(1969, 12, 30));
        assert_eq!(at(-2_208_988_800), d(1900, 1, 1));
    }

    #[test]
    fn days_since_epoch_round_trips_over_a_long_range() {
        let mut previous = CivilDate::from_days_since_epoch(-800_000);
        for days in -799_999..800_000 {
            let date = CivilDate::from_days_since_epoch(days);
            assert!(date.is_some());
            assert!(date > previous, "day {days} must come after the one before");
            previous = date;
        }
    }
}
