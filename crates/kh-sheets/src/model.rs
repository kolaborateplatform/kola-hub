//! The data the engine keeps: cells, sheets, number formats and what the grid reads.

use std::collections::BTreeMap;
use std::sync::Arc;

use kh_calc::{Expr, FUNCTIONS, RefContext, Value, parse_formula_in};
use serde::{Deserialize, Serialize};

use crate::chart::SheetChart;
use crate::fx::FxMap;
use crate::refs::has_ref_error;

/// A cell position inside one sheet: (column, row), both counted from zero.
pub(crate) type Key = (u32, u32);

/// How a number is shown. The stored value never changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NumberFormat {
    /// As the value is.
    General,
    /// `1,234.50`
    #[serde(rename_all = "camelCase")]
    Number {
        /// Digits after the point.
        decimals: u8,
        /// Group thousands with commas.
        thousands: bool,
    },
    /// `12.5%` for 0.125
    #[serde(rename_all = "camelCase")]
    Percent {
        /// Digits after the point.
        decimals: u8,
    },
    /// `UGX 1,234`
    #[serde(rename_all = "camelCase")]
    Currency {
        /// Three-letter currency code, such as `UGX`.
        code: String,
        /// Digits after the point; shillings use none.
        decimals: u8,
    },
    /// `2026-11-29` for a date number.
    Date,
}

/// What a formula became when it was read.
#[derive(Debug, Clone)]
pub(crate) enum State {
    /// Understood: it can be calculated.
    Ready(Expr),
    /// It points at a cell that was deleted.
    RefError,
    /// The engine cannot calculate it. Its text is kept and written back unchanged.
    Unreadable,
}

#[derive(Debug, Clone)]
pub(crate) struct Formula {
    /// Without the leading `=`.
    pub text: String,
    pub state: State,
    /// The value the file had saved for it, shown (marked as saved) when it cannot be calculated.
    pub kept: Option<Value>,
}

#[derive(Debug, Clone)]
pub(crate) enum Content {
    Literal,
    Formula(Box<Formula>),
}

#[derive(Debug, Clone)]
pub(crate) struct Cell {
    pub content: Content,
    /// The value shown: the literal itself, or the formula's latest answer.
    pub value: Value,
    /// True when `value` is the one saved in the file, not worked out here.
    pub saved: bool,
    pub format: Option<Arc<NumberFormat>>,
}

impl Cell {
    pub(crate) fn literal(value: Value) -> Cell {
        Cell {
            content: Content::Literal,
            value,
            saved: false,
            format: None,
        }
    }

    pub(crate) fn formula(text: String, state: State, kept: Option<Value>) -> Cell {
        Cell {
            content: Content::Formula(Box::new(Formula { text, state, kept })),
            value: Value::Empty,
            saved: false,
            format: None,
        }
    }

    pub(crate) fn is_formula(&self) -> bool {
        matches!(self.content, Content::Formula(_))
    }

    /// A cell with nothing in it and no format is not stored at all.
    pub(crate) fn is_blank(&self) -> bool {
        matches!(self.content, Content::Literal)
            && self.value == Value::Empty
            && self.format.is_none()
    }
}

/// Whether every function the formula calls is one the engine has.
fn all_known(e: &Expr) -> bool {
    match e {
        Expr::Call(name, args) => FUNCTIONS.contains(&name.as_str()) && args.iter().all(all_known),
        Expr::Neg(x) | Expr::Percent(x) => all_known(x),
        Expr::Binary(_, x, y) | Expr::Compare(_, x, y) => all_known(x) && all_known(y),
        _ => true,
    }
}

