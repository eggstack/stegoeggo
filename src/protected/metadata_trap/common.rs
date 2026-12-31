pub(super) fn is_leap_year(year: i32) -> bool {
    crate::types::LegalMetadata::is_leap_year(year.unsigned_abs())
}

pub(super) fn date_parts_from_secs(now: u64) -> (i32, usize, u64, u64) {
    let mut remaining_days = now / 86400;
    let mut year = 1970i32;

    loop {
        let year_days: u64 = if is_leap_year(year) { 366 } else { 365 };
        if remaining_days < year_days {
            break;
        }
        remaining_days -= year_days;
        let Some(next_year) = year.checked_add(1) else {
            break;
        };
        year = next_year;
    }

    let mut month = 1usize;
    while let Some(days_in_month) =
        crate::types::LegalMetadata::days_in_month(year as u32, month as u32)
    {
        let days_in_month = u64::from(days_in_month);
        if remaining_days < days_in_month {
            break;
        }
        remaining_days -= days_in_month;
        month += 1;
    }

    (year, month, remaining_days + 1, now % 86400)
}

#[cfg(test)]
pub(super) fn current_date_parts() -> (i32, usize, u64, u64) {
    let now = current_unix_seconds().unwrap_or_default();
    date_parts_from_secs(now)
}

pub(super) fn current_unix_seconds() -> Option<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .ok()
}

pub(super) fn unix_seconds_from_timestamp(value: &str) -> Option<u64> {
    let parsed =
        crate::types::LegalMetadata::parse_timestamp_components("timestamp", value).ok()?;
    let year = i64::from(parsed.year);
    let month = i64::from(parsed.month);
    let day = i64::from(parsed.day);
    let hour = i64::from(parsed.hour);
    let minute = i64::from(parsed.minute);
    let second = i64::from(parsed.second);

    let adjusted_year = year - i64::from(month <= 2);
    let era = if adjusted_year >= 0 {
        adjusted_year / 400
    } else {
        (adjusted_year - 399) / 400
    };
    let year_of_era = adjusted_year - era * 400;
    let month_prime = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days_since_epoch = era * 146097 + day_of_era - 719468;
    let seconds =
        days_since_epoch * 86400 + hour * 3600 + minute * 60 + second - parsed.offset_seconds;
    Some(seconds.max(0) as u64)
}

#[cfg(test)]
pub(super) fn timestamp_iso8601_from_secs(secs: u64) -> String {
    let (year, month, day, day_secs) = date_parts_from_secs(secs);
    let hours = day_secs / 3600;
    let minutes = (day_secs % 3600) / 60;
    let seconds = day_secs % 60;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, month, day, hours, minutes, seconds
    )
}

#[cfg(test)]
pub(super) fn current_date_iso() -> String {
    let (year, month, day, _) = current_date_parts();
    format!("{:04}-{:02}-{:02}", year, month, day)
}

pub(crate) fn current_timestamp_iso8601() -> Option<String> {
    let secs = current_unix_seconds()?;
    let (year, month, day, day_secs) = date_parts_from_secs(secs);
    let hours = day_secs / 3600;
    let minutes = (day_secs % 3600) / 60;
    let seconds = day_secs % 60;

    Some(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, month, day, hours, minutes, seconds
    ))
}

#[cfg(test)]
mod tests {
    use super::{timestamp_iso8601_from_secs, unix_seconds_from_timestamp};

    #[test]
    fn unix_timestamp_conversion_matches_supported_notice_formats() {
        assert_eq!(unix_seconds_from_timestamp("1970-01-01"), Some(0));
        assert_eq!(
            unix_seconds_from_timestamp("2025-01-01T00:00:00Z"),
            Some(1_735_689_600)
        );
        assert_eq!(
            unix_seconds_from_timestamp("2025-01-01T05:30:00+05:30"),
            Some(1_735_689_600)
        );
        assert_eq!(unix_seconds_from_timestamp("not-a-timestamp"), None);
    }

    #[test]
    fn unix_timestamp_conversion_handles_leap_days_and_offsets() {
        assert_eq!(
            unix_seconds_from_timestamp("2000-02-29T00:00:00Z"),
            Some(951_782_400)
        );
        assert_eq!(
            unix_seconds_from_timestamp("2024-02-29T00:00:00Z"),
            Some(1_709_164_800)
        );
        assert_eq!(
            unix_seconds_from_timestamp("2024-02-29T05:30:00-05:30"),
            Some(1_709_204_400)
        );
        assert_eq!(
            unix_seconds_from_timestamp("2024-02-29T08:00:00+05:30"),
            Some(1_709_173_800)
        );
        assert_eq!(
            unix_seconds_from_timestamp("2024-02-29T00:00:00+00:00"),
            Some(1_709_164_800)
        );
    }

    #[test]
    fn unix_timestamp_conversion_rejects_invalid_dates_and_separators() {
        for value in [
            "1900-02-29",
            "2023-02-29T00:00:00Z",
            "2024-02-30",
            "2024/02/29",
            "2024-02-29 00:00:00Z",
            "2024-02-29T00:00:00+0530",
            "2024-02-29T00:00:00+24:00",
        ] {
            assert_eq!(unix_seconds_from_timestamp(value), None, "{value}");
        }
    }

    #[test]
    fn timestamp_roundtrips_through_iso8601_formatter() {
        for (secs, expected) in [
            (0u64, "1970-01-01T00:00:00Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_709_164_800, "2024-02-29T00:00:00Z"),
        ] {
            let formatted = timestamp_iso8601_from_secs(secs);
            assert_eq!(formatted, expected);
            assert_eq!(unix_seconds_from_timestamp(&formatted), Some(secs));
        }
    }
}
