//! Human-readable text for sizes and dates. Pure functions, unit-tested.

use std::time::SystemTime;

const KIB: u64 = 1024;
const MIB: u64 = KIB * 1024;
const GIB: u64 = MIB * 1024;
const TIB: u64 = GIB * 1024;

/// Formats a byte count with binary units, e.g. `512 B`, `1.5 KB`, `2.0 GB`.
pub fn format_size(bytes: u64) -> String {
    if bytes < KIB {
        return format!("{bytes} B");
    }
    // Units from smallest to largest, so the index can move up when rounding overflows.
    const UNITS: [(u64, &str); 4] = [(KIB, "KB"), (MIB, "MB"), (GIB, "GB"), (TIB, "TB")];
    let mut index = 0;
    while index + 1 < UNITS.len() && bytes >= UNITS[index + 1].0 {
        index += 1;
    }
    let mut value = bytes as f64 / UNITS[index].0 as f64;
    // 1023.96 KB would print as "1024.0 KB", so show it in the next unit instead.
    if (value * 10.0).round() >= 10_240.0 && index + 1 < UNITS.len() {
        index += 1;
        value = bytes as f64 / UNITS[index].0 as f64;
    }
    format!("{value:.1} {}", UNITS[index].1)
}

/// Formats a modification time as `YYYY-MM-DD HH:MM UTC`. `None` gives an em dash.
pub fn format_timestamp(time: Option<SystemTime>) -> String {
    let Some(time) = time else {
        return "—".to_string();
    };
    // Times before 1970 are not shown; they are rare and would need signed arithmetic.
    let Ok(since_epoch) = time.duration_since(SystemTime::UNIX_EPOCH) else {
        return "—".to_string();
    };
    let secs = since_epoch.as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let seconds_of_day = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = seconds_of_day / 3600;
    let minute = (seconds_of_day % 3600) / 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

/// Converts days since 1970-01-01 to a (year, month, day) civil date.
/// Algorithm by Howard Hinnant (public domain), chosen to avoid a date crate dependency.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097; // 0..=146096
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153; // March = 0
    let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn sizes_use_binary_units() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1024), "1.0 KB");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(5 * MIB), "5.0 MB");
        assert_eq!(format_size(2 * GIB), "2.0 GB");
    }

    #[test]
    fn rounding_to_1024_moves_to_the_next_unit() {
        assert_eq!(format_size(1_048_575), "1.0 MB");
        assert_eq!(format_size(1_048_000), "1023.4 KB");
    }

    #[test]
    fn epoch_and_known_timestamps() {
        assert_eq!(
            format_timestamp(Some(SystemTime::UNIX_EPOCH)),
            "1970-01-01 00:00 UTC"
        );
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        assert_eq!(format_timestamp(Some(t)), "2023-11-14 22:13 UTC");
        // 2000-02-29 is a leap day.
        let leap = SystemTime::UNIX_EPOCH + Duration::from_secs(951_782_400);
        assert_eq!(format_timestamp(Some(leap)), "2000-02-29 00:00 UTC");
    }

    #[test]
    fn missing_or_pre_epoch_time_is_a_dash() {
        assert_eq!(format_timestamp(None), "—");
        let before = SystemTime::UNIX_EPOCH - Duration::from_secs(10);
        assert_eq!(format_timestamp(Some(before)), "—");
    }
}
