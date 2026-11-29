//! Turning a table of text cells into a sheet, and dates to and from spreadsheet serials.

use kh_core::Table;

use crate::xlsx_write::{WriteCell, WriteFormat, WriteSheet, WriteValue};

/// Days from 1899-12-30, the spreadsheet epoch, to 1970-01-01.
const EPOCH_OFFSET_DAYS: i64 = 25_569;
/// Dates before this year sit on the wrong side of Excel's invented 29 February 1900.
const FIRST_YEAR: i64 = 1901;
const LAST_YEAR: i64 = 9999;
/// A double holds this many digits exactly.
const EXACT_DIGITS: usize = 15;

/// A sheet from a table, header first with the first row kept in view. A cell becomes a number
/// only when writing it back gives the same text, so `007`, `1.50`, `+5` and long digit strings
/// such as card or phone numbers stay text. A cell that is exactly `YYYY-MM-DD` becomes a date.
pub fn sheet_from_table(name: &str, table: &Table) -> WriteSheet {
    let columns = table.column_count();
    let mut rows = Vec::with_capacity(table.row_count() + 1);
    rows.push(
        table
            .column_names()
            .iter()
            .map(|n| WriteCell::text(n.clone()))
            .collect(),
    );
    for r in 0..table.row_count() {
        rows.push(
            (0..columns)
                .map(|c| typed(table.cell(r, c).unwrap_or("")))
                .collect(),
        );
    }
    WriteSheet {
        name: name.to_owned(),
        rows,
        widths: Vec::new(),
        freeze_header: true,
    }
}

fn typed(text: &str) -> WriteCell {
    if text.is_empty() {
        return WriteCell::empty();
    }
    if let Some(n) = exact_number(text) {
        return WriteCell::number(n);
    }
    if let Some(serial) = iso_to_serial(text) {
        return WriteCell::new(WriteValue::Date(serial)).with_format(WriteFormat::Date);
    }
    WriteCell::text(text)
}

fn exact_number(text: &str) -> Option<f64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let plain = !whole.is_empty()
        && whole.bytes().all(|b| b.is_ascii_digit())
        && fraction.bytes().all(|b| b.is_ascii_digit())
        && (digits.contains('.') == !fraction.is_empty());
    let no_padding = whole == "0" || !whole.starts_with('0');
    if !plain || !no_padding || whole.len() + fraction.len() > EXACT_DIGITS {
        return None;
    }
    let n: f64 = text.parse().ok()?;
    // Rust prints the shortest text that reads back as n, so a match means nothing was lost.
    (n.is_finite() && n.to_string() == text).then_some(n)
}

/// `YYYY-MM-DD` as a serial number. `None` unless it is a real date.
pub(crate) fn iso_to_serial(text: &str) -> Option<f64> {
    let b = text.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let num = |s: &str| -> Option<i64> {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse().ok())?
    };
    let (y, m, d) = (num(&text[..4])?, num(&text[5..7])?, num(&text[8..])?);
    if !(FIRST_YEAR..=LAST_YEAR).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let longest = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=longest).contains(&d) {
        return None;
    }
    Some((days_from_civil(y, m, d) + EPOCH_OFFSET_DAYS) as f64)
}

/// A serial number as `YYYY-MM-DD`, for chart labels.
pub(crate) fn serial_to_iso(serial: f64) -> Option<String> {
    if !(0.0..2_958_466.0).contains(&serial) {
        return None;
    }
    let (y, m, d) = civil_from_days(serial.floor() as i64 - EPOCH_OFFSET_DAYS);
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}
