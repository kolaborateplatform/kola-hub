//! Reading numbers and dates out of cells. Nothing here guesses: unreadable text gives `None`.
//!
//! Only the plain shapes that Clean writes are read: `-12.5` and `2026-11-13`. A cell such as
//! `1,200` or `12/11/2026` is reported to the person, who can clean the table first.

/// What one cell holds, as far as arithmetic is concerned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Cell {
    /// Nothing, or only spaces.
    Empty,
    /// A plain number.
    Number(f64),
    /// Anything else.
    Text,
}

pub(crate) fn classify(text: &str) -> Cell {
    let t = text.trim();
    if t.is_empty() {
        return Cell::Empty;
    }
    match parse_number(t) {
        Some(n) => Cell::Number(n),
        None => Cell::Text,
    }
}

pub(crate) fn parse_number(t: &str) -> Option<f64> {
    let digits = t.strip_prefix('-').unwrap_or(t);
    let (whole, frac) = match digits.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (digits, None),
    };
    let plain = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || !plain(whole) || frac.is_some_and(|f| f.is_empty() || !plain(f)) {
        return None;
    }
    t.parse::<f64>().ok().filter(|n| n.is_finite())
}

/// A calendar date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Date {
    pub year: u32,
    pub month: u32,
    pub day: u32,
}

fn is_leap(year: u32) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Reads exactly `YYYY-MM-DD` for a real day from year 1000 on.
pub(crate) fn parse_iso_date(text: &str) -> Option<Date> {
    let b = text.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| -> Option<u32> {
        let part = b.get(r)?;
        if !part.iter().all(u8::is_ascii_digit) {
            return None;
        }
        part.iter()
            .try_fold(0u32, |n, d| Some(n * 10 + u32::from(d - b'0')))
    };
    let (year, month, day) = (digits(0..4)?, digits(5..7)?, digits(8..10)?);
    let ok =
        year >= 1000 && (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month);
    ok.then_some(Date { year, month, day })
}

/// Monday is 1 and Sunday is 7.
fn iso_weekday(d: Date) -> i64 {
    const OFFSET: [i64; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = i64::from(d.year) - i64::from(d.month < 3);
    let w = (y + y / 4 - y / 100 + y / 400 + OFFSET[d.month as usize - 1] + i64::from(d.day)) % 7;
    if w == 0 { 7 } else { w }
}

fn ordinal(d: Date) -> i64 {
    let before: u32 = (1..d.month).map(|m| days_in_month(d.year, m)).sum();
    i64::from(before + d.day)
}

fn weeks_in_year(year: i64) -> i64 {
    let p = |y: i64| (y + y / 4 - y / 100 + y / 400) % 7;
    if p(year) == 4 || p(year - 1) == 3 {
        53
    } else {
        52
    }
}

/// The ISO week a date falls in, as `(week year, week number)`. Weeks start on Monday and the
/// first week of a year is the one holding its first Thursday, so early January can belong to the
/// year before.
pub(crate) fn iso_week(d: Date) -> (u32, u32) {
    let year = i64::from(d.year);
    let week = (ordinal(d) - iso_weekday(d) + 10) / 7;
    let (y, w) = if week < 1 {
        (year - 1, weeks_in_year(year - 1))
    } else if week > weeks_in_year(year) {
        (year + 1, 1)
    } else {
        (year, week)
    };
    (y as u32, w as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_plain_only() {
        assert_eq!(classify("12.5"), Cell::Number(12.5));
        assert_eq!(classify(" -3 "), Cell::Number(-3.0));
        assert_eq!(classify(""), Cell::Empty);
        assert_eq!(classify("  "), Cell::Empty);
        for bad in [
            "1,200", "abc", "1e5", "+4", ".5", "5.", "--1", "NaN", "inf", "12 km",
        ] {
            assert_eq!(classify(bad), Cell::Text, "{bad}");
        }
        assert_eq!(classify(&"9".repeat(400)), Cell::Text);
    }

    #[test]
    fn dates_need_a_real_day() {
        assert!(parse_iso_date("2028-02-29").is_some());
        for bad in [
            "2027-02-29",
            "2026-13-01",
            "2026-00-10",
            "26-01-01",
            "2026/01/01",
            "0999-01-01",
            "2026-01-1x",
            "",
        ] {
            assert_eq!(parse_iso_date(bad), None, "{bad}");
        }
    }

    #[test]
    fn iso_weeks_cross_year_ends() {
        let wk = |s: &str| iso_week(parse_iso_date(s).unwrap());
        assert_eq!(wk("2026-01-01"), (2026, 1));
        assert_eq!(wk("2025-12-29"), (2026, 1));
        assert_eq!(wk("2027-01-01"), (2026, 53));
        assert_eq!(wk("2027-01-04"), (2027, 1));
        assert_eq!(wk("2021-01-03"), (2020, 53));
        assert_eq!(wk("2024-12-30"), (2025, 1));
        assert_eq!(wk("2026-11-29"), (2026, 48));
    }
}
