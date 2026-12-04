//! Reading numbers and dates out of cells. Nothing here guesses: unreadable text gives `None`.
//!
//! The shapes come from Clean's readers (`kh_clean::parse_number`, `kh_clean::parse_date`), so
//! `1,200`, `UGX 1200` and `12 Nov 2026` read the same way here as there. A date such as
//! `03/12/2026` fits both day first and month first. It is read only when other cells in the same
//! column settle the order, and is otherwise counted as ambiguous.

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
    kh_clean::parse_number(t)?
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

/// How a comma could be read in one cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommaShape {
    /// Only a decimal mark fits, as in `12,50`. Read as thousands it is not a number.
    Decimal,
    /// Both fit, as in `12,500`: twelve thousand five hundred, or twelve and a half.
    Either,
    /// Only thousands fit, as in `1,234,567` or `1,234.50`.
    Thousands,
}

fn comma_shape(cell: &str) -> Option<CommaShape> {
    if !cell.contains(',') {
        return None;
    }
    let as_is = kh_clean::parse_number(cell).is_some();
    let dotted = kh_clean::parse_number(&cell.replace(',', ".")).is_some();
    match (as_is, dotted) {
        (false, true) => Some(CommaShape::Decimal),
        (true, true) => Some(CommaShape::Either),
        (true, false) => Some(CommaShape::Thousands),
        (false, false) => None,
    }
}

/// Watches one number column for commas that may be decimal marks. It never changes how a cell is
/// read: `12,500` stays 12500 and `12,50` stays unreadable. It only says which cells to warn about.
///
/// A cell such as `12,50` can only be a decimal. A cell such as `1,234,567` can only be thousands.
/// A cell such as `12,500` fits both, so it is flagged only when the column shows decimal commas and
/// no thousands commas. A column of nothing but `3,500` is not flagged, as that is the usual form.
pub(crate) struct CommaWatch {
    decimal: bool,
    thousands: bool,
}

impl CommaWatch {
    pub(crate) fn for_column<'a>(cells: impl Iterator<Item = &'a str>) -> Self {
        let (mut decimal, mut thousands) = (false, false);
        for cell in cells {
            match comma_shape(cell) {
                Some(CommaShape::Decimal) => decimal = true,
                Some(CommaShape::Thousands) => thousands = true,
                _ => {}
            }
            if decimal && thousands {
                break;
            }
        }
        Self { decimal, thousands }
    }

    /// True when the comma in this cell may be a decimal mark.
    pub(crate) fn doubts(&self, cell: &str) -> bool {
        match comma_shape(cell) {
            Some(CommaShape::Decimal) => true,
            Some(CommaShape::Either) => self.decimal && !self.thousands,
            _ => false,
        }
    }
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

/// The result of reading one date cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Read {
    Empty,
    Date(Date),
    /// Fits day first and month first, and nothing in the column says which.
    Ambiguous,
    Unreadable,
}

/// Reads the dates of one column. The day and month order is taken from the column itself: a cell
/// such as `25/03/2026` can only be day first, `03/25/2026` only month first. If the column shows
/// both, or neither, cells that fit both orders stay ambiguous.
pub(crate) struct DateReader {
    day_first: Option<bool>,
}

