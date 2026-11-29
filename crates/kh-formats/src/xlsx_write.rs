//! Writing `.xlsx` workbooks from typed cells.
//!
//! The package layout, styles and chart parts follow the hq-suite xlsx writer (MIT, see
//! `LICENSE-MIT`). Text is always written as text: a string that starts with `=`, `+`, `-` or `@`
//! can never become a formula. A formula is only written from [`WriteValue::Formula`].

use std::fmt;

use kh_calc::{CalcError, Value, Workbook};

use crate::xlsx_write_pkg::pack;

pub use crate::xlsx_write_chart::{ChartKind, MAX_SERIES, WriteChart};
pub use crate::xlsx_write_table::sheet_from_table;

/// Excel keeps this sheet name for itself and repairs a file that uses it.
const RESERVED_SHEET_NAME: &str = "History";
/// Longest sheet name Excel accepts, in characters.
pub const MAX_SHEET_NAME_CHARS: usize = 31;
/// Most rows a sheet can hold.
pub const MAX_ROWS: usize = 1_048_576;
/// Most columns a sheet can hold.
pub const MAX_COLUMNS: usize = 16_384;
/// Most characters one cell can hold.
pub const MAX_CELL_CHARS: usize = 32_767;
/// Longest formula Excel accepts, in characters.
pub const MAX_FORMULA_CHARS: usize = 8_192;
/// Widest a column can be, in characters.
const MAX_COLUMN_WIDTH: f64 = 255.0;
const FORBIDDEN_NAME_CHARS: &str = "[]:*?/\\";
/// Currencies that are shown without cents.
const WHOLE_CURRENCIES: &[&str] = &["UGX", "KES", "RWF", "TZS", "JPY"];
/// Error values a saved formula result may carry.
const ERROR_NAMES: &[&str] = &[
    "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A", "#NULL!",
];

/// How a number is shown.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WriteFormat {
    /// As typed.
    General,
    /// `1,234`
    Integer,
    /// `1,234.50`
    Decimal,
    /// `12.5%`, from a fraction such as 0.125
    Percent,
    /// `2026-11-18`, from a date number
    Date,
    /// A three letter currency code, such as `UGX 2,700,000`. Shillings and yen have no cents.
    Currency(String),
}

impl WriteFormat {
    /// Ugandan shillings.
    pub fn ugx() -> Self {
        WriteFormat::Currency("UGX".into())
    }

    pub(crate) fn code(&self) -> Option<String> {
        Some(match self {
            WriteFormat::General => return None,
            WriteFormat::Integer => "#,##0".into(),
            WriteFormat::Decimal => "#,##0.00".into(),
            WriteFormat::Percent => "0.0%".into(),
            WriteFormat::Date => "yyyy-mm-dd".into(),
            WriteFormat::Currency(code) => {
                let code = code.to_ascii_uppercase();
                let cents = if WHOLE_CURRENCIES.contains(&code.as_str()) {
                    ""
                } else {
                    ".00"
                };
                format!("\"{code}\" #,##0{cents}")
            }
        })
    }
}

/// The result a formula had when it was saved.
#[derive(Debug, Clone, PartialEq)]
pub enum SavedValue {
    /// A number.
    Number(f64),
    /// Text.
    Text(String),
    /// True or false.
    Bool(bool),
    /// An error such as `#DIV/0!`.
    Error(String),
}

/// What one cell holds.
#[derive(Debug, Clone, PartialEq)]
pub enum WriteValue {
    /// Nothing.
    Empty,
    /// Text. Never a formula, whatever it starts with.
    Text(String),
    /// A number.
    Number(f64),
    /// True or false.
    Bool(bool),
    /// A date as a spreadsheet serial number (days since 1899-12-30).
    Date(f64),
    /// A formula, with or without its leading `=`, and the result to store beside it. With no saved
    /// result the writer calculates one when it can and otherwise stores none, and the file asks
    /// the spreadsheet program to calculate on open.
    Formula {
        /// The formula.
        formula: String,
        /// The result saved with it.
        saved: Option<SavedValue>,
    },
}

/// One cell: a value and how its number is shown.
#[derive(Debug, Clone, PartialEq)]
pub struct WriteCell {
    /// The value.
    pub value: WriteValue,
    /// The number format. A date with `General` is shown as a date.
    pub format: WriteFormat,
}

