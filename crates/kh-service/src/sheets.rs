//! Sheets sessions: one workbook per open file, with undo, a crash journal and saving beside the
//! original as Excel or CSV. The screen reads windows of cells and sends edits.

use std::collections::HashMap;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use kh_formats::write_xlsx;
pub use kh_sheets::{
    Axis, Block, FilterPage, FilterQuery, FindOptions, NumberFormat, Range, SheetChartData,
    SheetChartKind, SheetChartSeries, SortKey, WindowView,
};
use kh_sheets::{ReplaceReport, SheetsError, Workbook};
use kh_store::{FileId, Project, ProjectId, SavedFile};
use serde::{Deserialize, Serialize};

use crate::clean::Format;
use crate::docs_files::open_regular;
use crate::docs_journal::Stamp;
use crate::error::{AppError, AppResult};
use crate::projects::{self, FileKind};
use crate::shell::{Ledger, Shell};

mod files;
mod journal;

use files::{check_sheet_name, csv_bytes, safe_stem, save_new_beside, sheets_failure, write_book};

/// Most workbooks open at once. Each holds every cell in memory.
pub const MAX_SHEET_SESSIONS: usize = 2;
/// What one cell costs in memory, with its share of the undo list, as counted against the shared
/// memory budget that Clean also draws on.
const CELL_BYTES: usize = 160;
const KEPT_ASIDE_NOTICE: &str = "Edits from an earlier session do not match this file, so they were not brought back. They are kept in a recovery file ending in .old inside the project's .kola-hub folder.";

type Shared = Arc<Mutex<SheetSession>>;

/// The open workbooks. Held by the shell.
#[derive(Default)]
pub struct SheetSessions {
    open: Mutex<HashMap<String, Shared>>,
    next: AtomicU64,
}

fn locked<T>(mutex: &Mutex<T>) -> AppResult<MutexGuard<'_, T>> {
    mutex.lock().map_err(|_| AppError::internal())
}

struct SheetSession {
    project: Project,
    root: PathBuf,
    file: FileId,
    file_name: String,
    /// The name the person opened, which saved copies are named after, even after the session has
    /// moved on to a saved copy.
    origin_name: String,
    format: Format,
    book: Workbook,
    not_kept: Vec<String>,
    journal: Option<File>,
    journal_bytes: u64,
    /// True when there are edits that are not in a saved file.
    dirty: bool,
    ledger: Arc<Ledger>,
    charged: usize,
    /// A read-only session never reads, writes, sets aside or removes the recovery file.
    read_only: bool,
}

impl Drop for SheetSession {
    fn drop(&mut self) {
        self.ledger.give_back(self.charged);
        // Edits that were saved need no recovery. Unsaved ones stay for the next open.
        if !self.dirty && !self.read_only {
            journal::remove(&self.root, &self.file);
        }
    }
}

/// One file Sheets can open.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetFile {
    /// Id to open it by.
    pub id: FileId,
    /// The file's name.
    pub name: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// `csv` or `xlsx`.
    pub format: Format,
    /// True when the file is too big for Sheets and should be opened in Clean.
    pub too_big: bool,
    /// True when edits from an earlier session can be offered back.
    pub has_recovery: bool,
}

/// How far one sheet reaches.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetInfo {
    /// The tab name.
    pub name: String,
    /// Columns that hold a cell, for the scroll bars.
    pub columns: u32,
    /// Rows that hold a cell.
    pub rows: u32,
    /// Rows frozen at the top.
    pub frozen_rows: u32,
    /// Charts attached to this sheet.
    pub chart_count: usize,
}

/// What the screen shows around the grid.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetsState {
    /// The sheets in tab order.
    pub sheets: Vec<SheetInfo>,
    /// True when a change can be taken back.
    pub can_undo: bool,
    /// True when a taken back change can be put back.
    pub can_redo: bool,
    /// True when there are edits that are not saved in a file.
    pub dirty: bool,
    /// False when edits can no longer be written to the recovery file.
    pub recovery_on: bool,
    /// Cells filled in all sheets, against the limit of one million.
    pub filled_cells: usize,
}

