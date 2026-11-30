//! Wall-clock seconds, in one place.

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The start of the local day that `at` falls in, in seconds since 1970, from this Mac's time zone.
pub fn local_day_start(at: u64) -> u64 {
    let t = at as libc::time_t;
    // SAFETY: localtime_r and mktime read and write only the values given here.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return at - at % 86_400;
        }
        tm.tm_hour = 0;
        tm.tm_min = 0;
        tm.tm_sec = 0;
        tm.tm_isdst = -1;
        let start = libc::mktime(&mut tm);
        if start < 0 {
            at - at % 86_400
        } else {
            start as u64
        }
    }
}

/// The local date of `at` in words, such as "Friday, November 27, 2026", from this Mac's time zone. Each step is told
/// it, so a plan can give real dates (the launch-plan run of November 27, 2026 could only say "days 1-3").
pub fn date_words(at: u64) -> String {
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let t = at as libc::time_t;
    // SAFETY: localtime_r writes only the value given here.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return String::new();
        }
        tm
    };
    let (Some(day), Some(month)) = (
        DAYS.get(tm.tm_wday as usize),
        MONTHS.get(tm.tm_mon as usize),
    ) else {
        return String::new();
    };
    format!("{day}, {month} {}, {}", tm.tm_mday, tm.tm_year + 1900)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_date_is_written_in_words_in_local_time() {
        // Noon UTC is the same calendar day in every time zone from UTC-11 to UTC+11.
        assert_eq!(
            super::date_words(1_795_780_800),
            "Friday, November 27, 2026"
        );
        assert_eq!(super::date_words(1_798_804_800), "Friday, January 1, 2027");
    }

    #[test]
    fn the_local_day_starts_within_a_day_before_now() {
        let now = super::now();
        let start = super::local_day_start(now);
        assert!(
            start <= now && now - start < 86_400 + 3_600,
            "{start} {now}"
        );
        assert_eq!(super::local_day_start(start + 60), start);
    }
}
