//! Inserting and deleting rows and columns, and rewriting every reference that points past them.

use std::collections::BTreeMap;

use kh_calc::{MAX_COLUMNS, MAX_ROWS};

use crate::error::SheetsError;
use crate::fx::FxMap;
use crate::history::{Edit, Snapshot};
use crate::journal::Entry;
use crate::model::{Content, compile};
use crate::refs::{Axis, Shape, adjust_formula};
use crate::workbook::Workbook;

impl Workbook {
    /// Inserts `count` empty rows before row `at`. References to cells below move down.
    pub fn insert_rows(&mut self, sheet: usize, at: u32, count: u32) -> Result<(), SheetsError> {
        self.shape(sheet, Axis::Row, at, count, true)
    }

    /// Deletes `count` rows from row `at`. References into them become `#REF!`.
    pub fn delete_rows(&mut self, sheet: usize, at: u32, count: u32) -> Result<(), SheetsError> {
        self.shape(sheet, Axis::Row, at, count, false)
    }

    /// Inserts `count` empty columns before column `at`.
    pub fn insert_columns(&mut self, sheet: usize, at: u32, count: u32) -> Result<(), SheetsError> {
        self.shape(sheet, Axis::Column, at, count, true)
    }

    /// Deletes `count` columns from column `at`.
    pub fn delete_columns(&mut self, sheet: usize, at: u32, count: u32) -> Result<(), SheetsError> {
        self.shape(sheet, Axis::Column, at, count, false)
    }

    fn shape(
        &mut self,
        sheet: usize,
        axis: Axis,
        at: u32,
        count: u32,
        insert: bool,
    ) -> Result<(), SheetsError> {
        self.run(Entry::Shape {
            sheet,
            axis,
            at,
            count,
            insert,
        })
    }

    pub(crate) fn exec_shape(
        &mut self,
        sheet: usize,
        axis: Axis,
        at: u32,
        count: u32,
        insert: bool,
    ) -> Result<(), SheetsError> {
        self.sheet_ok(sheet)?;
        let limit = match axis {
            Axis::Row => MAX_ROWS,
            Axis::Column => MAX_COLUMNS,
        };
        if at >= limit {
            return Err(SheetsError::OutsideGrid);
        }
        let count = count.min(limit - at);
        if count == 0 {
            return Ok(());
        }
        let shape = Shape {
            axis,
            at,
            count,
            insert,
        };
        let snap = self.shape_forward(sheet, shape);
        self.history.push(Edit::Shape { sheet, shape, snap });
        Ok(())
    }

    /// Does the edit and works everything out again.
    pub(crate) fn shape_forward(&mut self, sheet: usize, shape: Shape) -> Snapshot {
        let mut snap = Snapshot {
            widths: self.sheets[sheet].widths.clone(),
            charts: self.sheets[sheet].charts.clone(),
            ..Snapshot::default()
        };
        self.rewrite_formulas(sheet, &shape, &mut snap);
        self.shift_cells(sheet, &shape, &mut snap);
        self.recalc_all();
        snap
    }

    /// Takes the edit back: the opposite edit, then everything it took out and rewrote.
    pub(crate) fn shape_backward(&mut self, sheet: usize, shape: Shape, snap: Snapshot) {
        let opposite = Shape {
            insert: !shape.insert,
            ..shape
        };
        self.shift_cells(sheet, &opposite, &mut Snapshot::default());
        for (key, cell) in snap.removed {
            self.store(sheet, key, Some(cell));
        }
        for (s, key, cell) in snap.rewritten {
            self.store(s, key, Some(cell));
        }
        self.sheets[sheet].widths = snap.widths;
        self.sheets[sheet].charts = snap.charts;
        self.recalc_all();
    }

    fn rewrite_formulas(&mut self, target: usize, shape: &Shape, snap: &mut Snapshot) {
        let names = self.names();
        let resolve = |n: &str| names.iter().position(|x| x == n);
        for (i, data) in self.sheets.iter_mut().enumerate() {
            let ctx = &self.contexts[i];
            for (key, cell) in data.cells.iter_mut() {
                let Content::Formula(f) = &cell.content else {
                    continue;
                };
                let text = adjust_formula(&f.text, i, target, shape, &resolve);
                if text == f.text {
                    continue;
                }
                let old = cell.clone();
                if let Content::Formula(f) = &mut cell.content {
                    f.state = compile(&text, ctx);
                    f.text = text;
                }
                snap.rewritten.push((i, *key, old));
            }
        }
    }

    fn shift_cells(&mut self, sheet: usize, shape: &Shape, snap: &mut Snapshot) {
        let data = &mut self.sheets[sheet];
        let old = std::mem::take(&mut data.cells);
        let mut moved: FxMap<_, _> = FxMap::default();
        moved.reserve(old.len());
        for (key, cell) in old {
            let pos = match shape.axis {
                Axis::Row => key.1,
                Axis::Column => key.0,
            };
            match shape.adjust(pos, pos) {
                Some((new, _)) if shape.axis == Axis::Row => {
                    moved.insert((key.0, new), cell);
                }
                Some((new, _)) => {
                    moved.insert((new, key.1), cell);
                }
                None => snap.removed.push((key, cell)),
            }
        }
        self.total -= snap.removed.len().min(self.total);
        data.cells = moved;
        if shape.axis == Axis::Column {
            let widths: BTreeMap<u32, f32> = std::mem::take(&mut data.widths)
                .into_iter()
                .filter_map(|(c, w)| shape.adjust(c, c).map(|(n, _)| (n, w)))
                .collect();
            data.widths = widths;
        }
        data.charts.retain_mut(|chart| {
            let r = chart.range.norm();
            match shape.axis {
                Axis::Row => {
                    let Some((row0, row1)) = shape.adjust(r.row0, r.row1) else {
                        return false;
                    };
                    let min_rows = if chart.header { 1 } else { 0 };
                    if row1 < row0.saturating_add(min_rows) {
                        return false;
                    }
                    chart.range = crate::model::Range { row0, row1, ..r };
                    true
                }
                Axis::Column => {
                    let Some((col0, col1)) = shape.adjust(r.col0, r.col1) else {
                        return false;
                    };
                    if col1 <= col0 {
                        return false;
                    }
                    chart.range = crate::model::Range { col0, col1, ..r };
                    true
                }
            }
        });
        data.used_cols = data.cells.keys().map(|k| k.0 + 1).max().unwrap_or(0);
        data.used_rows = data.cells.keys().map(|k| k.1 + 1).max().unwrap_or(0);
    }
}