/// Reads formula text into what the engine can do with it.
pub(crate) fn compile(text: &str, ctx: &RefContext) -> State {
    if has_ref_error(text) {
        return State::RefError;
    }
    match parse_formula_in(text, ctx) {
        Ok(e) if all_known(&e) => State::Ready(e),
        _ => State::Unreadable,
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SheetData {
    pub name: String,
    pub cells: FxMap<Key, Cell>,
    /// Column widths in characters, for the columns that are not the default.
    pub widths: BTreeMap<u32, f32>,
    pub frozen_rows: u32,
    /// One past the last column and row that hold a cell. Only ever too large, never too small,
    /// until the next row or column is inserted or deleted.
    pub used_cols: u32,
    pub used_rows: u32,
    /// Charts built from ranges on this sheet.
    pub charts: Vec<SheetChart>,
}

/// A block of cells, inclusive at both ends. Either corner may come first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Range {
    /// First column.
    pub col0: u32,
    /// First row.
    pub row0: u32,
    /// Last column.
    pub col1: u32,
    /// Last row.
    pub row1: u32,
}

impl Range {
    /// One cell.
    pub fn cell(col: u32, row: u32) -> Range {
        Range {
            col0: col,
            row0: row,
            col1: col,
            row1: row,
        }
    }

    /// Returns the range with `col0 <= col1` and `row0 <= row1`.
    pub fn norm(self) -> Range {
        Range {
            col0: self.col0.min(self.col1),
            row0: self.row0.min(self.row1),
            col1: self.col0.max(self.col1),
            row1: self.row0.max(self.row1),
        }
    }
}

/// What kind of thing a cell shows, for alignment and colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ValueKind {
    /// Nothing.
    Empty,
    /// A number.
    Number,
    /// Text.
    Text,
    /// A truth value.
    Bool,
    /// An error such as `#DIV/0!`.
    Error,
}

/// One cell as the grid draws it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellView {
    /// The text to draw, with the number format applied.
    pub text: String,
    /// What the value is.
    pub kind: ValueKind,
    /// The formula with its `=`, for the edit bar. `None` for a plain value.
    pub formula: Option<String>,
    /// What the editor starts with: the formula, or the value without its number format.
    pub input: String,
    /// True when the number is the one saved in the file because this engine cannot calculate the
    /// formula. The grid should say so.
    pub saved: bool,
    /// How numbers in the cell are shown.
    pub format: NumberFormat,
}

/// A rectangle of cells for the grid, with the sheet's layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowView {
    /// First column in `rows`.
    pub col0: u32,
    /// First row in `rows`.
    pub row0: u32,
    /// The cells, row by row.
    pub rows: Vec<Vec<CellView>>,
    /// Columns and rows the sheet reaches, for the scroll bars.
    pub columns: u32,
    /// Rows the sheet reaches.
    pub total_rows: u32,
    /// Rows frozen at the top.
    pub frozen_rows: u32,
    /// Widths of the columns in this window, in characters.
    pub widths: Vec<f32>,
}

/// What `kh-formats` should hand to an Excel writer: a cell with its formula and value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum ExportValue {
    /// Nothing.
    Empty,
    /// A number.
    Number(f64),
    /// Text. Never a formula, even when it starts with `=`.
    Text(String),
    /// A truth value.
    Bool(bool),
    /// An error, spelled as shown, such as `#DIV/0!`.
    Error(String),
}

/// One cell for the writer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportCell {
    /// Zero-based column.
    pub col: u32,
    /// Zero-based row.
    pub row: u32,
    /// The formula without its `=`, written back as it was read or typed.
    pub formula: Option<String>,
    /// The value to store next to the formula.
    pub value: ExportValue,
    /// How to show a number.
    pub format: NumberFormat,
}

/// A column width for the writer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnWidth {
    /// Zero-based column.
    pub col: u32,
    /// Width in characters.
    pub width: f32,
}

/// One sheet for the writer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetExport {
    /// The sheet name.
    pub name: String,
    /// Filled cells, by row then column.
    pub cells: Vec<ExportCell>,
    /// Column widths that are not the default.
    pub column_widths: Vec<ColumnWidth>,
    /// Rows frozen at the top.
    pub frozen_rows: u32,
    /// Charts on this sheet.
    pub charts: Vec<SheetChart>,
}
