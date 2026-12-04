//! The log of edits kept for crash recovery. Every edit that worked is one line of JSON; replaying
//! the lines over the same starting workbook gives the workbook back.

use serde::{Deserialize, Serialize};

use crate::chart::SheetChartKind;
use crate::edits::Block;
use crate::error::SheetsError;
use crate::find_sort::{FindOptions, SortKey};
use crate::model::{NumberFormat, Range};
use crate::refs::Axis;
use crate::sheet_ops::SheetOp;
use crate::workbook::Workbook;

/// The version of the line format. A newer log is refused, not guessed at.
pub const JOURNAL_VERSION: u32 = 1;

/// One edit, as written to the log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub(crate) enum Entry {
    AddSheet {
        name: String,
    },
    SetCell {
        sheet: usize,
        col: u32,
        row: u32,
        input: String,
    },
    Paste {
        sheet: usize,
        col: u32,
        row: u32,
        block: Block,
    },
    Clear {
        sheet: usize,
        range: Range,
    },
    FillDown {
        sheet: usize,
        range: Range,
    },
    FillRight {
        sheet: usize,
        range: Range,
    },
    Shape {
        sheet: usize,
        axis: Axis,
        at: u32,
        count: u32,
        insert: bool,
    },
    SetFormat {
        sheet: usize,
        range: Range,
        format: NumberFormat,
    },
    SetColumnWidth {
        sheet: usize,
        col: u32,
        width: f32,
    },
    SetFrozenRows {
        sheet: usize,
        rows: u32,
    },
    Replace {
        sheet: usize,
        range: Option<Range>,
        find: String,
        with: String,
        opts: FindOptions,
    },
    Sort {
        sheet: usize,
        range: Range,
        by: u32,
        descending: bool,
        header: bool,
    },
    SortBy {
        sheet: usize,
        range: Range,
        keys: Vec<SortKey>,
        header: bool,
    },
    RenameSheet {
        sheet: usize,
        name: String,
    },
    DeleteSheet {
        sheet: usize,
    },
    MoveSheet {
        from: usize,
        to: usize,
    },
    AddChart {
        sheet: usize,
        id: u64,
        kind: SheetChartKind,
        range: Range,
        header: bool,
        title: String,
    },
    RemoveChart {
        sheet: usize,
        id: u64,
    },
    Undo,
    Redo,
}

#[derive(Serialize, Deserialize)]
struct Header {
    journal: String,
    version: u32,
}

const JOURNAL_NAME: &str = "kh-sheets";

/// The first line of a new log.
pub fn journal_header() -> String {
    let header = Header {
        journal: JOURNAL_NAME.to_string(),
        version: JOURNAL_VERSION,
    };
    serde_json::to_string(&header).unwrap_or_default()
}

impl Workbook {
    /// Does an edit and, if it worked, remembers it for the log.
    pub(crate) fn run(&mut self, entry: Entry) -> Result<(), SheetsError> {
        self.exec(&entry)?;
        if !self.replaying {
            self.pending.push(entry);
        }
        Ok(())
    }

    fn exec(&mut self, entry: &Entry) -> Result<(), SheetsError> {
        match entry {
            Entry::AddSheet { name } => self.exec_add_sheet(name),
            Entry::SetCell {
                sheet,
                col,
                row,
                input,
            } => self.exec_set_cell(*sheet, *col, *row, input),
            Entry::Paste {
                sheet,
                col,
                row,
                block,
            } => self.exec_paste(*sheet, *col, *row, block),
            Entry::Clear { sheet, range } => self.exec_clear(*sheet, *range),
            Entry::FillDown { sheet, range } => self.exec_fill(*sheet, *range, true),
            Entry::FillRight { sheet, range } => self.exec_fill(*sheet, *range, false),
            Entry::Shape {
                sheet,
                axis,
                at,
                count,
                insert,
            } => self.exec_shape(*sheet, *axis, *at, *count, *insert),
            Entry::SetFormat {
                sheet,
                range,
                format,
            } => self.exec_format(*sheet, *range, format),
            Entry::SetColumnWidth { sheet, col, width } => self.exec_width(*sheet, *col, *width),
            Entry::SetFrozenRows { sheet, rows } => self.exec_frozen(*sheet, *rows),
            Entry::Replace { .. } => self.exec_replace_entry(entry).map(|_| ()),
            Entry::Sort {
                sheet,
                range,
                by,
                descending,
                header,
            } => self.exec_sort(
                *sheet,
                *range,
                &[SortKey {
                    col: *by,
                    descending: *descending,
                }],
                *header,
            ),
            Entry::SortBy {
                sheet,
                range,
                keys,
                header,
            } => self.exec_sort(*sheet, *range, keys, *header),
            Entry::RenameSheet { sheet, name } => self.exec_sheet_op(SheetOp::Rename {
                sheet: *sheet,
                name: name.clone(),
            }),
            Entry::DeleteSheet { sheet } => self.exec_sheet_op(SheetOp::Delete { sheet: *sheet }),
            Entry::MoveSheet { from, to } => self.exec_sheet_op(SheetOp::Move {
                from: *from,
                to: *to,
            }),
            Entry::AddChart {
                sheet,
                id,
                kind,
                range,
                header,
                title,
            } => self.exec_add_chart(*sheet, *id, *kind, *range, *header, title),
            Entry::RemoveChart { sheet, id } => self.exec_remove_chart(*sheet, *id),
            Entry::Undo => {
                self.do_undo();
                Ok(())
            }
            Entry::Redo => {
                self.do_redo();
                Ok(())
            }
        }
    }

    /// The edits made since the last call, one line each, to append to the log file. The caller
    /// writes the header line from [`journal_header`] first and flushes after each append.
    pub fn take_journal(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending)
            .iter()
            .filter_map(|e| serde_json::to_string(e).ok())
            .collect()
    }

    /// Replays a log over this workbook, which must be the one the log was started from. A last
    /// line cut short by a crash is ignored. Returns how many edits were replayed. Replayed edits
    /// are not logged again.
    pub fn replay_journal(&mut self, text: &str) -> Result<usize, SheetsError> {
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let Some(first) = lines.first() else {
            return Ok(0);
        };
        let header: Header =
            serde_json::from_str(first).map_err(|_| SheetsError::JournalDamaged(1))?;
        if header.journal != JOURNAL_NAME {
            return Err(SheetsError::JournalDamaged(1));
        }
        if header.version > JOURNAL_VERSION {
            return Err(SheetsError::JournalVersion(header.version));
        }
        self.replaying = true;
        let result = self.replay_lines(&lines[1..]);
        self.replaying = false;
        result
    }

    fn replay_lines(&mut self, lines: &[&str]) -> Result<usize, SheetsError> {
        let mut applied = 0;
        for (i, line) in lines.iter().enumerate() {
            match serde_json::from_str::<Entry>(line) {
                Ok(entry) => self.exec(&entry)?,
                Err(_) if i + 1 == lines.len() => break,
                Err(_) => return Err(SheetsError::JournalDamaged(i + 2)),
            }
            applied += 1;
        }
        Ok(applied)
    }
}
