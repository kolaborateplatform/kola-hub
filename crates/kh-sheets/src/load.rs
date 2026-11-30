//! Opening a table or an Excel workbook as a workbook of cells.

use std::io::{Read, Seek};

use kh_calc::{CalcError, MAX_COLUMNS, MAX_ROWS, Value};
use kh_core::Table;
use std::collections::HashMap;
use std::sync::Arc;

use kh_formats::{XlsxBook, XlsxError, XlsxFormat, XlsxSheet, XlsxValue};

use crate::edits::{MAX_COLUMN_WIDTH, MAX_FROZEN_ROWS, error_value};
use crate::error::{MAX_CELL_CHARS, MAX_FILLED_CELLS, MAX_SHEETS, SheetsError};
use crate::format::{clean, display};
use crate::model::{Cell, NumberFormat, compile};
use crate::workbook::{DEFAULT_COLUMN_WIDTH, Workbook, arc_format, typed_value};

/// Digits a number may have before it is more likely an identifier than a quantity.
const MAX_NUMBER_DIGITS: usize = 15;
/// Rows and columns looked at when choosing a width for a column that has none saved.
const WIDTH_SAMPLE_ROWS: u32 = 200;
const WIDTH_SAMPLE_COLUMNS: u32 = 512;
/// Widest a column opens on its own, in characters. A person can widen it further.
const MAX_AUTO_WIDTH: usize = 40;
/// Room around the text so it does not touch the cell edge.
const WIDTH_PADDING: usize = 2;

fn clip(text: &str) -> String {
    text.chars().take(MAX_CELL_CHARS).collect()
}

/// A piece of text from a table as a value. Text that only looks like a number stays text: a
/// leading zero, a plus sign, or more digits than a number keeps (phone numbers, identifiers).
fn table_value(text: &str) -> Value {
    let t = text.trim();
    let digits = t.bytes().filter(u8::is_ascii_digit).count();
    let leading_zero = t.trim_start_matches('-').len() > 1
        && t.trim_start_matches('-').starts_with('0')
        && t.trim_start_matches('-').as_bytes()[1].is_ascii_digit();
    match typed_value(text) {
        Value::Num(_) if leading_zero || t.starts_with('+') || digits > MAX_NUMBER_DIGITS => {
            Value::Text(clip(text))
        }
        Value::Text(t) => Value::Text(clip(&t)),
        v => v,
    }
}

fn xlsx_value(v: &XlsxValue) -> Value {
    match v {
        XlsxValue::Empty => Value::Empty,
        XlsxValue::Text(t) | XlsxValue::Date(t) => Value::Text(clip(t)),
        XlsxValue::Number(n) if n.is_finite() => Value::Num(*n),
        XlsxValue::Number(_) => Value::Err(CalcError::Num),
        XlsxValue::Bool(b) => Value::Bool(*b),
        XlsxValue::Error(e) => error_value(e),
    }
}

fn number_format(format: &XlsxFormat) -> Option<NumberFormat> {
    clean(match format {
        XlsxFormat::General => NumberFormat::General,
        XlsxFormat::Number {
            decimals,
            thousands,
        } => NumberFormat::Number {
            decimals: *decimals,
            thousands: *thousands,
        },
        XlsxFormat::Percent { decimals } => NumberFormat::Percent {
            decimals: *decimals,
        },
        XlsxFormat::Currency { code, decimals } => NumberFormat::Currency {
            code: code.clone(),
            decimals: *decimals,
        },
        XlsxFormat::Date => NumberFormat::Date,
    })
}

impl Workbook {
    /// A workbook with one sheet holding `table`: the column names in row 1, then the rows. Text
    /// that starts with `=` stays text; it is never read as a formula.
    pub fn from_table(name: &str, table: &Table) -> Result<Workbook, SheetsError> {
        let mut book = Workbook::new();
        book.push_sheet(name)?;
        for col in 0..table.column_count() {
            let header = table.column_names().get(col).map_or("", String::as_str);
            book.load_cell(0, col as u32, 0, Cell::literal(table_value(header)))?;
        }
        for row in 0..table.row_count() {
            for col in 0..table.column_count() {
                let text = table.cell(row, col).unwrap_or("");
                if text.is_empty() {
                    continue;
                }
                let cell = Cell::literal(table_value(text));
                book.load_cell(0, col as u32, row as u32 + 1, cell)?;
            }
        }
        book.recalc_all();
        book.widen_unsaved_columns();
        Ok(book)
    }

