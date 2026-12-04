//! Undo and redo. An edit keeps only what it needs to be taken back, never a copy of the workbook.

use std::collections::BTreeMap;

use crate::chart::SheetChart;
use crate::graph::gkey;
use crate::journal::Entry;
use crate::model::SheetData;
use crate::model::{Cell, Key};
use crate::refs::Shape;
use crate::sheet_ops::SheetOp;
use crate::workbook::Workbook;

/// Edits kept for undo.
const MAX_UNDO: usize = 200;
/// Cells the undo list may hold between all its edits, so a few huge pastes cannot pile up. The
/// newest edit is always kept.
const MAX_UNDO_CELLS: usize = 500_000;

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
    pub charts: Vec<SheetChart>,
}

/// What a sheet rename, delete or move changed, so it can be put back.
#[derive(Default)]
pub(crate) struct SheetSnap {
    pub old_name: String,
    /// The deleted sheet, with all its cells.
    pub removed: Option<SheetData>,
    /// Formulas whose text was rewritten, as they were, at their old sheet number.
    pub rewritten: Vec<(usize, Key, Cell)>,
}

pub(crate) enum Edit {
    SheetOp {
        op: SheetOp,
        snap: SheetSnap,
    },
    /// A sheet was added at the end; undoing removes it.
    AddSheet {
        name: String,
    },
    /// The last sheet was taken off by an undo; redoing puts it back.
    RemoveSheet {
        name: String,
    },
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
    Charts {
        sheet: usize,
        charts: Vec<SheetChart>,
    },
}

#[derive(Default)]
pub(crate) struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl Edit {
    /// How many cells this edit keeps so it can be taken back.
    fn weight(&self) -> usize {
        match self {
            Edit::Cells(c) => c.len(),
            Edit::Shape { snap, .. } => 1 + snap.removed.len() + snap.rewritten.len(),
            Edit::SheetOp { snap, .. } => {
                1 + snap.rewritten.len() + snap.removed.as_ref().map_or(0, |s| s.cells.len())
            }
            _ => 1,
        }
    }
}

impl History {
    pub(crate) fn push(&mut self, edit: Edit) {
        if matches!(&edit, Edit::Cells(c) if c.is_empty()) {
            return;
        }
        self.redo.clear();
        self.undo.push(edit);
        let mut weight = self.weight();
        while self.undo.len() > 1 && (self.undo.len() > MAX_UNDO || weight > MAX_UNDO_CELLS) {
            weight -= self.undo.remove(0).weight();
        }
    }

    fn weight(&self) -> usize {
        self.undo.iter().chain(&self.redo).map(Edit::weight).sum()
    }
}

impl Workbook {
    /// Cells the undo and redo lists hold on to, for counting memory.
    pub fn history_cells(&self) -> usize {
        self.history.weight()
    }

    /// Drops the undone edits, so an edit that was taken back and refused cannot be done again.
    pub fn forget_redo(&mut self) {
        self.history.redo.clear();
    }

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
        let done = self.do_undo();
        if done && !self.replaying {
            self.pending.push(Entry::Undo);
        }
        done
    }

    pub(crate) fn do_undo(&mut self) -> bool {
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
        let done = self.do_redo();
        if done && !self.replaying {
            self.pending.push(Entry::Redo);
        }
        done
    }

    pub(crate) fn do_redo(&mut self) -> bool {
        let Some(edit) = self.history.redo.pop() else {
            return false;
        };
        let opposite = match edit {
            Edit::Shape { sheet, shape, .. } => {
                let snap = self.shape_forward(sheet, shape);
                Edit::Shape { sheet, shape, snap }
            }
            Edit::SheetOp { op, .. } => {
                let snap = self.sheet_forward(&op);
                Edit::SheetOp { op, snap }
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
            Edit::AddSheet { name } => {
                self.remove_last_sheet();
                Edit::RemoveSheet { name }
            }
            Edit::RemoveSheet { name } => {
                // The name was valid when the sheet was first added and nothing can have taken it.
                let _ = self.push_sheet(&name);
                self.recalc_all();
                Edit::AddSheet { name }
            }
            Edit::SheetOp { op, snap } => {
                self.sheet_backward(&op, snap);
                Edit::SheetOp {
                    op,
                    snap: SheetSnap::default(),
                }
            }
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
            Edit::Charts { sheet, charts } => {
                let s = &mut self.sheets[sheet];
                Edit::Charts {
                    sheet,
                    charts: std::mem::replace(&mut s.charts, charts),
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
