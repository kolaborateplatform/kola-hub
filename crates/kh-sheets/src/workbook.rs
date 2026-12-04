//! The workbook: sheets, reading cells for the grid, and the one place cells are stored.

use std::sync::Arc;

use kh_calc::{MAX_COLUMNS, MAX_ROWS, RefContext, Value};

use crate::error::{MAX_CELL_CHARS, MAX_FILLED_CELLS, MAX_SHEETS, SheetsError};
use crate::format::{display, kind};
use crate::graph::{Graph, gkey};
use crate::history::{Change, Edit, History};
use crate::journal::Entry;
use crate::model::{
    Cell, CellView, Content, Key, NumberFormat, SheetData, State, ValueKind, WindowView, compile,
};

/// Width of a column nobody resized, in characters.
pub const DEFAULT_COLUMN_WIDTH: f32 = 8.43;
/// Most rows one window read returns.
const MAX_WINDOW_ROWS: u32 = 1_000;
/// Most columns one window read returns.
const MAX_WINDOW_COLUMNS: u32 = 256;
/// Longest sheet name, as in Excel.
pub(crate) const MAX_SHEET_NAME_CHARS: usize = 31;

/// Several sheets of cells, with formulas, undo and a log of edits.
pub struct Workbook {
    pub(crate) sheets: Vec<SheetData>,
    pub(crate) contexts: Vec<RefContext>,
    pub(crate) graph: Graph,
    pub(crate) total: usize,
    pub(crate) history: History,
    pub(crate) pending: Vec<Entry>,
    pub(crate) replaying: bool,
    pub(crate) next_chart_id: u64,
}

impl Default for Workbook {
    fn default() -> Self {
        Workbook::new()
    }
}

/// What a person typed as a cell value: a number, `TRUE` or `FALSE`, or text.
pub(crate) fn typed_value(input: &str) -> Value {
    let t = input.trim();
    if t.is_empty() {
        return Value::Empty;
    }
    if let Ok(n) = t.parse::<f64>()
        && n.is_finite()
    {
        return Value::Num(n);
    }
    match t.to_ascii_uppercase().as_str() {
        "TRUE" => Value::Bool(true),
        "FALSE" => Value::Bool(false),
        _ => Value::Text(input.to_string()),
    }
}

pub(crate) fn check_text(text: &str) -> Result<(), SheetsError> {
    let long = text.len() > MAX_CELL_CHARS * 4
        || (text.len() > MAX_CELL_CHARS && text.chars().count() > MAX_CELL_CHARS);
    if long {
        Err(SheetsError::TextTooLong)
    } else {
        Ok(())
    }
}

pub(crate) fn check_cell(col: u32, row: u32) -> Result<(), SheetsError> {
    if col < MAX_COLUMNS && row < MAX_ROWS {
        Ok(())
    } else {
        Err(SheetsError::OutsideGrid)
    }
}

impl Workbook {
    /// A workbook with no sheets.
    pub fn new() -> Self {
        Workbook {
            sheets: Vec::new(),
            contexts: Vec::new(),
            graph: Graph::default(),
            total: 0,
            history: History::default(),
            pending: Vec::new(),
            replaying: false,
            next_chart_id: 1,
        }
    }

    /// Adds an empty sheet at the end and returns its number.
    pub fn add_sheet(&mut self, name: &str) -> Result<usize, SheetsError> {
        let entry = Entry::AddSheet {
            name: name.to_string(),
        };
        self.run(entry)?;
        Ok(self.sheets.len() - 1)
    }

    /// Adds a sheet and lets it be undone.
    pub(crate) fn exec_add_sheet(&mut self, name: &str) -> Result<(), SheetsError> {
        self.push_sheet(name)?;
        self.history.push(Edit::AddSheet {
            name: name.trim().to_string(),
        });
        Ok(())
    }

