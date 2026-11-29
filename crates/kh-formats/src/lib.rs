//! File formats: CSV and XLSX reading today; images, JSON Lines, COCO and YOLO later.
//!
//! Every file is treated as hostile. Readers take explicit limits and fail with a plain message
//! instead of using unbounded memory.

mod csv_read;
mod csv_write;
mod xlsx_guard;
mod xlsx_read;

pub use csv_read::{CsvError, CsvLimits, CsvReport, read_csv, sniff_delimiter};
pub use csv_write::{CsvWriteError, CsvWriteOptions, neutralise_cell, write_csv};
pub use xlsx_read::{
    XlsxBook, XlsxCell, XlsxContents, XlsxError, XlsxLimits, XlsxSheet, XlsxValue,
};