/// A newly opened workbook.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetsSession {
    /// Id for every later call.
    pub session_id: String,
    /// The file's name.
    pub file_name: String,
    /// What the file was read as.
    pub format: Format,
    /// Sheets, edits and undo state.
    pub state: SheetsState,
    /// Things in the file that a saved copy will not hold, in plain words.
    pub not_kept: Vec<String>,
    /// Other things a person should know about how the file was read.
    pub notices: Vec<String>,
    /// Edits brought back from an earlier session that ended without saving. Zero for a normal open.
    pub recovered_edits: usize,
}

/// A copy written beside the original.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetsSaved {
    /// The new file's id and name.
    pub file: SavedFile,
    /// Formulas that reach outside the workbook, which were written as text and will not run.
    pub formulas_kept_as_text: usize,
    /// What the original had, or this copy cannot hold, in plain words.
    pub not_kept: Vec<String>,
    /// The state after saving.
    pub state: SheetsState,
}

/// The state after a find and replace, and what it did.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetsReplaced {
    /// The state after the change.
    pub state: SheetsState,
    /// Cells that changed.
    pub replaced: usize,
    /// Formulas left alone because the new text would not be a formula Sheets can calculate.
    pub skipped: usize,
}

/// Which way to fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FillDirection {
    /// The top row over the rest.
    Down,
    /// The left column over the rest.
    Right,
}

fn memory_failure() -> AppError {
    AppError::new(
        "too-much-memory",
        "There is not enough memory for this spreadsheet. Close another file first, or open it in Clean, which handles large files.",
    )
}

impl SheetSession {
    fn footprint(&self) -> usize {
        (self.book.filled_cells() + self.book.history_cells()).saturating_mul(CELL_BYTES)
    }

    /// Takes any growth from the shared memory budget, and gives back what is no longer held.
    fn recharge(&mut self) -> AppResult<()> {
        let now = self.footprint();
        if now > self.charged {
            self.ledger
                .take(now - self.charged)
                .map_err(|_| memory_failure())?;
        } else {
            self.ledger.give_back(self.charged - now);
        }
        self.charged = now;
        Ok(())
    }

    /// Makes the saved copy the file this session starts from: the recovery file is begun again
    /// for it, so a crash replays only edits made after the save. If the new recovery file cannot
    /// be made, nothing changes: the old one still replays everything over the original, which is
    /// correct, only it offers the saved edits again.
    fn rebase_on(&mut self, saved: &SavedFile) {
        if self.read_only {
            return;
        }
        let begun = self
            .project
            .file_path(&saved.id)
            .ok()
            .and_then(|path| Stamp::of(&path).ok())
            .and_then(|stamp| journal::begin(&self.root, &saved.id, stamp).ok());
        let Some(journal) = begun else {
            self.dirty = false;
            return;
        };
        journal::remove(&self.root, &self.file);
        self.file = saved.id.clone();
        self.file_name = saved.name.clone();
        self.format = Format::Xlsx;
        self.journal_bytes = journal.metadata().map_or(0, |m| m.len());
        self.journal = Some(journal);
        self.dirty = false;
    }

    fn state(&self) -> SheetsState {
        let sheets = (0..self.book.sheet_count())
            .filter_map(|i| {
                let name = self.book.sheet_name(i)?.to_owned();
                let view = self.book.window(i, 0, 0, 0, 0).ok()?;
                Some(SheetInfo {
                    name,
                    columns: view.columns,
                    rows: view.total_rows,
                    frozen_rows: view.frozen_rows,
                    chart_count: self.book.sheet_chart_count(i),
                })
            })
            .collect();
        SheetsState {
            sheets,
            can_undo: self.book.can_undo(),
            can_redo: self.book.can_redo(),
            dirty: self.dirty,
            recovery_on: self.journal.is_some(),
            filled_cells: self.book.filled_cells(),
        }
    }

