use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SECONDS_PER_DAY: u64 = 86_400;
const EPOCH_SHIFT_DAYS: i64 = 719_468;
const DAYS_PER_ERA: i64 = 146_097;
const YEARS_PER_ERA: i64 = 400;
const DAYS_PER_YEAR: i64 = 365;
const DAYS_PER_4_YEARS: i64 = 1_460;
const DAYS_PER_CENTURY: i64 = 36_524;
const DAYS_PER_ERA_MINUS_ONE: i64 = 146_096;
const MARCH_BASED_MONTH_SPAN: i64 = 153;
const MARCH_BASED_MONTH_SCALE: i64 = 5;
const MARCH_BASED_MONTH_BIAS: i64 = 2;
const MARCH_BASED_MONTHS_BEFORE_NEW_YEAR: i64 = 10;
const MARCH_BASED_FIRST_MONTH: i64 = 3;
const MONTHS_PER_YEAR_MINUS_MARCH_SHIFT: i64 = 9;
const LAST_JANUARY_FEBRUARY_MONTH: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CivilDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl CivilDate {
    pub fn new(year: i32, month: u32, day: u32) -> Option<Self> {
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        Some(Self { year, month, day })
    }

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

    pub fn from_system_time(time: SystemTime) -> Option<Self> {
        let days = match time.duration_since(UNIX_EPOCH) {
            Ok(after) => i64::try_from(after.as_secs() / SECONDS_PER_DAY).ok()?,
            Err(before) => {
                let back = before.duration();
                let whole = back.as_secs() / SECONDS_PER_DAY;
                let partial = back != Duration::from_secs(whole * SECONDS_PER_DAY);
                -i64::try_from(whole).ok()? - i64::from(partial)
            }
        };
        Self::from_days_since_epoch(days)
    }

    pub fn from_days_since_epoch(days: i64) -> Option<Self> {
        let z = days.checked_add(EPOCH_SHIFT_DAYS)?;
        let era = z.div_euclid(DAYS_PER_ERA);
        let day_of_era = z.rem_euclid(DAYS_PER_ERA);
        let year_of_era = (day_of_era - day_of_era / DAYS_PER_4_YEARS
            + day_of_era / DAYS_PER_CENTURY
            - day_of_era / DAYS_PER_ERA_MINUS_ONE)
            / DAYS_PER_YEAR;
        let day_of_year =
            day_of_era - (DAYS_PER_YEAR * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_index = (MARCH_BASED_MONTH_SCALE * day_of_year + MARCH_BASED_MONTH_BIAS)
            / MARCH_BASED_MONTH_SPAN;
        let day = u32::try_from(
            day_of_year
                - (MARCH_BASED_MONTH_SPAN * month_index + MARCH_BASED_MONTH_BIAS)
                    / MARCH_BASED_MONTH_SCALE
                + 1,
        )
        .ok()?;
        let month = u32::try_from(if month_index < MARCH_BASED_MONTHS_BEFORE_NEW_YEAR {
            month_index + MARCH_BASED_FIRST_MONTH
        } else {
            month_index - MONTHS_PER_YEAR_MINUS_MARCH_SHIFT
        })
        .ok()?;
        let year = i32::try_from(
            year_of_era + era * YEARS_PER_ERA + i64::from(month <= LAST_JANUARY_FEBRUARY_MONTH),
        )
        .ok()?;
        Self::new(year, month, day)
    }
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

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