impl WriteCell {
    /// A cell with the default format.
    pub fn new(value: WriteValue) -> Self {
        WriteCell {
            value,
            format: WriteFormat::General,
        }
    }

    /// A blank cell.
    pub fn empty() -> Self {
        Self::new(WriteValue::Empty)
    }

    /// A text cell.
    pub fn text(text: impl Into<String>) -> Self {
        Self::new(WriteValue::Text(text.into()))
    }

    /// A number cell.
    pub fn number(n: f64) -> Self {
        Self::new(WriteValue::Number(n))
    }

    /// A date cell from `YYYY-MM-DD`. `None` when the text is not a real date from 1901 on.
    pub fn date_iso(iso: &str) -> Option<Self> {
        let serial = crate::xlsx_write_table::iso_to_serial(iso)?;
        Some(Self::new(WriteValue::Date(serial)).with_format(WriteFormat::Date))
    }

    /// A formula cell with no saved result.
    pub fn formula(formula: impl Into<String>) -> Self {
        Self::new(WriteValue::Formula {
            formula: formula.into(),
            saved: None,
        })
    }

    /// A formula cell with the result to store beside it.
    pub fn formula_with_value(formula: impl Into<String>, saved: SavedValue) -> Self {
        Self::new(WriteValue::Formula {
            formula: formula.into(),
            saved: Some(saved),
        })
    }

    /// The same cell with a number format.
    pub fn with_format(mut self, format: WriteFormat) -> Self {
        self.format = format;
        self
    }
}

/// One sheet. The first row is the header row.
#[derive(Debug, Clone, Default)]
pub struct WriteSheet {
    /// The name shown on the tab.
    pub name: String,
    /// Rows of cells, header first.
    pub rows: Vec<Vec<WriteCell>>,
    /// Column widths in characters. `None`, or a column past the end, fits the content.
    pub widths: Vec<Option<f64>>,
    /// Keep the first row in view when scrolling.
    pub freeze_header: bool,
}

/// A workbook of sheets and the charts drawn on them.
#[derive(Debug, Clone, Default)]
pub struct WriteBook {
    /// The sheets, in tab order.
    pub sheets: Vec<WriteSheet>,
    /// Native charts.
    pub charts: Vec<WriteChart>,
}

/// Why a workbook could not be written. Every message is plain words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XlsxWriteError {
    /// No sheets.
    NoSheets,
    /// A sheet name Excel would refuse.
    BadSheetName(String),
    /// Two sheets with the same name, compared without regard to case.
    DuplicateSheetName(String),
    /// More rows than Excel holds.
    TooManyRows(String),
    /// More columns than Excel holds.
    TooManyColumns(String),
    /// A cell with more than 32,767 characters.
    CellTooLong(String),
    /// A formula with no text or more than 8,192 characters.
    BadFormula(String),
    /// A number that is not a finite number.
    BadNumber(String),
    /// A currency that is not three letters.
    BadCurrency(String),
    /// A chart that points at cells it cannot use.
    BadChart(String),
    /// The file could not be packed.
    Pack(String),
}

impl fmt::Display for XlsxWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            XlsxWriteError::NoSheets => f.write_str("there is no sheet to write"),
            XlsxWriteError::BadSheetName(n) => write!(
                f,
                "the sheet name \"{n}\" is not allowed: use 1 to {MAX_SHEET_NAME_CHARS} characters, without any of {FORBIDDEN_NAME_CHARS} and not starting or ending with ' and not called {RESERVED_SHEET_NAME}"
            ),
            XlsxWriteError::DuplicateSheetName(n) => {
                write!(f, "two sheets are called \"{n}\"")
            }
            XlsxWriteError::TooManyRows(n) => {
                write!(f, "sheet \"{n}\" has more than {MAX_ROWS} rows")
            }
            XlsxWriteError::TooManyColumns(n) => {
                write!(f, "sheet \"{n}\" has more than {MAX_COLUMNS} columns")
            }
            XlsxWriteError::CellTooLong(at) => {
                write!(f, "{at} holds more than {MAX_CELL_CHARS} characters")
            }
            XlsxWriteError::BadFormula(at) => write!(f, "the formula in {at} cannot be written"),
            XlsxWriteError::BadNumber(at) => write!(f, "{at} holds a number that is not valid"),
            XlsxWriteError::BadCurrency(c) => {
                write!(f, "\"{c}\" is not a three letter currency code")
            }
            XlsxWriteError::BadChart(why) => write!(f, "a chart cannot be drawn: {why}"),
            XlsxWriteError::Pack(why) => write!(f, "the workbook could not be packed: {why}"),
        }
    }
}

