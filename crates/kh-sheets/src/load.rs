//! Opening a table or an Excel workbook as a workbook of cells.

use std::io::{Read, Seek};

use kh_calc::{CalcError, MAX_COLUMNS, MAX_ROWS, Value};
use kh_core::Table;
use kh_formats::{XlsxBook, XlsxError, XlsxSheet, XlsxValue};

use crate::edits::error_value;
use crate::error::{MAX_CELL_CHARS, MAX_FILLED_CELLS, MAX_SHEETS, SheetsError};
use crate::model::{Cell, compile};
use crate::workbook::{Workbook, typed_value};

/// Digits a number may have before it is more likely an identifier than a quantity.
const MAX_NUMBER_DIGITS: usize = 15;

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
        Ok(book)
    }

    /// A workbook from sheets read out of an `.xlsx` file. Formulas are kept as text; the value
    /// the file saved for one is shown, marked as saved, only if this engine cannot calculate it.
    pub fn from_xlsx_sheets(sheets: Vec<(String, XlsxSheet)>) -> Result<Workbook, SheetsError> {
        let mut book = Workbook::new();
        for (name, _) in &sheets {
            book.push_sheet(name)?;
        }
        for (i, (_, sheet)) in sheets.iter().enumerate() {
            for c in &sheet.cells {
                let value = xlsx_value(&c.value);
                let cell = match &c.formula {
                    Some(f) => {
                        let text = f.strip_prefix('=').unwrap_or(f).to_string();
                        let state = compile(&text, book.context(i));
                        let kept = (value != Value::Empty).then_some(value);
                        Cell::formula(text, state, kept)
                    }
                    None => Cell::literal(value),
                };
                book.load_cell(i, c.column, c.row, cell)?;
            }
        }
        book.recalc_all();
        Ok(book)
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