impl DateReader {
    pub(crate) fn for_column<'a>(cells: impl Iterator<Item = &'a str>) -> Self {
        let (mut day, mut month) = (false, false);
        for cell in cells {
            let d = kh_clean::parse_date(cell, true);
            let m = kh_clean::parse_date(cell, false);
            match (d.is_some(), m.is_some()) {
                (true, false) => day = true,
                (false, true) => month = true,
                _ => {}
            }
            if day && month {
                break;
            }
        }
        Self {
            day_first: match (day, month) {
                (true, false) => Some(true),
                (false, true) => Some(false),
                _ => None,
            },
        }
    }

    pub(crate) fn read(&self, cell: &str) -> Read {
        if cell.trim().is_empty() {
            return Read::Empty;
        }
        let first = kh_clean::parse_date(cell, true);
        let second = kh_clean::parse_date(cell, false);
        let text = match (first, second) {
            (None, None) => return Read::Unreadable,
            (Some(a), Some(b)) if a != b => match self.day_first {
                Some(true) => a,
                Some(false) => b,
                None => return Read::Ambiguous,
            },
            (Some(a), _) | (_, Some(a)) => a,
        };
        parse_iso_date(&text).map_or(Read::Unreadable, Read::Date)
    }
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
    fn numbers_read_thousands_and_currency() {
        assert_eq!(classify("12.5"), Cell::Number(12.5));
        assert_eq!(classify(" -3 "), Cell::Number(-3.0));
        assert_eq!(classify("1,200"), Cell::Number(1200.0));
        assert_eq!(classify("UGX 3,500.50"), Cell::Number(3500.5));
        assert_eq!(classify(""), Cell::Empty);
        assert_eq!(classify("  "), Cell::Empty);
        for bad in [
            "1,2", "abc", "1e5", "+4", ".5", "5.", "--1", "NaN", "inf", "12 km", "Plot 12",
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

    fn doubts(column: &[&str], probe: &str) -> bool {
        CommaWatch::for_column(column.iter().copied()).doubts(probe)
    }

    #[test]
    fn decimal_commas_are_flagged_but_never_re_read() {
        // Parsing is unchanged.
        assert_eq!(classify("12,50"), Cell::Text);
        assert_eq!(classify("12,500"), Cell::Number(12500.0));
        // A cell that cannot be thousands is always flagged.
        assert!(doubts(&[], "12,50"));
        assert!(doubts(&[], "UGX 0,5"));
        // One that fits both is flagged only when the column shows decimal commas alone.
        assert!(!doubts(&[], "12,500"));
        assert!(!doubts(&["3,500", "4,200"], "3,500"));
        assert!(doubts(&["12,50", "12,500"], "12,500"));
        assert!(!doubts(&["12,50", "1,234,567", "12,500"], "12,500"));
        assert!(!doubts(&["12,50", "1,234.50", "12,500"], "12,500"));
        // Thousands, plain numbers and words are left alone.
        for ok in [
            "1,234,567",
            "1,234.50",
            "12.5",
            "12",
            "",
            "Plot 12,5",
            "1.234,50",
        ] {
            assert!(!doubts(&["12,50"], ok), "{ok}");
        }
    }

    fn read_in(column: &[&str], probe: &str) -> Read {
        DateReader::for_column(column.iter().copied()).read(probe)
    }

    fn ymd(year: u32, month: u32, day: u32) -> Read {
        Read::Date(Date { year, month, day })
    }

    #[test]
    fn common_date_shapes_read() {
        assert_eq!(read_in(&[], "13 Nov 2026"), ymd(2026, 11, 13));
        assert_eq!(read_in(&[], "Nov 13, 2026"), ymd(2026, 11, 13));
        assert_eq!(read_in(&[], "2026-11-13"), ymd(2026, 11, 13));
        assert_eq!(read_in(&[], "13/11/2026"), ymd(2026, 11, 13));
        assert_eq!(read_in(&[], "05/05/2026"), ymd(2026, 5, 5));
        assert_eq!(read_in(&[], "14-Nov"), Read::Unreadable);
        assert_eq!(read_in(&[], "  "), Read::Empty);
    }

    #[test]
    fn day_month_order_is_never_guessed() {
        assert_eq!(read_in(&["03/12/2026"], "03/12/2026"), Read::Ambiguous);
        let day_first = ["25/03/2026", "03/12/2026"];
        assert_eq!(read_in(&day_first, "03/12/2026"), ymd(2026, 12, 3));
        let month_first = ["03/25/2026", "03/12/2026"];
        assert_eq!(read_in(&month_first, "03/12/2026"), ymd(2026, 3, 12));
        let both = ["25/03/2026", "03/25/2026", "03/12/2026"];
        assert_eq!(read_in(&both, "03/12/2026"), Read::Ambiguous);
        assert_eq!(read_in(&both, "25/03/2026"), ymd(2026, 3, 25));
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