    /// True when there are unsaved edits and no recovery file is taking them.
    fn would_lose_edits(&self) -> bool {
        self.dirty && !self.read_only && self.journal.is_none()
    }

    /// Writes the edits made since the last call to the recovery file. If that fails recovery is
    /// switched off, and the screen says so; the edit itself stands.
    fn write_journal(&mut self) {
        let lines = self.book.take_journal();
        if lines.is_empty() {
            return;
        }
        self.dirty = true;
        let Some(out) = self.journal.as_mut() else {
            return;
        };
        let size = lines.iter().map(|l| l.len() as u64 + 1).sum::<u64>();
        self.journal_bytes += size;
        if self.journal_bytes > journal::MAX_JOURNAL_BYTES || journal::append(out, &lines).is_err()
        {
            self.journal = None;
        }
    }

    /// Does one change. If the workbook would then be too big for the memory budget, the change is
    /// taken back, forgotten and left out of the recovery file.
    fn change(
        &mut self,
        edit: impl FnOnce(&mut Workbook) -> Result<(), SheetsError>,
        undo_it: fn(&mut Workbook),
    ) -> AppResult<SheetsState> {
        edit(&mut self.book).map_err(|e| sheets_failure(&e))?;
        if let Err(error) = self.recharge() {
            undo_it(&mut self.book);
            drop(self.book.take_journal());
            // The ledger was not raised, so the charge is what the restored workbook holds.
            let _ = self.recharge();
            return Err(error);
        }
        self.write_journal();
        Ok(self.state())
    }

    fn edit(
        &mut self,
        edit: impl FnOnce(&mut Workbook) -> Result<(), SheetsError>,
    ) -> AppResult<SheetsState> {
        self.change(edit, |book| {
            book.undo();
            book.forget_redo();
        })
    }
}

fn with_session<T>(
    shell: &Shell,
    id: &str,
    run: impl FnOnce(&mut SheetSession) -> AppResult<T>,
) -> AppResult<T> {
    let shared = locked(&shell.sheets.open)?
        .get(id)
        .cloned()
        .ok_or_else(AppError::not_found)?;
    let mut session = locked(&shared)?;
    run(&mut session)
}

/// The CSV and Excel files at the top of a project.
pub fn sheets_files(shell: &Shell, project: &ProjectId) -> AppResult<Vec<SheetFile>> {
    let root = shell.root_of(project)?;
    let mut rows = Vec::new();
    for row in projects::files_list(shell, project)? {
        let format = match row.kind {
            FileKind::Csv => Format::Csv,
            FileKind::Xlsx => Format::Xlsx,
            _ => continue,
        };
        rows.push(SheetFile {
            too_big: files::check_size(row.size_bytes, format).is_err(),
            has_recovery: journal::exists(&root, &row.id),
            id: row.id,
            name: row.name,
            size_bytes: row.size_bytes,
            format,
        });
    }
    Ok(rows)
}

/// Opens a file. Edits left by an earlier session that ended without saving are brought back.
pub fn sheets_open(
    shell: &Shell,
    project_id: &ProjectId,
    file: &FileId,
) -> AppResult<SheetsSession> {
    open_session(shell, project_id, file, false)
}

/// Opens a file as it is on disk, for the AI server. Edits the window left in a recovery file are not
/// read, and the recovery file is not made, set aside, written or removed.
pub fn sheets_open_read_only(
    shell: &Shell,
    project_id: &ProjectId,
    file: &FileId,
) -> AppResult<SheetsSession> {
    open_session(shell, project_id, file, true)
}

