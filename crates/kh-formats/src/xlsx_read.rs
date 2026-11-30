//! Excel (`.xlsx`) reader. Values and formula text only: macros never run and links are never followed.

use std::io::{self, Read, Seek, SeekFrom};

use calamine::{DataRef, ExcelDateTime, Reader as _, Xlsx};
use kh_core::{Table, TableBuilder, TableError};

use crate::csv_read::clean_header;
use crate::xlsx_guard::preflight;
use crate::xlsx_read_format::XlsxFormat;
use crate::xlsx_read_layout::{Layout, read_layout};

/// Excel itself stops at these.
const SHEET_MAX_ROWS: u32 = 1_048_576;
/// Significant digits Excel shows, so 0.1 + 0.2 reads as 0.3.
const SIGNIFICANT_DIGITS: usize = 15;

/// Limits that keep a hostile or broken workbook from using all the memory.
#[derive(Debug, Clone)]
pub struct XlsxLimits {
    /// Largest file on disk.
    pub max_file_bytes: u64,
    /// Most parts inside the zip.
    pub max_entries: usize,
    /// Most bytes the shared strings part may unpack to. The workbook library loads it whole on open.
    pub max_shared_strings_bytes: u64,
    /// Most bytes all parts may unpack to, counted while unpacking.
    pub max_unpacked_bytes: u64,
    /// Most times larger than the file the unpacked parts may be.
    pub max_ratio: u64,
    /// Most distinct texts the workbook may declare.
    pub max_shared_strings: u64,
    /// Highest shared formula number.
    pub max_shared_formulas: u64,
    /// Most filled cells in one sheet.
    pub max_cells: usize,
    /// Most columns in one sheet.
    pub max_columns: u32,
    /// Longest text or formula in one cell, in bytes.
    pub max_cell_bytes: usize,
    /// Most bytes the text and formulas of one sheet may take.
    pub max_total_bytes: usize,
    /// Most cells, filled or empty, a table made from a sheet may have.
    pub max_table_cells: u64,
}

impl Default for XlsxLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 100 << 20,
            max_entries: 4_096,
            max_shared_strings_bytes: 256 << 20,
            max_unpacked_bytes: 512 << 20,
            max_ratio: 200,
            max_shared_strings: 2_000_000,
            max_shared_formulas: 65_536,
            max_cells: 2_000_000,
            max_columns: 4_096,
            max_cell_bytes: 1 << 20,
            max_total_bytes: 256 << 20,
            max_table_cells: 20_000_000,
        }
    }
}

/// Things in the file that Kola Hub does not keep, so a tool can say so before saving.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct XlsxContents {
    /// Macros. They are never run.
    pub macros: bool,
    /// Charts.
    pub charts: bool,
    /// Pictures.
    pub pictures: bool,
    /// Comments.
    pub comments: bool,
    /// Pivot tables.
    pub pivot_tables: bool,
    /// Number formats or date styles that are shown another way here.
    pub inexact_formats: bool,
    /// Cell fills, colours or fonts other than bold, which are not kept.
    pub rich_styles: bool,
    /// Frozen columns, which are not kept (frozen rows are).
    pub frozen_columns: bool,
}

/// Cells and text bytes still allowed, so one budget can cover every sheet of a book.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XlsxBudget {
    /// Filled cells left.
    pub cells: usize,
    /// Bytes of text and formulas left.
    pub bytes: usize,
}

/// The value a cell holds, or the last value saved for its formula.
#[derive(Debug, Clone, PartialEq)]
pub enum XlsxValue {
    /// Nothing, for a formula saved without a value.
    Empty,
    /// Text.
    Text(String),
    /// A number.
    Number(f64),
    /// True or false.
    Bool(bool),
    /// A date or time as `YYYY-MM-DD` or `YYYY-MM-DD HH:MM:SS`.
    Date(String),
    /// An error such as `#DIV/0!`.
    Error(String),
}

impl XlsxValue {
    /// The value as the text a table cell shows.
    pub fn to_text(&self) -> String {
        match self {
            XlsxValue::Empty => String::new(),
            XlsxValue::Text(t) | XlsxValue::Date(t) | XlsxValue::Error(t) => t.clone(),
            XlsxValue::Number(n) => number_text(*n),
            XlsxValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        }
    }
}

/// One filled cell. Rows and columns count from zero.
#[derive(Debug, Clone, PartialEq)]
pub struct XlsxCell {
    /// Row.
    pub row: u32,
    /// Column.
    pub column: u32,
    /// Value.
    pub value: XlsxValue,
    /// Formula text without the leading `=`.
    pub formula: Option<String>,
    /// How a number in the cell is shown.
    pub format: XlsxFormat,
    /// The date or time as a spreadsheet serial number, for a `Date` value.
    pub date_serial: Option<f64>,
}

/// The filled cells of one sheet, sorted by row then column.
#[derive(Debug, Clone, Default)]
pub struct XlsxSheet {
    /// Cells.
    pub cells: Vec<XlsxCell>,
    /// Column and width in characters, for columns with a set width.
    pub column_widths: Vec<(u32, f32)>,
    /// Rows frozen at the top.
    pub frozen_rows: u32,
}