impl std::error::Error for XlsxWriteError {}

/// Removes the characters XML 1.0 cannot hold.
pub(crate) fn strip_forbidden(s: &str) -> String {
    s.chars()
        .filter(|&c| {
            (c as u32) >= 0x20 && c != '\u{FFFE}' && c != '\u{FFFF}'
                || matches!(c, '\t' | '\n' | '\r')
        })
        .collect()
}

/// A formula without surrounding spaces or its leading `=`.
pub(crate) fn clean_formula(formula: &str) -> &str {
    let t = formula.trim();
    t.strip_prefix('=').unwrap_or(t).trim()
}

/// Results the writer calculated for formulas that came without one, by sheet, row and column.
pub(crate) struct Calculated(Vec<std::collections::HashMap<(usize, usize), SavedValue>>);

impl Calculated {
    pub(crate) fn get(&self, sheet: usize, row: usize, col: usize) -> Option<&SavedValue> {
        self.0.get(sheet)?.get(&(row, col))
    }
}

/// Writes the workbook and returns the file's bytes. Nothing touches the disk here.
pub fn write_xlsx(book: &WriteBook) -> Result<Vec<u8>, XlsxWriteError> {
    validate(book)?;
    let calculated = calculate(book);
    pack(book, &calculated)
}

fn validate(book: &WriteBook) -> Result<(), XlsxWriteError> {
    if book.sheets.is_empty() {
        return Err(XlsxWriteError::NoSheets);
    }
    let mut seen: Vec<String> = Vec::new();
    for sheet in &book.sheets {
        if sheet.widths.len() > MAX_COLUMNS {
            return Err(XlsxWriteError::TooManyColumns(strip_forbidden(&sheet.name)));
        }
        let name = &sheet.name;
        let chars = name.chars().count();
        let bad = chars == 0
            || chars > MAX_SHEET_NAME_CHARS
            || name
                .chars()
                .any(|c| FORBIDDEN_NAME_CHARS.contains(c) || c.is_control())
            || name.trim().is_empty()
            || name.starts_with('\'')
            || name.ends_with('\'')
            || name.eq_ignore_ascii_case(RESERVED_SHEET_NAME)
            || strip_forbidden(name) != *name;
        if bad {
            return Err(XlsxWriteError::BadSheetName(name.clone()));
        }
        let lower = name.to_lowercase();
        if seen.contains(&lower) {
            return Err(XlsxWriteError::DuplicateSheetName(name.clone()));
        }
        seen.push(lower);
        validate_sheet(sheet)?;
    }
    for chart in &book.charts {
        chart.validate(book)?;
    }
    Ok(())
}

fn validate_sheet(sheet: &WriteSheet) -> Result<(), XlsxWriteError> {
    if sheet.rows.len() > MAX_ROWS {
        return Err(XlsxWriteError::TooManyRows(sheet.name.clone()));
    }
    for (r, row) in sheet.rows.iter().enumerate() {
        if row.len() > MAX_COLUMNS {
            return Err(XlsxWriteError::TooManyColumns(sheet.name.clone()));
        }
        for (c, cell) in row.iter().enumerate() {
            let at = format!("{}!{}", sheet.name, crate::xlsx_write_pkg::cell_ref(c, r));
            validate_cell(cell, at)?;
        }
    }
    Ok(())
}