fn open_session(
    shell: &Shell,
    project_id: &ProjectId,
    file: &FileId,
    read_only: bool,
) -> AppResult<SheetsSession> {
    if locked(&shell.sheets.open)?.len() >= MAX_SHEET_SESSIONS {
        return Err(AppError::new(
            "too-many-open",
            "Two spreadsheets are already open. Close one first.",
        ));
    }
    let project = shell.project(project_id)?;
    let root = shell.root_of(project_id)?;
    let file_name = project.display_name(file)?;
    let (_, len) = open_regular(&project, file)?;
    let stamp = Stamp::of(&project.file_path(file)?)?;
    let loaded = files::load(&project, file, &file_name, len)?;
    let mut notices = loaded.notices;
    let mut book = loaded.book;
    let mut recovered_edits = 0;
    let mut journal_file = None;
    let (found, set_aside) = if read_only {
        (None, false)
    } else {
        journal::find(&root, file, stamp)
    };
    if set_aside {
        notices.push(KEPT_ASIDE_NOTICE.to_owned());
    }
    if let Some(found) = found {
        match book.replay_journal(&found.text) {
            Ok(n) => {
                recovered_edits = n;
                journal_file = journal::reopen(&root, file, found.keep).ok();
            }
            Err(_) => {
                notices.push(
                    "Edits from the last time could not be brought back. The file is shown as it was saved."
                        .to_owned(),
                );
                journal::keep_aside(&root, file);
                book = files::load(&project, file, &file_name, len)?.book;
            }
        }
        // Replayed edits are not logged again.
        drop(book.take_journal());
    }
    let journal_file = match journal_file {
        Some(f) => Some(f),
        None if read_only => None,
        None => journal::begin(&root, file, stamp).ok(),
    };
    let mut session = SheetSession {
        project,
        root,
        file: file.clone(),
        origin_name: file_name.clone(),
        file_name,
        format: loaded.format,
        book,
        not_kept: loaded.not_kept,
        journal_bytes: journal_file
            .as_ref()
            .and_then(|f| f.metadata().ok())
            .map_or(0, |m| m.len()),
        journal: journal_file,
        dirty: recovered_edits > 0,
        ledger: shell.memory(),
        charged: 0,
        read_only,
    };
    session.recharge()?;
    let mut open = locked(&shell.sheets.open)?;
    if open.len() >= MAX_SHEET_SESSIONS {
        return Err(AppError::new(
            "too-many-open",
            "Two spreadsheets are already open. Close one first.",
        ));
    }
    let session_id = format!("w{}", shell.sheets.next.fetch_add(1, Ordering::Relaxed) + 1);
    let view = SheetsSession {
        session_id: session_id.clone(),
        file_name: session.file_name.clone(),
        format: session.format,
        state: session.state(),
        not_kept: session.not_kept.clone(),
        notices,
        recovered_edits,
    };
    open.insert(session_id, Arc::new(Mutex::new(session)));
    Ok(view)
}

/// Closes a workbook and frees it. Unsaved edits stay in the recovery file, and a workbook whose
/// edits are only in memory stays open.
pub fn sheets_close(shell: &Shell, session: &str) -> AppResult<()> {
    let found = locked(&shell.sheets.open)?.get(session).cloned();
    if let Some(found) = found
        && locked(&found)?.would_lose_edits()
    {
        return Err(AppError::new(
            "journal-failed",
            "Your latest changes could not be kept for recovery, so the spreadsheet was left open. Save a copy first.",
        ));
    }
    let removed = locked(&shell.sheets.open)?.remove(session);
    drop(removed);
    Ok(())
}

/// For when the window is closing: the names of open workbooks whose changes cannot be kept.
pub fn sheets_flush_all(shell: &Shell) -> Vec<String> {
    let books: Vec<Shared> = match locked(&shell.sheets.open) {
        Ok(map) => map.values().cloned().collect(),
        Err(_) => return vec!["an open spreadsheet".to_owned()],
    };
    let lost = books.iter().filter_map(|book| match locked(book) {
        Ok(s) => s.would_lose_edits().then(|| s.file_name.clone()),
        Err(_) => Some("an open spreadsheet".to_owned()),
    });
    lost.collect()
}

