//! Human-readable time formatting.
//!
//! Ports the prototype's `fmtTime`, `fmtRange` and `fmtDur`, which match the
//! design export's `ft`, `fr` and `fd`. [`fmt_time`] renders a clock time,
//! [`fmt_range`] builds on it for a start and end, and [`fmt_dur`] renders a
//! length of time. All three take [`Minutes`] and return plain strings, so
//! the UI and any text export show times identically.

use crate::{Minutes, MINUTES_PER_DAY};

/// Formats minutes from midnight as a 12-hour clock time such as `7am` or
/// `7:05pm`. Values outside one day wrap (1860 is `7am`, -30 is `11:30pm`).
///
/// ```
/// use diurna_core::fmt_time;
///
/// assert_eq!(fmt_time(0), "12am");
/// assert_eq!(fmt_time(425), "7:05am");
/// assert_eq!(fmt_time(1860), "7am"); // 07:00 the next day
/// ```
pub fn fmt_time(m: Minutes) -> String {
    let m = m.rem_euclid(MINUTES_PER_DAY);
    let (h, mm) = (m / 60, m % 60);
    let suffix = if h < 12 { "am" } else { "pm" };
    let h12 = match h % 12 {
        0 => 12,
        n => n,
    };
    if mm == 0 {
        format!("{h12}{suffix}")
    } else {
        format!("{h12}:{mm:02}{suffix}")
    }
}

/// Formats a time range with an en dash, dropping the first am/pm suffix when
/// both ends share it: `7–7:50am`, `11:30am–1pm`. Each end is formatted with
/// [`fmt_time`], so an end past midnight wraps (`11:30pm–7am`).
///
/// ```
/// use diurna_core::fmt_range;
///
/// assert_eq!(fmt_range(420, 470), "7–7:50am");
/// assert_eq!(fmt_range(690, 780), "11:30am–1pm");
/// assert_eq!(fmt_range(1410, 1860), "11:30pm–7am");
/// ```
pub fn fmt_range(start: Minutes, end: Minutes) -> String {
    let a = fmt_time(start);
    let b = fmt_time(end);
    let a_short = if a[a.len() - 2..] == b[b.len() - 2..] {
        &a[..a.len() - 2]
    } else {
        &a
    };
    format!("{a_short}–{b}")
}

/// Formats a duration such as `45m`, `2h` or `1h 10m`. Negative durations
/// get a leading minus sign (U+2212), as in the prototype's drift display.
///
/// ```
/// use diurna_core::fmt_dur;
///
/// assert_eq!(fmt_dur(45), "45m");
/// assert_eq!(fmt_dur(70), "1h 10m");
/// assert_eq!(fmt_dur(-15), "−15m");
/// ```
pub fn fmt_dur(m: Minutes) -> String {
    let sign = if m < 0 { "−" } else { "" };
    let m = m.unsigned_abs();
    let (h, mm) = (m / 60, m % 60);
    match (h, mm) {
        (0, mm) => format!("{sign}{mm}m"),
        (h, 0) => format!("{sign}{h}h"),
        (h, mm) => format!("{sign}{h}h {mm}m"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_time_basic() {
        assert_eq!(fmt_time(0), "12am");
        assert_eq!(fmt_time(420), "7am");
        assert_eq!(fmt_time(425), "7:05am");
        assert_eq!(fmt_time(720), "12pm");
        assert_eq!(fmt_time(735), "12:15pm");
        assert_eq!(fmt_time(1410), "11:30pm");
    }

    #[test]
    fn fmt_time_wraps_outside_a_day() {
        assert_eq!(fmt_time(1860), "7am");
        assert_eq!(fmt_time(1440), "12am");
        assert_eq!(fmt_time(-30), "11:30pm");
    }

    #[test]
    fn fmt_range_shares_suffix() {
        assert_eq!(fmt_range(420, 470), "7–7:50am");
        assert_eq!(fmt_range(690, 780), "11:30am–1pm");
        assert_eq!(fmt_range(1410, 1860), "11:30pm–7am");
        assert_eq!(fmt_range(540, 600), "9–10am");
    }

    #[test]
    fn fmt_dur_basic() {
        assert_eq!(fmt_dur(0), "0m");
        assert_eq!(fmt_dur(45), "45m");
        assert_eq!(fmt_dur(60), "1h");
        assert_eq!(fmt_dur(70), "1h 10m");
        assert_eq!(fmt_dur(450), "7h 30m");
    }

    #[test]
    fn fmt_dur_negative() {
        assert_eq!(fmt_dur(-15), "−15m");
        assert_eq!(fmt_dur(-75), "−1h 15m");
    }
}