/// Why a workbook could not be read.
#[derive(Debug)]
pub enum XlsxError {
    /// The file could not be read.
    Io(io::Error),
    /// Not an `.xlsx` file.
    NotXlsx,
    /// Protected with a password, or packed in a way Kola Hub cannot open.
    Locked,
    /// A part is broken.
    Damaged,
    /// Over a limit.
    TooLarge(&'static str),
    /// Something Kola Hub does not open.
    Unsupported(&'static str),
    /// No sheet has that name.
    NoSuchSheet,
    /// The sheet has no filled cell.
    Empty,
    /// The table engine refused the data.
    Table(TableError),
}

impl std::fmt::Display for XlsxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            XlsxError::Io(e) => write!(f, "could not read the file: {e}"),
            XlsxError::NotXlsx => write!(f, "this is not an Excel .xlsx file"),
            XlsxError::Locked => write!(
                f,
                "this file is protected or packed in an unusual way. Save an unprotected copy and open that"
            ),
            XlsxError::Damaged => write!(f, "this Excel file is damaged"),
            XlsxError::TooLarge(why) => write!(f, "this file is too large to open: {why}"),
            XlsxError::Unsupported(what) => write!(f, "Kola Hub cannot open {what}"),
            XlsxError::NoSuchSheet => write!(f, "that sheet is not in the file"),
            XlsxError::Empty => write!(f, "the sheet is empty"),
            XlsxError::Table(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for XlsxError {}

impl From<io::Error> for XlsxError {
    fn from(e: io::Error) -> Self {
        XlsxError::Io(e)
    }
}

impl From<TableError> for XlsxError {
    fn from(e: TableError) -> Self {
        XlsxError::Table(e)
    }
}

/// An open workbook.
pub struct XlsxBook<R: Read + Seek> {
    workbook: Xlsx<R>,
    contents: XlsxContents,
    limits: XlsxLimits,
    layout: Layout,
}

impl<R: Read + Seek> XlsxBook<R> {
    /// Checks the whole file against the limits, then opens it.
    pub fn open(mut reader: R, limits: XlsxLimits) -> Result<Self, XlsxError> {
        let mut contents = preflight(&mut reader, &limits)?;
        let layout = read_layout(&mut reader, &limits);
        contents.inexact_formats = layout.inexact_formats;
        contents.rich_styles = layout.rich_styles;
        contents.frozen_columns = layout.frozen_columns;
        reader.seek(SeekFrom::Start(0))?;
        let workbook = Xlsx::new(reader).map_err(|e| failure(&e))?;
        Ok(Self {
            workbook,
            contents,
            limits,
            layout,
        })
    }

    /// Sheet names in the order of the file.
    pub fn sheet_names(&self) -> Vec<String> {
        self.workbook.sheet_names()
    }

    /// What the file holds that Kola Hub will not keep.
    pub fn contents(&self) -> XlsxContents {
        self.contents
    }

    /// A budget for a whole book: the per-sheet cell and byte limits, shared by all sheets.
    pub fn budget(&self) -> XlsxBudget {
        XlsxBudget {
            cells: self.limits.max_cells,
            bytes: self.limits.max_total_bytes,
        }
    }

    /// Reads the filled cells of one sheet.
    pub fn read_sheet(&mut self, name: &str) -> Result<XlsxSheet, XlsxError> {
        let mut budget = self.budget();
        self.read_sheet_within(name, &mut budget)
    }

    /// Reads one sheet and takes what it uses from `budget`, failing when the budget runs out.
    pub fn read_sheet_within(
        &mut self,
        name: &str,
        budget: &mut XlsxBudget,
    ) -> Result<XlsxSheet, XlsxError> {
        if !self.workbook.sheet_names().iter().any(|n| n == name) {
            return Err(XlsxError::NoSuchSheet);
        }
        let limits = &self.limits;
        let sheet_layout = self.layout.sheets.get(name);
        let mut reader = self
            .workbook
            .worksheet_cells_reader(name)
            .map_err(|e| failure(&e))?;
        let mut cells = Vec::new();
        while let Some(record) = reader.next_cell_with_formula().map_err(|e| failure(&e))? {
            let (row, column) = record.pos;
            let formula = record.formula.filter(|f| !f.is_empty());
            let value = convert(&record.value);
            if value == XlsxValue::Empty && formula.is_none() {
                continue;
            }
            if row >= SHEET_MAX_ROWS || column >= limits.max_columns {
                return Err(XlsxError::TooLarge("a sheet has too many rows or columns"));
            }
            let text_bytes = match &value {
                XlsxValue::Text(t) => t.len(),
                _ => 0,
            };
            let formula_bytes = formula.as_ref().map_or(0, String::len);
            if text_bytes.max(formula_bytes) > limits.max_cell_bytes {
                return Err(XlsxError::TooLarge("a cell holds too much text"));
            }
            let need = text_bytes + formula_bytes;
            if need > budget.bytes || budget.cells == 0 {
                return Err(XlsxError::TooLarge("a sheet holds too much data"));
            }
            budget.bytes -= need;
            budget.cells -= 1;
            let format = sheet_layout
                .and_then(|l| l.styles.get(&(row, column)))
                .and_then(|&xf| self.layout.styles.get(xf as usize))
                .map(|s| s.format.clone())
                .unwrap_or_default();
            let date_serial = match (&record.value, &value) {
                (DataRef::DateTime(d), XlsxValue::Date(shown)) => serial_1900(shown, d.as_f64()),
                _ => None,
            };
            cells.push(XlsxCell {
                row,
                column,
                value,
                formula,
                format,
                date_serial,
            });
        }
        // A hostile file may list cells out of order or twice. The last filled one wins.
        cells.reverse();
        cells.sort_by_key(|c| (c.row, c.column));
        cells.dedup_by_key(|c| (c.row, c.column));
        Ok(XlsxSheet {
            cells,
            column_widths: sheet_layout.map(|l| l.widths.clone()).unwrap_or_default(),
            frozen_rows: sheet_layout.map_or(0, |l| l.frozen_rows),
        })
    }

    /// Reads one sheet as a table. The first filled row is the header and the leftmost filled column
    /// is the first column. Empty rows in between are kept.
    pub fn read_table(&mut self, name: &str) -> Result<Table, XlsxError> {
        let sheet = self.read_sheet(name)?;
        table_from_sheet(&sheet, self.limits.max_table_cells)
    }
}

fn table_from_sheet(sheet: &XlsxSheet, max_table_cells: u64) -> Result<Table, XlsxError> {
    let (Some(first), Some(last)) = (sheet.cells.first(), sheet.cells.last()) else {
        return Err(XlsxError::Empty);
    };
    let columns = sheet.cells.iter().map(|c| c.column);
    let left = columns.clone().min().unwrap_or(0);
    let right = columns.max().unwrap_or(0);
    let width = (right - left + 1) as usize;
    let height = u64::from(last.row - first.row) + 1;
    if height.saturating_mul(width as u64) > max_table_cells {
        return Err(XlsxError::TooLarge("the sheet is spread too widely"));
    }
    let mut cells = sheet.cells.iter().peekable();
    let mut row_text = vec![String::new(); width];
    let mut builder = None;
    for row in first.row..=last.row {
        row_text.iter_mut().for_each(String::clear);
        while let Some(cell) = cells.next_if(|c| c.row == row) {
            row_text[(cell.column - left) as usize] = cell.value.to_text();
        }
        match &mut builder {
            None => {
                let header = clean_header(row_text.clone(), &mut Default::default());
                builder = Some(TableBuilder::new(&header)?);
            }
            Some(builder) => builder.push_row(&row_text)?,
        }
    }
    builder.map(TableBuilder::finish).ok_or(XlsxError::Empty)
}

fn convert(value: &DataRef<'_>) -> XlsxValue {
    match value {
        DataRef::Empty => XlsxValue::Empty,
        DataRef::Int(i) => XlsxValue::Number(*i as f64),
        DataRef::Float(f) => XlsxValue::Number(*f),
        DataRef::String(s) => XlsxValue::Text(s.clone()),
        DataRef::SharedString(s) => XlsxValue::Text((*s).to_owned()),
        DataRef::Bool(b) => XlsxValue::Bool(*b),
        DataRef::DateTime(d) => date_value(d),
        DataRef::DateTimeIso(s) => XlsxValue::Date(s.replace('T', " ")),
        DataRef::DurationIso(s) => XlsxValue::Text(s.clone()),
        DataRef::Error(e) => XlsxValue::Error(e.to_string()),
    }
}

fn date_value(date: &ExcelDateTime) -> XlsxValue {
    let serial = date.as_f64();
    // Durations and numbers outside the calendar stay numbers.
    if !date.is_datetime() || !(0.0..2_958_466.0).contains(&serial) {
        return XlsxValue::Number(serial);
    }
    let (year, month, day, hour, minute, second, _) = date.to_ymd_hms_milli();
    let day_text = format!("{year:04}-{month:02}-{day:02}");
    if (hour, minute, second) == (0, 0, 0) {
        XlsxValue::Date(day_text)
    } else {
        XlsxValue::Date(format!("{day_text} {hour:02}:{minute:02}:{second:02}"))
    }
}

/// The date's number counted from 1900, which is what Kola Hub writes. A file may count from 1904, so
/// the day comes from the shown text. A time without a date has none and stays text.
fn serial_1900(shown: &str, raw: f64) -> Option<f64> {
    let day = crate::xlsx_write_table::iso_to_serial(shown.get(..10)?)?;
    Some(day + raw.fract())
}

fn number_text(n: f64) -> String {
    let precision = SIGNIFICANT_DIGITS - 1;
    let rounded: f64 = format!("{n:.precision$e}").parse().unwrap_or(n);
    rounded.to_string()
}

fn failure(error: &calamine::XlsxError) -> XlsxError {
    match error {
        calamine::XlsxError::Password => XlsxError::Locked,
        _ => XlsxError::Damaged,
    }
}
