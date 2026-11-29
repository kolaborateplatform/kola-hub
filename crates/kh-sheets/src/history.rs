//! Undo and redo. An edit keeps only what it needs to be taken back, never a copy of the workbook.

use std::collections::BTreeMap;

use crate::graph::gkey;
use crate::model::{Cell, Key};
use crate::refs::Shape;
use crate::workbook::Workbook;

/// Edits kept for undo.
const MAX_UNDO: usize = 200;

/// A cell as it was before an edit.
pub(crate) struct Change {
    pub sheet: usize,
    pub key: Key,
    pub cell: Option<Cell>,
}

/// What a row or column edit took out or rewrote, so it can be put back.
#[derive(Default)]
pub(crate) struct Snapshot {
    /// Cells that were deleted or pushed off the grid, at their old place.
    pub removed: Vec<(Key, Cell)>,
    /// Formulas on any sheet whose text was rewritten, as they were, at their old place.
    pub rewritten: Vec<(usize, Key, Cell)>,
    pub widths: BTreeMap<u32, f32>,
}

pub(crate) enum Edit {
    Cells(Vec<Change>),
    Shape {
        sheet: usize,
        shape: Shape,
        snap: Snapshot,
    },
    Layout {
        sheet: usize,
        widths: BTreeMap<u32, f32>,
        frozen_rows: u32,
    },
}

#[derive(Default)]
pub(crate) struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl History {
    pub(crate) fn push(&mut self, edit: Edit) {
        if matches!(&edit, Edit::Cells(c) if c.is_empty()) {
            return;
        }
        self.redo.clear();
        self.undo.push(edit);
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
    }
}

impl Workbook {
    /// Whether there is an edit to take back.
    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    /// Whether there is an undone edit to do again.
    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    /// Takes back the last edit. Returns false if there was none.
    pub fn undo(&mut self) -> bool {
        let Some(edit) = self.history.undo.pop() else {
            return false;
        };
        let opposite = self.reverse(edit);
        self.history.redo.push(opposite);
        self.compact_graph();
        true
    }

    /// Does the last undone edit again. Returns false if there was none.
    pub fn redo(&mut self) -> bool {
        let Some(edit) = self.history.redo.pop() else {
            return false;
        };
        let opposite = match edit {
            Edit::Shape { sheet, shape, .. } => {
                let snap = self.shape_forward(sheet, shape);
                Edit::Shape { sheet, shape, snap }
            }
            other => self.reverse(other),
        };
        self.history.undo.push(opposite);
        self.compact_graph();
        true
    }

    /// Undoes `edit` and returns what undoes that.
    fn reverse(&mut self, edit: Edit) -> Edit {
        match edit {
            Edit::Cells(changes) => Edit::Cells(self.reverse_cells(changes)),
            Edit::Layout {
                sheet,
                widths,
                frozen_rows,
            } => {
                let s = &mut self.sheets[sheet];
                Edit::Layout {
                    sheet,
                    widths: std::mem::replace(&mut s.widths, widths),
                    frozen_rows: std::mem::replace(&mut s.frozen_rows, frozen_rows),
                }
            }
            Edit::Shape { sheet, shape, snap } => {
                self.shape_backward(sheet, shape, snap);
                Edit::Shape {
                    sheet,
                    shape,
                    snap: Snapshot::default(),
                }
            }
        }
    }

    fn reverse_cells(&mut self, changes: Vec<Change>) -> Vec<Change> {
        let mut inverse = Vec::with_capacity(changes.len());
        let mut seeds = Vec::with_capacity(changes.len());
        for ch in changes.into_iter().rev() {
            let now = self.sheets[ch.sheet].cells.get(&ch.key).cloned();
            seeds.push(gkey(ch.sheet, ch.key.0, ch.key.1));
            self.store(ch.sheet, ch.key, ch.cell);
            inverse.push(Change {
                sheet: ch.sheet,
                key: ch.key,
                cell: now,
            });
        }
        self.recalc(&seeds);
        inverse
    }
}