/// Throws away every edit since the file was opened and starts again from the file.
pub fn sheets_discard_changes(shell: &Shell, session: &str) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        let (_, len) = open_regular(&s.project, &s.file)?;
        let loaded = files::load(&s.project, &s.file, &s.file_name, len)?;
        s.book = loaded.book;
        journal::remove(&s.root, &s.file);
        let stamp = Stamp::of(&s.project.file_path(&s.file)?)?;
        s.journal = journal::begin(&s.root, &s.file, stamp).ok();
        s.journal_bytes = 0;
        s.dirty = false;
        s.recharge()?;
        Ok(s.state())
    })
}

/// The sheets, undo state and whether there is anything unsaved.
pub fn sheets_state(shell: &Shell, session: &str) -> AppResult<SheetsState> {
    with_session(shell, session, |s| Ok(s.state()))
}

/// A rectangle of cells, at most 1,000 rows and 256 columns.
pub fn sheets_window(
    shell: &Shell,
    session: &str,
    sheet: usize,
    row0: u32,
    col0: u32,
    rows: u32,
    cols: u32,
) -> AppResult<WindowView> {
    with_session(shell, session, |s| {
        s.book
            .window(sheet, row0, col0, rows, cols)
            .map_err(|e| sheets_failure(&e))
    })
}

/// Types into one cell. Starting with `=` it is a formula.
pub fn sheets_set_cell(
    shell: &Shell,
    session: &str,
    sheet: usize,
    col: u32,
    row: u32,
    input: &str,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| b.set_cell(sheet, col, row, input))
    })
}

/// Takes cells for a later paste.
pub fn sheets_copy(shell: &Shell, session: &str, sheet: usize, range: Range) -> AppResult<Block> {
    with_session(shell, session, |s| {
        s.book.copy(sheet, range).map_err(|e| sheets_failure(&e))
    })
}

/// Pastes cells taken with `sheets_copy`; formulas move their references.
pub fn sheets_paste(
    shell: &Shell,
    session: &str,
    sheet: usize,
    col: u32,
    row: u32,
    block: Block,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| b.paste(sheet, col, row, block))
    })
}

/// Pastes text from outside, such as rows of tab separated values, as if each piece was typed.
pub fn sheets_paste_text(
    shell: &Shell,
    session: &str,
    sheet: usize,
    col: u32,
    row: u32,
    rows: Vec<Vec<String>>,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| b.paste_text(sheet, col, row, &rows))
    })
}

/// Empties the cells in a range. Their number formats stay.
pub fn sheets_clear(
    shell: &Shell,
    session: &str,
    sheet: usize,
    range: Range,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| s.edit(|b| b.clear(sheet, range)))
}

/// Fills the first row down, or the first column to the right, over the rest of a range.
pub fn sheets_fill(
    shell: &Shell,
    session: &str,
    sheet: usize,
    range: Range,
    direction: FillDirection,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| match direction {
            FillDirection::Down => b.fill_down(sheet, range),
            FillDirection::Right => b.fill_right(sheet, range),
        })
    })
}

/// Replaces text in cells, in `range` or in the whole sheet when there is none. One undo step.
pub fn sheets_replace(
    shell: &Shell,
    session: &str,
    sheet: usize,
    range: Option<Range>,
    find: &str,
    with: &str,
    options: FindOptions,
) -> AppResult<SheetsReplaced> {
    with_session(shell, session, |s| {
        let mut report = ReplaceReport {
            replaced: 0,
            skipped: 0,
        };
        let state = s.edit(|b| {
            report = b.replace_all(sheet, range, find, with, options)?;
            Ok(())
        })?;
        Ok(SheetsReplaced {
            state,
            replaced: report.replaced,
            skipped: report.skipped,
        })
    })
}