fn validate_cell(cell: &WriteCell, at: String) -> Result<(), XlsxWriteError> {
    if let WriteFormat::Currency(code) = &cell.format
        && !(code.len() == 3 && code.chars().all(|c| c.is_ascii_alphabetic()))
    {
        return Err(XlsxWriteError::BadCurrency(strip_forbidden(code)));
    }
    match &cell.value {
        WriteValue::Number(n) | WriteValue::Date(n) if !n.is_finite() => {
            Err(XlsxWriteError::BadNumber(at))
        }
        WriteValue::Text(t) if strip_forbidden(t).chars().count() > MAX_CELL_CHARS => {
            Err(XlsxWriteError::CellTooLong(at))
        }
        WriteValue::Formula { formula, saved } => {
            let body = strip_forbidden(clean_formula(formula));
            let long_saved =
                matches!(saved, Some(SavedValue::Text(t)) if t.chars().count() > MAX_CELL_CHARS);
            if body.is_empty() || body.chars().count() > MAX_FORMULA_CHARS {
                Err(XlsxWriteError::BadFormula(at))
            } else if long_saved {
                Err(XlsxWriteError::CellTooLong(at))
            } else {
                Ok(())
            }
        }
        _ => Ok(()),
    }
}

/// Puts every cell in the formula engine and reads back the formulas that carry no saved result.
/// A formula the engine cannot read, or that it calculates to an unknown name or a cycle, gets
/// nothing: the writer never invents a value.
fn calculate(book: &WriteBook) -> Calculated {
    let mut engine = Workbook::new();
    let indices: Vec<Option<usize>> = book
        .sheets
        .iter()
        .map(|s| engine.add_sheet(&s.name))
        .collect();
    let mut any_formula = false;
    for (sheet, index) in book.sheets.iter().zip(&indices) {
        let Some(&si) = index.as_ref() else { continue };
        for (r, row) in sheet.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let (c, r) = (c as u32, r as u32);
                match &cell.value {
                    WriteValue::Number(n) | WriteValue::Date(n) => {
                        engine.set_value(si, c, r, Value::Num(*n));
                    }
                    WriteValue::Text(t) => {
                        engine.set_value(si, c, r, Value::Text(strip_forbidden(t)));
                    }
                    WriteValue::Bool(b) => {
                        engine.set_value(si, c, r, Value::Bool(*b));
                    }
                    WriteValue::Formula { formula, saved } => {
                        any_formula = true;
                        let body = strip_forbidden(clean_formula(formula));
                        let input = format!("={body}");
                        let own = saved.as_ref().and_then(|s| match s {
                            SavedValue::Number(n) if n.is_finite() => Some(Value::Num(*n)),
                            SavedValue::Text(t) => Some(Value::Text(t.clone())),
                            SavedValue::Bool(b) => Some(Value::Bool(*b)),
                            _ => None,
                        });
                        match own {
                            // Other formulas read the result the caller saved.
                            Some(v) => {
                                engine.set_value(si, c, r, v);
                            }
                            None => {
                                engine.set(si, c, r, &input);
                            }
                        }
                    }
                    WriteValue::Empty => {}
                }
            }
        }
    }
    let mut out = vec![std::collections::HashMap::new(); book.sheets.len()];
    if !any_formula {
        return Calculated(out);
    }
    for ((sheet, index), found) in book.sheets.iter().zip(&indices).zip(out.iter_mut()) {
        let Some(&si) = index.as_ref() else { continue };
        for (r, row) in sheet.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                if let WriteValue::Formula { saved: None, .. } = &cell.value
                    && let Some(v) = saved_from(engine.get(si, c as u32, r as u32))
                {
                    found.insert((r, c), v);
                }
            }
        }
    }
    Calculated(out)
}

fn saved_from(v: Value) -> Option<SavedValue> {
    match v {
        Value::Num(n) if n.is_finite() => Some(SavedValue::Number(n)),
        Value::Text(t) => Some(SavedValue::Text(t)),
        Value::Bool(b) => Some(SavedValue::Bool(b)),
        Value::Err(CalcError::Circular | CalcError::Name) => None,
        Value::Err(e) => Some(SavedValue::Error(e.to_string())),
        Value::Num(_) | Value::Empty => None,
    }
}

/// An error name Excel knows, or `None`.
pub(crate) fn known_error(name: &str) -> Option<&'static str> {
    ERROR_NAMES.iter().copied().find(|e| *e == name)
}

pub(crate) fn clamp_width(w: f64) -> f64 {
    if w.is_finite() {
        w.clamp(1.0, MAX_COLUMN_WIDTH)
    } else {
        8.0
    }
}
