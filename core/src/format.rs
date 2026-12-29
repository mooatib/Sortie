use std::time::SystemTime;

use crate::plan::CivilDate;

const SECONDS_PER_MINUTE: i64 = 60;
const SECONDS_PER_HOUR: i64 = 60 * SECONDS_PER_MINUTE;
const SECONDS_PER_DAY: i64 = 24 * SECONDS_PER_HOUR;

const KIB: u64 = 1024;
const MIB: u64 = KIB * 1024;
const GIB: u64 = MIB * 1024;
const TIB: u64 = GIB * 1024;

pub fn format_size(bytes: u64) -> String {
    if bytes < KIB {
        return format!("{bytes} B");
    }
    const UNITS: [(u64, &str); 4] = [(KIB, "KB"), (MIB, "MB"), (GIB, "GB"), (TIB, "TB")];
    let mut index = 0;
    while index + 1 < UNITS.len() && bytes >= UNITS[index + 1].0 {
        index += 1;
    }
    let mut value = bytes as f64 / UNITS[index].0 as f64;
    if (value * 10.0).round() >= 10_240.0 && index + 1 < UNITS.len() {
        index += 1;
        value = bytes as f64 / UNITS[index].0 as f64;
    }
    format!("{value:.1} {}", UNITS[index].1)
}

pub fn format_timestamp(time: Option<SystemTime>) -> String {
    let Some(time) = time else {
        return "—".to_string();
    };
    let Ok(since_epoch) = time.duration_since(SystemTime::UNIX_EPOCH) else {
        return "—".to_string();
    };
    let secs = since_epoch.as_secs() as i64;
    let days = secs.div_euclid(SECONDS_PER_DAY);
    let seconds_of_day = secs.rem_euclid(SECONDS_PER_DAY);
    let Some(CivilDate { year, month, day }) = CivilDate::from_days_since_epoch(days) else {
        return "—".to_string();
    };
    let hour = seconds_of_day / SECONDS_PER_HOUR;
    let minute = (seconds_of_day % SECONDS_PER_HOUR) / SECONDS_PER_MINUTE;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

pub fn format_capture_time(exif: &str) -> String {
    match exif.split_once(' ') {
        Some((date, time)) => {
            let minutes = time.rsplit_once(':').map_or(time, |(minutes, _)| minutes);
            format!("{} {minutes}", date.replace(':', "-"))
        }
        None => exif.replace(':', "-"),
    }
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
        let leap = SystemTime::UNIX_EPOCH + Duration::from_secs(951_782_400);
        assert_eq!(format_timestamp(Some(leap)), "2000-02-29 00:00 UTC");
    }

    #[test]
    fn missing_or_pre_epoch_time_is_a_dash() {
        assert_eq!(format_timestamp(None), "—");
        let before = SystemTime::UNIX_EPOCH - Duration::from_secs(10);
        assert_eq!(format_timestamp(Some(before)), "—");
    }

    #[test]
    fn capture_time_drops_seconds_and_uses_dashes() {
        assert_eq!(
            format_capture_time("2026:10:09 17:14:08"),
            "2026-10-09 17:14"
        );
        assert_eq!(format_capture_time("2026:10:09"), "2026-10-09");
    }
}