/// Sorts the rows of a range by one column. One undo step.
pub fn sheets_sort(
    shell: &Shell,
    session: &str,
    sheet: usize,
    range: Range,
    by: u32,
    descending: bool,
    header: bool,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| b.sort_rows(sheet, range, by, descending, header))
    })
}

/// Sorts the rows of a range by up to 5 columns, in order. One undo step.
pub fn sheets_sort_by(
    shell: &Shell,
    session: &str,
    sheet: usize,
    range: Range,
    keys: Vec<SortKey>,
    header: bool,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| b.sort_rows_by(sheet, range, &keys, header))
    })
}

/// Reads the rows that pass some tests. Changes nothing: no edit, no undo step, no saved file.
pub fn sheets_filter_view(
    shell: &Shell,
    session: &str,
    sheet: usize,
    query: FilterQuery,
) -> AppResult<FilterPage> {
    with_session(shell, session, |s| {
        s.book
            .filter_view(sheet, &query)
            .map_err(|e| sheets_failure(&e))
    })
}

/// Inserts rows or columns before `at`.
pub fn sheets_insert(
    shell: &Shell,
    session: &str,
    sheet: usize,
    axis: Axis,
    at: u32,
    count: u32,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| match axis {
            Axis::Row => b.insert_rows(sheet, at, count),
            Axis::Column => b.insert_columns(sheet, at, count),
        })
    })
}

/// Deletes rows or columns. Formulas that pointed at them show `#REF!`.
pub fn sheets_delete(
    shell: &Shell,
    session: &str,
    sheet: usize,
    axis: Axis,
    at: u32,
    count: u32,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| match axis {
            Axis::Row => b.delete_rows(sheet, at, count),
            Axis::Column => b.delete_columns(sheet, at, count),
        })
    })
}

/// Adds an empty sheet at the end.
pub fn sheets_add_sheet(shell: &Shell, session: &str, name: &str) -> AppResult<SheetsState> {
    check_sheet_name(name)?;
    with_session(shell, session, |s| {
        s.edit(|b| b.add_sheet(name).map(|_| ()))
    })
}

/// Gives a sheet a new name. Formulas that read from it follow the new name.
pub fn sheets_rename_sheet(
    shell: &Shell,
    session: &str,
    sheet: usize,
    name: &str,
) -> AppResult<SheetsState> {
    check_sheet_name(name)?;
    with_session(shell, session, |s| s.edit(|b| b.rename_sheet(sheet, name)))
}

/// Deletes a sheet. Formulas that read from it show `#REF!`. One undo step.
pub fn sheets_delete_sheet(shell: &Shell, session: &str, sheet: usize) -> AppResult<SheetsState> {
    with_session(shell, session, |s| s.edit(|b| b.delete_sheet(sheet)))
}

/// Moves a sheet to a new place in the row of tabs.
pub fn sheets_move_sheet(
    shell: &Shell,
    session: &str,
    from: usize,
    to: usize,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| s.edit(|b| b.move_sheet(from, to)))
}

/// Sets how numbers in a range are shown.
pub fn sheets_set_format(
    shell: &Shell,
    session: &str,
    sheet: usize,
    range: Range,
    format: NumberFormat,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| b.set_format(sheet, range, format))
    })
}

/// Sets a column's width in characters.
pub fn sheets_set_width(
    shell: &Shell,
    session: &str,
    sheet: usize,
    col: u32,
    width: f32,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| b.set_column_width(sheet, col, width))
    })
}

/// Freezes the top rows so they stay in view.
pub fn sheets_set_frozen(
    shell: &Shell,
    session: &str,
    sheet: usize,
    rows: u32,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| b.set_frozen_rows(sheet, rows))
    })
}

/// Evaluates every chart on `sheet` against the current cell values.
pub fn sheets_charts(shell: &Shell, session: &str, sheet: usize) -> AppResult<Vec<SheetChartData>> {
    with_session(shell, session, |s| {
        s.book.sheet_charts(sheet).map_err(|e| sheets_failure(&e))
    })
}

