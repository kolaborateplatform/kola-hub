//! Sheets: the spreadsheet engine behind the Sheets tool.
//!
//! A [`Workbook`] holds several sheets of cells. Formulas stay as text and are calculated by
//! `kh-calc`; one this engine cannot calculate keeps the value the file saved, marked as saved,
//! and is written back unchanged. Edits (typing, paste, fill, inserting and deleting rows and
//! columns) can be undone and redone, only the formulas an edit can change are worked out again,
//! and every edit is one line of a log that can be replayed after a crash.
//!
//! Nothing here touches files or paths: callers pass tables and bytes in and take values out.

mod chart;
mod edits;
mod error;
mod export;
mod filter_view;
mod find_sort;
mod format;
mod fx;
mod graph;
mod history;
mod journal;
mod load;
mod model;
mod recalc;
mod refs;
mod sheet_ops;
mod structure;
mod workbook;

pub use chart::{
    MAX_CHART_POINTS, MAX_CHART_SERIES, MAX_CHARTS_PER_SHEET, SheetChart, SheetChartData,
    SheetChartKind, SheetChartSeries,
};
pub use edits::{Block, BlockCell, BlockValue};
pub use error::{MAX_CELL_CHARS, MAX_FILLED_CELLS, MAX_SHEETS, SheetsError};
pub use filter_view::{
    FilterPage, FilterQuery, FilterRow, FilterRule, FilterTest, MAX_FILTER_RULES,
};
pub use find_sort::{FindOptions, MAX_SORT_KEYS, ReplaceReport, SortKey};
pub use journal::{JOURNAL_VERSION, journal_header};
pub use model::{
    CellView, ColumnWidth, ExportCell, ExportValue, NumberFormat, Range, SheetExport, ValueKind,
    WindowView,
};
pub use refs::Axis;
pub use workbook::{DEFAULT_COLUMN_WIDTH, Workbook};

#[cfg(test)]
mod tests;