    /// Adds a sheet without an undo step, for building a workbook from a file.
    pub(crate) fn push_sheet(&mut self, name: &str) -> Result<(), SheetsError> {
        let name = name.trim();
        let taken = self
            .sheets
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(name));
        if name.is_empty() || name.chars().count() > MAX_SHEET_NAME_CHARS || taken {
            return Err(SheetsError::BadSheetName);
        }
        if self.sheets.len() >= MAX_SHEETS {
            return Err(SheetsError::TooManySheets);
        }
        self.sheets.push(SheetData {
            name: name.to_string(),
            ..SheetData::default()
        });
        self.rebuild_contexts();
        Ok(())
    }

    /// Takes the last sheet off. Its cells were already taken back by earlier undo steps.
    pub(crate) fn remove_last_sheet(&mut self) {
        if let Some(sheet) = self.sheets.pop() {
            self.total -= sheet.cells.len();
            self.rebuild_contexts();
            self.rebuild_graph();
            self.recalc_all();
        }
    }

    pub(crate) fn rebuild_contexts(&mut self) {
        let names: Vec<(String, u32)> = self
            .sheets
            .iter()
            .enumerate()
            .map(|(i, s)| (s.name.to_lowercase(), i as u32 * MAX_COLUMNS))
            .collect();
        self.contexts = (0..self.sheets.len())
            .map(|i| RefContext {
                base: i as u32 * MAX_COLUMNS,
                sheets: names.clone(),
            })
            .collect();
    }

    /// How many sheets there are.
    pub fn sheet_count(&self) -> usize {
        self.sheets.len()
    }

    /// The name of a sheet.
    pub fn sheet_name(&self, sheet: usize) -> Option<&str> {
        self.sheets.get(sheet).map(|s| s.name.as_str())
    }

    /// Cells stored, which counts toward the limit.
    pub fn filled_cells(&self) -> usize {
        self.total
    }

    pub(crate) fn sheet_ok(&self, sheet: usize) -> Result<(), SheetsError> {
        if sheet < self.sheets.len() {
            Ok(())
        } else {
            Err(SheetsError::NoSuchSheet)
        }
    }

    pub(crate) fn context(&self, sheet: usize) -> &RefContext {
        &self.contexts[sheet]
    }

    pub(crate) fn names(&self) -> Vec<String> {
        self.sheets.iter().map(|s| s.name.to_lowercase()).collect()
    }

    /// The last row (zero-based) that holds a cell in any sheet.
    pub(crate) fn max_row(&self) -> u32 {
        let rows = self.sheets.iter().map(|s| s.used_rows).max();
        rows.unwrap_or(0).saturating_sub(1)
    }

    pub(crate) fn room_for(&self, new_cells: usize) -> Result<(), SheetsError> {
        if self.total.saturating_add(new_cells) > MAX_FILLED_CELLS {
            Err(SheetsError::TooManyCells)
        } else {
            Ok(())
        }
    }

    /// Builds the cell a person typed.
    pub(crate) fn typed_cell(&self, sheet: usize, input: &str) -> Result<Cell, SheetsError> {
        check_text(input)?;
        Ok(match input.trim_start().strip_prefix('=') {
            Some(f) => Cell::formula(f.to_string(), compile(f, self.context(sheet)), None),
            None => Cell::literal(typed_value(input)),
        })
    }

    /// Puts or removes one cell, keeping the count, the extent and the read graph right. Does not
    /// work anything out.
    pub(crate) fn store(&mut self, sheet: usize, key: Key, cell: Option<Cell>) {
        let data = &mut self.sheets[sheet];
        let cell = cell.filter(|c| !c.is_blank());
        let Some(cell) = cell else {
            if data.cells.remove(&key).is_some() {
                self.total -= 1;
            }
            return;
        };
        if let Content::Formula(f) = &cell.content
            && let State::Ready(expr) = &f.state
        {
            self.graph.add(gkey(sheet, key.0, key.1), expr);
        }
        data.used_cols = data.used_cols.max(key.0 + 1);
        data.used_rows = data.used_rows.max(key.1 + 1);
        if data.cells.insert(key, cell).is_none() {
            self.total += 1;
        }
    }

    /// Like `store`, and remembers what was there so the change can be undone.
    pub(crate) fn put(
        &mut self,
        changes: &mut Vec<Change>,
        sheet: usize,
        key: Key,
        cell: Option<Cell>,
    ) {
        let before = self.sheets[sheet].cells.get(&key).cloned();
        changes.push(Change {
            sheet,
            key,
            cell: before,
        });
        self.store(sheet, key, cell);
    }

    /// One cell as the grid draws it.
    pub fn cell(&self, sheet: usize, col: u32, row: u32) -> CellView {
        let cell = self
            .sheets
            .get(sheet)
            .and_then(|s| s.cells.get(&(col, row)));
        view(cell)
    }

    /// A rectangle of cells, `rows` by `cols`, starting at (`col0`, `row0`). Sizes are limited and
    /// the rectangle is cut at the edge of the grid.
    pub fn window(
        &self,
        sheet: usize,
        row0: u32,
        col0: u32,
        rows: u32,
        cols: u32,
    ) -> Result<WindowView, SheetsError> {
        self.sheet_ok(sheet)?;
        let data = &self.sheets[sheet];
        let rows = rows.min(MAX_WINDOW_ROWS).min(MAX_ROWS.saturating_sub(row0));
        let cols = cols
            .min(MAX_WINDOW_COLUMNS)
            .min(MAX_COLUMNS.saturating_sub(col0));
        let grid = (row0..row0 + rows)
            .map(|r| {
                (col0..col0 + cols)
                    .map(|c| view(data.cells.get(&(c, r))))
                    .collect()
            })
            .collect();
        let widths = (col0..col0 + cols)
            .map(|c| data.widths.get(&c).copied().unwrap_or(DEFAULT_COLUMN_WIDTH))
            .collect();
        Ok(WindowView {
            col0,
            row0,
            rows: grid,
            columns: data.used_cols,
            total_rows: data.used_rows,
            frozen_rows: data.frozen_rows,
            widths,
        })
    }
}

pub(crate) fn view(cell: Option<&Cell>) -> CellView {
    let Some(cell) = cell else {
        return CellView {
            text: String::new(),
            kind: ValueKind::Empty,
            formula: None,
            input: String::new(),
            saved: false,
            format: NumberFormat::General,
        };
    };
    let formula = match &cell.content {
        Content::Formula(f) => Some(format!("={}", f.text)),
        Content::Literal => None,
    };
    CellView {
        text: display(&cell.value, cell.format.as_deref()),
        kind: kind(&cell.value),
        input: formula
            .clone()
            .unwrap_or_else(|| display(&cell.value, None)),
        formula,
        saved: cell.saved,
        format: cell
            .format
            .as_deref()
            .cloned()
            .unwrap_or(NumberFormat::General),
    }
}

pub(crate) fn arc_format(f: NumberFormat) -> Option<Arc<NumberFormat>> {
    (f != NumberFormat::General).then(|| Arc::new(f))
}