/// Adds a chart built from a selection of cells on `sheet`. Undoable and saved to Excel.
pub fn sheets_add_chart(
    shell: &Shell,
    session: &str,
    sheet: usize,
    kind: SheetChartKind,
    range: Range,
    header: bool,
    title: &str,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| b.add_chart(sheet, kind, range, header, title).map(|_| ()))
    })
}

/// Removes one chart from `sheet`. Undoable.
pub fn sheets_remove_chart(
    shell: &Shell,
    session: &str,
    sheet: usize,
    chart_id: u64,
) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.edit(|b| b.remove_chart(sheet, chart_id))
    })
}

/// Takes back the last change.
pub fn sheets_undo(shell: &Shell, session: &str) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.change(
            |b| {
                b.undo();
                Ok(())
            },
            |b| {
                b.redo();
            },
        )
    })
}

/// Puts back the change that was taken back.
pub fn sheets_redo(shell: &Shell, session: &str) -> AppResult<SheetsState> {
    with_session(shell, session, |s| {
        s.change(
            |b| {
                b.redo();
                Ok(())
            },
            |b| {
                b.undo();
            },
        )
    })
}

/// Saves a new Excel file beside the original. Formulas are written as formulas.
pub fn sheets_save_xlsx(shell: &Shell, session: &str) -> AppResult<SheetsSaved> {
    with_session(shell, session, |s| {
        let (book, mut not_kept) = write_book(&s.book)?;
        let kept_as_text = kh_formats::formulas_kept_as_text(&book);
        let bytes = write_xlsx(&book).map_err(|e| {
            AppError::new(
                "cannot-save",
                format!("The Excel file could not be saved: {e}."),
            )
        })?;
        let stem = safe_stem(&s.origin_name);
        let file = save_new_beside(&s.project, &s.root, &s.file, &stem, "xlsx", &bytes)?;
        let mut all = s.not_kept.clone();
        all.append(&mut not_kept);
        if kept_as_text > 0 {
            all.push(
                "Formulas that reach outside this workbook were saved as text and will not run."
                    .to_owned(),
            );
        }
        s.rebase_on(&file);
        Ok(SheetsSaved {
            file,
            formulas_kept_as_text: kept_as_text,
            not_kept: all,
            state: s.state(),
        })
    })
}

/// Saves one sheet as a new CSV file beside the original. Formulas are saved as their results, and
/// cells that could run as formulas in another program get a quote in front.
pub fn sheets_save_csv(shell: &Shell, session: &str, sheet: usize) -> AppResult<SheetsSaved> {
    with_session(shell, session, |s| {
        let rows = s.book.csv_rows(sheet).map_err(|e| sheets_failure(&e))?;
        let bytes = csv_bytes(&rows);
        let mut stem = safe_stem(&s.origin_name);
        let many = s.book.sheet_count() > 1;
        if many && let Some(name) = s.book.sheet_name(sheet) {
            stem = format!("{stem} - {}", safe_stem(name));
        }
        let file = save_new_beside(&s.project, &s.root, &s.file, &stem, "csv", &bytes)?;
        let mut not_kept = s.not_kept.clone();
        not_kept.push(
            "A CSV file holds values only: formulas are saved as their results, and number formats, column widths and colours are not kept."
                .to_owned(),
        );
        if many {
            not_kept.push("Only this sheet is in the CSV file. Other sheets are not.".to_owned());
        }
        if s.book.sheet_chart_count(sheet) > 0 {
            not_kept
                .push("Charts are not kept in a CSV file. Save as Excel to keep them.".to_owned());
        }
        // A CSV holds one sheet's values only, so the workbook's edits are still unsaved.
        Ok(SheetsSaved {
            file,
            formulas_kept_as_text: 0,
            not_kept,
            state: s.state(),
        })
    })
}

#[cfg(test)]
mod contract_tests;
#[cfg(test)]
mod tests;
