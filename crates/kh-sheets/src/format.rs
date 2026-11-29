//! Showing a value with its number format.

use kh_calc::Value;

use crate::model::{NumberFormat, ValueKind};

/// Most digits after the point a format may ask for.
pub(crate) const MAX_DECIMALS: u8 = 15;
/// Serial of 1900-03-01, the first day after Excel's invented leap day.
const FIRST_REAL_SERIAL: i64 = 61;
/// Days from 1899-12-30, the day serial 0 stands for, back from 1970-01-01.
const SERIAL_ZERO_FROM_UNIX: i64 = -25_569;
/// Largest serial that is a date (9999-12-31).
const LAST_SERIAL: f64 = 2_958_466.0;

pub(crate) fn kind(v: &Value) -> ValueKind {
    match v {
        Value::Empty => ValueKind::Empty,
        Value::Num(_) => ValueKind::Number,
        Value::Text(_) => ValueKind::Text,
        Value::Bool(_) => ValueKind::Bool,
        Value::Err(_) => ValueKind::Error,
    }
}

fn group(int_digits: &str) -> String {
    let mut out = String::with_capacity(int_digits.len() + int_digits.len() / 3);
    for (i, c) in int_digits.chars().enumerate() {
        if i > 0 && (int_digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn shows_digits(body: &str) -> bool {
    body.bytes().any(|b| b.is_ascii_digit() && b != b'0')
}

/// The digits of `n` without a sign, and whether the result is not zero.
fn fixed(n: f64, decimals: u8, thousands: bool) -> (String, bool) {
    let text = format!("{:.*}", usize::from(decimals.min(MAX_DECIMALS)), n.abs());
    let (int, frac) = text.split_once('.').unwrap_or((&text, ""));
    let int = if thousands {
        group(int)
    } else {
        int.to_string()
    };
    let body = if frac.is_empty() {
        int
    } else {
        format!("{int}.{frac}")
    };
    let nonzero = shows_digits(&body);
    (body, nonzero)
}

fn signed(n: f64, decimals: u8, thousands: bool) -> String {
    let (body, nonzero) = fixed(n, decimals, thousands);
    if n < 0.0 && nonzero {
        format!("-{body}")
    } else {
        body
    }
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn date_text(serial: f64) -> Option<String> {
    if !(1.0..LAST_SERIAL).contains(&serial) {
        return None;
    }
    let whole = serial.floor() as i64;
    let (y, m, d) = if whole < FIRST_REAL_SERIAL {
        // The sheet counts a 29 February 1900 that never happened; it is shown as the 28th.
        let day = whole.min(59);
        if day < 32 {
            (1900, 1, day)
        } else {
            (1900, 2, day - 31)
        }
    } else {
        civil_from_days(whole + SERIAL_ZERO_FROM_UNIX)
    };
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

/// The text a cell shows.
pub(crate) fn display(v: &Value, format: Option<&NumberFormat>) -> String {
    let (Value::Num(n), Some(fmt)) = (v, format) else {
        return v.to_string();
    };
    match fmt {
        NumberFormat::General => v.to_string(),
        NumberFormat::Number {
            decimals,
            thousands,
        } => signed(*n, *decimals, *thousands),
        NumberFormat::Percent { decimals } => format!("{}%", signed(n * 100.0, *decimals, false)),
        NumberFormat::Currency { code, decimals } => {
            let (body, nonzero) = fixed(*n, *decimals, true);
            let sign = if *n < 0.0 && nonzero { "-" } else { "" };
            format!("{sign}{code} {body}")
        }
        NumberFormat::Date => date_text(*n).unwrap_or_else(|| v.to_string()),
    }
}

/// Checks a format a caller asked for, and cleans the currency code.
pub(crate) fn clean(fmt: NumberFormat) -> Option<NumberFormat> {
    match fmt {
        NumberFormat::Currency { code, decimals } => {
            let code = code.trim().to_ascii_uppercase();
            let ok = (1..=8).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_uppercase());
            ok.then_some(NumberFormat::Currency {
                code,
                decimals: decimals.min(MAX_DECIMALS),
            })
        }
        NumberFormat::Number {
            decimals,
            thousands,
        } => Some(NumberFormat::Number {
            decimals: decimals.min(MAX_DECIMALS),
            thousands,
        }),
        NumberFormat::Percent { decimals } => Some(NumberFormat::Percent {
            decimals: decimals.min(MAX_DECIMALS),
        }),
        other => Some(other),
    }
}
