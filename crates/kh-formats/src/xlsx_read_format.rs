//! Number formats of an Excel file, reduced to the few shapes Sheets can show and save.

/// Most digits after the point a format may ask for.
const MAX_DECIMALS: usize = 15;
/// Longest currency code kept.
const MAX_CODE_LEN: usize = 8;
/// Most characters of a format code that are looked at.
pub(crate) const MAX_CODE_CHARS: usize = 255;

/// How a number is shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum XlsxFormat {
    /// As the value is.
    #[default]
    General,
    /// `1,234.50`
    Number {
        /// Digits after the point.
        decimals: u8,
        /// Commas between thousands.
        thousands: bool,
    },
    /// `12.5%` for 0.125
    Percent {
        /// Digits after the point.
        decimals: u8,
    },
    /// `UGX 1,234`
    Currency {
        /// Currency letters, such as `UGX`.
        code: String,
        /// Digits after the point.
        decimals: u8,
    },
    /// A date, shown as year-month-day.
    Date,
}

/// What a style of the file means for Sheets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Style {
    pub format: XlsxFormat,
    /// False when the file asked for something Sheets shows differently.
    pub exact: bool,
}

impl Style {
    fn exact(format: XlsxFormat) -> Self {
        Self {
            format,
            exact: true,
        }
    }

    pub(crate) fn plain() -> Self {
        Self::exact(XlsxFormat::General)
    }

    fn unknown() -> Self {
        Self {
            format: XlsxFormat::General,
            exact: false,
        }
    }
}

fn number(decimals: u8, thousands: bool) -> Style {
    Style::exact(XlsxFormat::Number {
        decimals,
        thousands,
    })
}

/// The built-in format numbers Excel defines without a code in the file.
pub(crate) fn builtin(id: u32) -> Style {
    match id {
        0 | 49 => Style::plain(),
        1 => number(0, false),
        2 => number(2, false),
        3 | 37 | 38 => number(0, true),
        4 | 39 | 40 => number(2, true),
        9 => Style::exact(XlsxFormat::Percent { decimals: 0 }),
        10 => Style::exact(XlsxFormat::Percent { decimals: 2 }),
        14..=17 | 22 => Style {
            format: XlsxFormat::Date,
            exact: false,
        },
        _ => Style::unknown(),
    }
}

/// What a custom format code means. Only the first section counts.
pub(crate) fn from_code(code: &str) -> Style {
    let Some(parts) = split(code) else {
        return Style::unknown();
    };
    let lower = parts.pattern.to_ascii_lowercase();
    if matches!(lower.trim(), "general" | "@") && parts.literals.is_empty() {
        return Style::plain();
    }
    let has = |c: char| lower.contains(c);
    if has('y') || has('d') {
        let iso = lower.trim() == "yyyy-mm-dd" && parts.literals.is_empty();
        return Style {
            format: XlsxFormat::Date,
            exact: iso,
        };
    }
    if has('h') || has('s') || has('m') || has('e') || has('@') || has('/') {
        return Style::unknown();
    }
    number_style(&parts)
}

struct Parts {
    /// The code without quoted text, brackets and escapes.
    pattern: String,
    /// Quoted text, `[$CODE]` names and escaped letters, in order, with where each one stood.
    literals: Vec<(usize, String)>,
}

/// The first section of a code, split into digit pattern and literal text. `None` for a code too
/// long to look at.
fn split(code: &str) -> Option<Parts> {
    if code.chars().count() > MAX_CODE_CHARS {
        return None;
    }
    let mut pattern = String::new();
    let mut literals = Vec::new();
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        match c {
            ';' => break,
            '"' => {
                let text: String = chars.by_ref().take_while(|&q| q != '"').collect();
                literals.push((pattern.len(), text));
            }
            '[' => {
                let text: String = chars.by_ref().take_while(|&q| q != ']').collect();
                if let Some(name) = text.strip_prefix('$') {
                    let name = name.split('-').next().unwrap_or("");
                    literals.push((pattern.len(), name.to_owned()));
                } else if !text.is_empty() {
                    // Colours and conditions change how a number looks; not expressible here.
                    return None;
                }
            }
            '\\' => {
                if let Some(next) = chars.next() {
                    literals.push((pattern.len(), next.to_string()));
                }
            }
            '_' | '*' => {
                chars.next();
            }
            other => pattern.push(other),
        }
    }
    Some(Parts { pattern, literals })
}

