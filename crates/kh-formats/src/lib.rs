//! File formats: CSV and XLSX reading and writing today; images, JSON Lines, COCO and YOLO later.
//!
//! Every file is treated as hostile. Readers take explicit limits and fail with a plain message
//! instead of using unbounded memory.

mod csv_read;
mod csv_write;
mod xlsx_guard;
mod xlsx_read;
mod xlsx_read_format;
mod xlsx_read_layout;
mod xlsx_write;
mod xlsx_write_chart;
mod xlsx_write_guard;
mod xlsx_write_pkg;
mod xlsx_write_table;

pub use csv_read::{CsvError, CsvLimits, CsvReport, read_csv, sniff_delimiter};
pub use csv_write::{CsvWriteError, CsvWriteOptions, neutralise_cell, write_csv};
pub use xlsx_read::{
    XlsxBook, XlsxBudget, XlsxCell, XlsxContents, XlsxError, XlsxLimits, XlsxSheet, XlsxValue,
};
pub use xlsx_read_format::XlsxFormat;
pub use xlsx_write::{
    ChartKind, MAX_CELL_CHARS, MAX_COLUMNS, MAX_FORMULA_CHARS, MAX_ROWS, MAX_SERIES,
    MAX_SHEET_NAME_CHARS, SavedValue, WriteBook, WriteCell, WriteChart, WriteFormat, WriteSheet,
    WriteValue, XlsxWriteError, sheet_from_table, write_xlsx,
};
pub use xlsx_write_guard::formulas_kept_as_text;