    /// A workbook from sheets read out of an `.xlsx` file. Formulas are kept as text; the value
    /// the file saved for one is shown, marked as saved, only if this engine cannot calculate it.
    pub fn from_xlsx_sheets(sheets: Vec<(String, XlsxSheet)>) -> Result<Workbook, SheetsError> {
        let mut book = Workbook::new();
        for (name, _) in &sheets {
            book.push_sheet(name)?;
        }
        let mut shared: HashMap<XlsxFormat, Option<Arc<NumberFormat>>> = HashMap::new();
        for (i, (_, sheet)) in sheets.iter().enumerate() {
            book.set_layout(i, sheet);
            for c in &sheet.cells {
                let date = c
                    .date_serial
                    .filter(|_| matches!(c.value, XlsxValue::Date(_)));
                let value = match date {
                    Some(serial) if serial.is_finite() => Value::Num(serial),
                    _ => xlsx_value(&c.value),
                };
                let format = if date.is_some() {
                    XlsxFormat::Date
                } else {
                    c.format.clone()
                };
                let mut cell = match &c.formula {
                    Some(f) => {
                        let text = f.strip_prefix('=').unwrap_or(f).to_string();
                        let state = compile(&text, book.context(i));
                        let kept = (value != Value::Empty).then_some(value);
                        Cell::formula(text, state, kept)
                    }
                    None => Cell::literal(value),
                };
                let shows_number = c.formula.is_some() || matches!(cell.value, Value::Num(_));
                if shows_number && format != XlsxFormat::General {
                    cell.format = shared
                        .entry(format.clone())
                        .or_insert_with(|| number_format(&format).and_then(arc_format))
                        .clone();
                }
                book.load_cell(i, c.column, c.row, cell)?;
            }
        }
        book.recalc_all();
        book.widen_unsaved_columns();
        Ok(book)
    }

    /// Opens columns whose shown text is wider than the default, so dates and long words can be
    /// read. Looks at a limited block at the top and never changes a width the file saved.
    fn widen_unsaved_columns(&mut self) {
        for s in &mut self.sheets {
            let cols = s.used_cols.min(WIDTH_SAMPLE_COLUMNS);
            for col in 0..cols {
                if s.widths.contains_key(&col) {
                    continue;
                }
                let longest = (0..WIDTH_SAMPLE_ROWS.min(s.used_rows))
                    .filter_map(|row| s.cells.get(&(col, row)))
                    .map(|c| display(&c.value, c.format.as_deref()).chars().count())
                    .max()
                    .unwrap_or(0);
                let wanted = (longest + WIDTH_PADDING).min(MAX_AUTO_WIDTH);
                if wanted as f32 > DEFAULT_COLUMN_WIDTH {
                    s.widths.insert(col, wanted as f32);
                }
            }
        }
    }

    /// Reads every sheet of an open `.xlsx` book.
    pub fn from_xlsx_book<R: Read + Seek>(book: &mut XlsxBook<R>) -> Result<Workbook, SheetsError> {
        let names = book.sheet_names();
        if names.len() > MAX_SHEETS {
            return Err(SheetsError::TooManySheets);
        }
        let mut budget = book.budget();
        budget.cells = budget.cells.min(MAX_FILLED_CELLS);
        let mut sheets = Vec::new();
        for name in names {
            let sheet = book
                .read_sheet_within(&name, &mut budget)
                .map_err(|e| match e {
                    XlsxError::TooLarge(_) => SheetsError::TooManyCells,
                    other => SheetsError::Load(other.to_string()),
                })?;
            sheets.push((name, sheet));
        }
        Workbook::from_xlsx_sheets(sheets)
    }

    /// Column widths and frozen rows from the file, kept within what the editor allows.
    fn set_layout(&mut self, sheet: usize, from: &XlsxSheet) {
        let s = &mut self.sheets[sheet];
        s.frozen_rows = from.frozen_rows.min(MAX_FROZEN_ROWS);
        for &(col, width) in &from.column_widths {
            if col < MAX_COLUMNS && width.is_finite() {
                s.widths.insert(col, width.clamp(1.0, MAX_COLUMN_WIDTH));
            }
        }
    }

    fn load_cell(
        &mut self,
        sheet: usize,
        col: u32,
        row: u32,
        cell: Cell,
    ) -> Result<(), SheetsError> {
        if col >= MAX_COLUMNS || row >= MAX_ROWS {
            return Err(SheetsError::OutsideGrid);
        }
        if cell.is_blank() {
            return Ok(());
        }
        self.room_for(1)?;
        self.store(sheet, (col, row), Some(cell));
        Ok(())
    }
}