fn number_style(parts: &Parts) -> Style {
    let trimmed = parts.pattern.trim();
    let percent = trimmed.contains('%');
    let body = trimmed.replace('%', "");
    let body = body.trim();
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let digit_chars = |s: &str, set: &str| s.chars().all(|c| set.contains(c));
    let shape_ok = !int.is_empty()
        && digit_chars(int, "0#?,")
        && digit_chars(frac, "0#?")
        && !int.ends_with(',')
        && int.contains(['0', '#', '?']);
    if !shape_ok || frac.len() > MAX_DECIMALS {
        return Style::unknown();
    }
    let decimals = frac.len() as u8;
    if percent {
        let plain = parts.literals.is_empty() && !int.contains(',');
        return if plain {
            Style::exact(XlsxFormat::Percent { decimals })
        } else {
            Style::unknown()
        };
    }
    let thousands = int.contains(',');
    // The number comes first or the letters come first; letters on both sides do not fit.
    let before_digits: Vec<&(usize, String)> = parts.literals.iter().filter(|l| l.0 == 0).collect();
    if parts.literals.is_empty() {
        return number(decimals, thousands);
    }
    let all_leading = before_digits.len() == parts.literals.len();
    let code: String = before_digits
        .iter()
        .map(|l| l.1.trim())
        .collect::<String>()
        .to_ascii_uppercase();
    let letters =
        (1..=MAX_CODE_LEN).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_uppercase());
    if all_leading && letters && thousands {
        return Style::exact(XlsxFormat::Currency { code, decimals });
    }
    Style::unknown()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(code: &str) -> XlsxFormat {
        from_code(code).format
    }

    #[test]
    fn the_codes_the_writer_makes_are_read_back() {
        assert_eq!(
            fmt("\"UGX\" #,##0"),
            XlsxFormat::Currency {
                code: "UGX".into(),
                decimals: 0
            }
        );
        assert_eq!(
            fmt("\"USD\" #,##0.00"),
            XlsxFormat::Currency {
                code: "USD".into(),
                decimals: 2
            }
        );
        assert_eq!(fmt("0.0%"), XlsxFormat::Percent { decimals: 1 });
        assert_eq!(
            fmt("#,##0.00"),
            XlsxFormat::Number {
                decimals: 2,
                thousands: true
            }
        );
        assert_eq!(fmt("yyyy-mm-dd"), XlsxFormat::Date);
        assert!(from_code("yyyy-mm-dd").exact);
    }

    #[test]
    fn other_styles_of_currency_and_dates_are_read() {
        assert_eq!(
            fmt("[$UGX-480] #,##0"),
            XlsxFormat::Currency {
                code: "UGX".into(),
                decimals: 0
            }
        );
        assert_eq!(fmt("dd/mm/yyyy"), XlsxFormat::Date);
        assert!(!from_code("dd/mm/yyyy").exact);
    }

    #[test]
    fn what_cannot_be_shown_stays_plain_and_is_marked() {
        for code in [
            "0.00E+00",
            "[Red]0.00",
            "hh:mm",
            "#,##0,",
            "$#,##0.00",
            "0\"kg\"",
            "0.0000000000000000",
        ] {
            let style = from_code(code);
            assert_eq!(style.format, XlsxFormat::General, "{code}");
            assert!(!style.exact, "{code}");
        }
    }

    #[test]
    fn a_huge_code_is_refused_not_scanned() {
        assert!(!from_code(&"0".repeat(10_000)).exact);
    }
}
