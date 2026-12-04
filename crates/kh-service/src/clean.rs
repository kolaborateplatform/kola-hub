//! Clean sessions: one table per open file, the step list on top of it, saved after every change.

use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::sync::Arc;

use kh_clean::{
    MatchReport, NeedsPerson, Preview, Profile, ReplayError, SpellingGroup, Step, StepEntry,
    StepList, StepListError, Summary,
};
use kh_core::Table;
use kh_store::clean_steps::MAX_STEPS_BYTES;
use kh_store::{FileId, Project, ProjectId, SavedFile};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::shell::{Ledger, Shell, lock_session};

mod files;

pub use files::Format;
use files::{open_table, save_copy_beside, xlsx_bytes};

/// Most rows one window request may ask for.
pub const MAX_WINDOW_ROWS: usize = 500;
/// Most cells that need a person sent with the state.
pub const MAX_NEEDS_PERSON: usize = 500;
/// Most spelling groups sent back for one column.
pub const MAX_SPELLING_GROUPS: usize = 200;
/// Longest value a person may type into one cell, matching the reader's cell limit.
pub const MAX_CELL_BYTES: usize = 1 << 20;
/// Most steps one file may have, not counting typed cell fixes.
pub const MAX_STEPS: usize = 200;
/// Most typed cell fixes one file may have. They are steps too, so the saved text size limit also applies.
pub const MAX_FIXES: usize = 1_000;
/// Source rows looked at in one go when finding which source row a cleaned row came from.
const ROW_LOOKUP_CHUNK: usize = 20_000;
/// Said with a copy of a workbook saved as CSV, because it holds values only.
const SAVED_AS_CSV: &str = "Saved as a CSV file. It holds the cleaned values of this sheet only: colours, fonts, extra sheets and anything listed as not kept are not in this copy.";
/// Said with a copy of a workbook saved as Excel, because it is a new workbook with one sheet.
const SAVED_AS_XLSX: &str = "Saved as a new Excel file with the cleaned sheet only. Colours, fonts, column widths, extra sheets and anything listed as not kept are not in this copy.";
/// Label under which a saved step list that cannot be read is kept before anything replaces it.
const UNREADABLE_LABEL: &str = "unreadable-clean-steps";

struct Cleaned {
    table: Table,
    summary: Summary,
    needs_person: Vec<NeedsPerson>,
}

/// Why the saved steps cannot run on this file right now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blocked {
    /// Which columns the steps need and whether the file has them.
    pub report: MatchReport,
    /// The reason, in plain English.
    pub message: String,
}

enum View {
    /// No enabled steps and no fixes: the file as it was read, with no second copy.
    Source,
    Cleaned(Cleaned),
    /// The steps cannot run, so the file is shown as it is and nothing is guessed.
    Blocked(Blocked),
}

/// One open file in Clean.
pub struct Session {
    project: Project,
    file: FileId,
    file_name: String,
    source: Table,
    steps: StepList,
    view: View,
    profile: Option<Profile>,
    /// Which sheet's saved steps this session uses. The first sheet and a CSV share the empty key.
    sheet_key: String,
    /// The step text in the project when this session last read or wrote it.
    saved_steps: Option<String>,
    format: Format,
    /// The project folder, to check that a copy is saved beside the original.
    root: PathBuf,
    ledger: Arc<Ledger>,
    /// Bytes this session has taken from the shared memory budget.
    charged: usize,
    /// The open sheet's name, used for the sheet of an Excel copy.
    sheet_title: Option<String>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.ledger.give_back(self.charged);
    }
}

/// What the interface needs to draw the step list and the result.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanState {
    /// The steps with their names and switches.
    pub steps: Vec<StepEntry>,
    /// True when a step can be taken off.
    pub can_undo: bool,
    /// True when a step can be put back.
    pub can_redo: bool,
    /// Rows in, rows out and rows that need a person.
    pub summary: Summary,
    /// Cells that need a person, at most 500.
    pub needs_person: Vec<NeedsPerson>,
    /// Rows after the enabled steps.
    pub row_count: usize,
    /// Column names after the enabled steps.
    pub columns: Vec<String>,
    /// Set when the steps could not run on this file.
    pub blocked: Option<Blocked>,
}

/// A newly opened file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanSession {
    /// Id for every later call.
    pub session_id: String,
    /// The file's name.
    pub file_name: String,
    /// Rows after the saved steps.
    pub row_count: usize,
    /// Column names after the saved steps.
    pub columns: Vec<String>,
    /// The step list and result.
    pub state: CleanState,
    /// What the file was read as.
    pub format: Format,
    /// Every sheet of an Excel file, in order. Empty for CSV.
    pub sheets: Vec<String>,
    /// The sheet that is open, or null for CSV.
    pub sheet: Option<String>,
    /// Things in the file that a cleaned copy will not hold, in plain words.
    pub not_kept: Vec<String>,
    /// Other things a person should know about how the file was read, in plain words.
    pub notices: Vec<String>,
}

/// A file written by Save, with a note when it is not in the format the person might expect.
#[derive(Debug, Clone, Serialize)]
pub struct CleanSaved {
    /// The new file's id and name.
    #[serde(flatten)]
    pub file: SavedFile,
    /// Set when the copy is a CSV file made from an Excel file.
    pub note: Option<String>,
}

/// A window of the table after the enabled steps.
#[derive(Debug, Clone, Serialize)]
pub struct WindowView {
    /// Index of the first row returned.
    pub start: usize,
    /// Column names.
    pub columns: Vec<String>,
    /// The rows.
    pub rows: Vec<Vec<String>>,
}

/// The answer to "use the steps from another file".
#[derive(Debug, Clone, Serialize)]
pub struct ReuseResult {
    /// Which columns the steps need and whether this file has them.
    pub report: MatchReport,
    /// The new state, or `None` when the steps could not run and nothing was changed.
    pub state: Option<CleanState>,
}

fn replay_failure(error: &ReplayError) -> AppError {
    let code = match error {
        ReplayError::MissingColumns(_) => "missing-columns",
        ReplayError::Step(_) => "step-failed",
    };
    AppError::new(code, format!("The steps cannot run: {error}."))
}

fn steps_failure(error: &StepListError) -> AppError {
    let code = match error {
        StepListError::TooNew(_) => "newer-version",
        StepListError::Unreadable(_) => "steps-unreadable",
    };
    AppError::new(code, format!("The saved steps cannot be used: {error}."))
}

fn compute(source: &Table, steps: &StepList) -> AppResult<View> {
    if steps.enabled_steps().next().is_none() {
        return Ok(View::Source);
    }
    let result = kh_clean::replay(source, steps).map_err(|e| replay_failure(&e))?;
    Ok(View::Cleaned(Cleaned {
        table: result.table,
        summary: result.summary,
        needs_person: result.needs_person,
    }))
}

fn compute_or_block(source: &Table, steps: &StepList) -> View {
    compute(source, steps).unwrap_or_else(|error| {
        View::Blocked(Blocked {
            report: kh_clean::match_report(source, steps),
            message: error.message,
        })
    })
}

impl Session {
    fn table(&self) -> &Table {
        match &self.view {
            View::Cleaned(c) => &c.table,
            View::Source | View::Blocked(_) => &self.source,
        }
    }

    /// Refuses when another program saved a different list since this session last looked.
    fn persist(&mut self) -> AppResult<()> {
        let text = self.steps.to_json();
        let saved = self.project.replace_clean_steps_for(
            &self.file,
            &self.sheet_key,
            self.saved_steps.as_deref(),
            &text,
        )?;
        if !saved {
            return Err(AppError::new(
                "steps-changed-elsewhere",
                "The steps for this file were changed in another window. Nothing was saved. Open the file again to see them.",
            ));
        }
        self.saved_steps = Some(text);
        Ok(())
    }

    fn state(&self) -> CleanState {
        let table = self.table();
        let (summary, needs_person) = match &self.view {
            View::Cleaned(c) => (
                c.summary,
                c.needs_person
                    .iter()
                    .take(MAX_NEEDS_PERSON)
                    .cloned()
                    .collect(),
            ),
            View::Source | View::Blocked(_) => (
                Summary {
                    rows_in: self.source.row_count(),
                    rows_out: self.source.row_count(),
                    rows_needing_person: 0,
                },
                Vec::new(),
            ),
        };
        let mut redo = self.steps.clone();
        CleanState {
            steps: self.steps.steps.clone(),
            can_undo: !self.steps.steps.is_empty(),
            can_redo: redo.redo(),
            summary,
            needs_person,
            row_count: table.row_count(),
            columns: table.column_names().to_vec(),
            blocked: match &self.view {
                View::Blocked(b) => Some(b.clone()),
                _ => None,
            },
        }
    }

    /// Bytes of memory the source table and the cleaned copy hold.
    fn footprint(&self) -> usize {
        let cleaned = match &self.view {
            View::Cleaned(c) => c.table.heap_bytes(),
            View::Source | View::Blocked(_) => 0,
        };
        self.source.heap_bytes() + cleaned
    }

    /// Takes any growth from the shared memory budget, and refuses when it would not fit.
    fn recharge(&mut self) -> AppResult<()> {
        let now = self.footprint();
        if now > self.charged {
            self.ledger.take(now - self.charged)?;
            self.charged = now;
        }
        Ok(())
    }

    /// Gives back memory that is no longer held. Shrinking cannot be refused.
    fn release_unused(&mut self) {
        let now = self.footprint();
        if now < self.charged {
            self.ledger.give_back(self.charged - now);
            self.charged = now;
        }
    }

    /// Edits the list, runs it, and saves it. If anything fails the list and the view go back as they
    /// were. The old result is dropped before the new one is built, so two results never share memory.
    fn change(&mut self, edit: impl FnOnce(&mut StepList) -> bool) -> AppResult<CleanState> {
        let before = self.steps.clone();
        if !edit(&mut self.steps) {
            self.steps = before;
            return Err(AppError::new("bad-step", "There is no such step."));
        }
        // Checked before the replay, which is where a huge step would cost time and memory.
        if let Err(error) = within_limits(&self.steps) {
            self.steps = before;
            return Err(error);
        }
        self.view = View::Source;
        self.profile = None;
        match compute(&self.source, &self.steps).and_then(|view| {
            self.view = view;
            self.recharge()?;
            self.persist()
        }) {
            Ok(()) => {
                self.release_unused();
                Ok(self.state())
            }
            Err(error) => {
                self.steps = before;
                self.view = compute_or_block(&self.source, &self.steps);
                self.release_unused();
                Err(error)
            }
        }
    }

    /// The row of the file as it was read that row `row` of the result came from. Only the steps that
    /// remove rows move them, so without those the numbers are the same.
    fn source_row_of(&self, row: usize) -> AppResult<usize> {
        let removes_rows = self.steps.enabled_steps().any(|s| {
            matches!(
                s,
                Step::RemoveDuplicateRows | Step::RemoveEmptyRows | Step::KeepRows { .. }
            )
        });
        if !removes_rows {
            return Ok(row);
        }
        // A step that changes nothing: the preview still lists, in order, the source rows that are
        // left after the enabled steps, which is what is needed here.
        let probe = Step::TrimSpaces {
            columns: Some(Vec::new()),
        };
        let total = self.source.row_count();
        let (mut start, mut seen) = (0, 0);
        while start < total {
            let alive =
                kh_clean::preview(&self.source, &self.steps, &probe, start, ROW_LOOKUP_CHUNK)
                    .map_err(|e| {
                        AppError::new("step-failed", format!("The step cannot run: {e}."))
                    })?
                    .rows;
            if let Some(found) = alive.get(row - seen) {
                return Ok(found.source_row);
            }
            seen += alive.len();
            start += ROW_LOOKUP_CHUNK;
        }
        Err(AppError::not_found())
    }

    /// Puts a typed value in one cell as a step, so it stays with its source row when other steps change.
    fn apply_fix(&mut self, row: usize, column: usize, value: &str) -> AppResult<()> {
        if value.len() > MAX_CELL_BYTES {
            return Err(AppError::new(
                "too-long",
                "That value is too long for one cell.",
            ));
        }
        if matches!(self.view, View::Blocked(_)) {
            return Err(AppError::new(
                "blocked",
                "Fix the steps first. They cannot run on this file.",
            ));
        }
        let table = self.table();
        table.cell(row, column).ok_or_else(AppError::not_found)?;
        let name = table
            .column_names()
            .get(column)
            .cloned()
            .ok_or_else(AppError::not_found)?;
        let source_row = self.source_row_of(row)?;
        let step = Step::SetCell {
            source_row,
            column: name.clone(),
            value: value.to_owned(),
        };
        self.change(|list| {
            // Typing into the same cell again replaces the first fix instead of piling up steps.
            let same = |e: &StepEntry| {
                matches!(&e.step, Step::SetCell { source_row: r, column: c, .. }
                    if *r == source_row && *c == name)
            };
            if let Some(index) = list.steps.iter().position(same) {
                list.remove(index);
            }
            list.push(step);
            true
        })
        .map(|_| ())
    }
}

/// Refuses a step that asks for something unbounded or empty, with a plain sentence.
fn check_step(step: &Step) -> AppResult<()> {
    step.validate()
        .map_err(|why| AppError::new("bad-step", format!("This step cannot be used: {why}.")))
}

fn too_many_steps() -> AppError {
    AppError::new(
        "steps-too-large",
        "This list of steps is too long. Nothing was changed.",
    )
}

fn within_limits(steps: &StepList) -> AppResult<()> {
    let is_fix = |e: &&StepEntry| matches!(e.step, Step::SetCell { .. });
    let fixes = steps.steps.iter().filter(is_fix).count();
    let others = steps.steps.len() - fixes;
    if others > MAX_STEPS || fixes > MAX_FIXES || steps.to_json().len() > MAX_STEPS_BYTES {
        return Err(too_many_steps());
    }
    Ok(())
}

/// Opens a file in Clean and loads its saved steps. An Excel file opens on its first sheet.
pub fn clean_open(shell: &Shell, project: &ProjectId, file: &FileId) -> AppResult<CleanSession> {
    clean_open_sheet(shell, project, file, None)
}

/// Opens a file in Clean on the named sheet of an Excel file. `sheet` is ignored for a CSV file.
pub fn clean_open_sheet(
    shell: &Shell,
    project_id: &ProjectId,
    file: &FileId,
    sheet: Option<&str>,
) -> AppResult<CleanSession> {
    let project = shell.project(project_id)?;
    let file_name = project.display_name(file)?;
    let opened = open_table(&project, file, &file_name, sheet)?;
    let sheet_key = match (&opened.sheet, opened.sheets.first()) {
        (Some(open), Some(first)) if open != first => open.clone(),
        _ => kh_store::clean_steps::FIRST_SHEET.to_owned(),
    };
    let saved_steps = project.load_clean_steps_for(file, &sheet_key)?;
    let steps = match &saved_steps {
        None => StepList::new(),
        Some(text) => match StepList::from_json(text) {
            Ok(list) => list,
            Err(StepListError::Unreadable(_)) => {
                // The next change writes over the saved text, so a copy is kept first.
                project.store_blob(file, UNREADABLE_LABEL, text.as_bytes())?;
                StepList::new()
            }
            Err(e) => return Err(steps_failure(&e)),
        },
    };
    let view = compute_or_block(&opened.table, &steps);
    let mut session = Session {
        project,
        file: file.clone(),
        file_name,
        source: opened.table,
        steps,
        view,
        profile: None,
        sheet_key,
        saved_steps,
        format: opened.format,
        root: shell.root_of(project_id)?,
        ledger: shell.memory(),
        charged: 0,
        sheet_title: opened.sheet.clone(),
    };
    session.recharge()?;
    let state = session.state();
    let created = CleanSession {
        file_name: session.file_name.clone(),
        row_count: state.row_count,
        columns: state.columns.clone(),
        state,
        session_id: String::new(),
        format: opened.format,
        sheets: opened.sheets,
        sheet: opened.sheet,
        not_kept: opened.not_kept,
        notices: opened.notices,
    };
    let session_id = shell.add_session(session)?;
    Ok(CleanSession {
        session_id,
        ..created
    })
}

/// Closes a session and frees its table.
pub fn clean_close(shell: &Shell, session: &str) -> AppResult<()> {
    shell.remove_session(session)
}

fn with_session<T>(
    shell: &Shell,
    id: &str,
    run: impl FnOnce(&mut Session) -> AppResult<T>,
) -> AppResult<T> {
    let shared = shell.session(id)?;
    let mut session = lock_session(&shared)?;
    run(&mut session)
}

/// The profile of the table after the enabled steps.
pub fn clean_profile(shell: &Shell, id: &str) -> AppResult<Profile> {
    with_session(shell, id, |s| {
        if s.profile.is_none() {
            s.profile = Some(kh_clean::profile(s.table()));
        }
        s.profile.clone().ok_or_else(AppError::internal)
    })
}

/// Up to 500 rows of the table after the enabled steps.
pub fn clean_window(shell: &Shell, id: &str, start: usize, count: usize) -> AppResult<WindowView> {
    with_session(shell, id, |s| {
        let window = s.table().window(start, count.min(MAX_WINDOW_ROWS));
        Ok(WindowView {
            start: window.start,
            columns: s.table().column_names().to_vec(),
            rows: window.rows,
        })
    })
}

/// Shows a step on a window of the original rows. Nothing is applied.
pub fn clean_preview(
    shell: &Shell,
    id: &str,
    step: &Step,
    start: usize,
    count: usize,
) -> AppResult<Preview> {
    check_step(step)?;
    let mut alone = StepList::new();
    alone.push(step.clone());
    within_limits(&alone)?;
    with_session(shell, id, |s| {
        kh_clean::preview(&s.source, &s.steps, step, start, count.min(MAX_WINDOW_ROWS))
            .map_err(|e| AppError::new("step-failed", format!("The step cannot run: {e}.")))
    })
}

/// Groups of spellings that look like the same thing in one column.
pub fn clean_suggest_groups(
    shell: &Shell,
    id: &str,
    column: &str,
) -> AppResult<Vec<SpellingGroup>> {
    with_session(shell, id, |s| {
        let names = s.table().column_names();
        let mut matches = names.iter().enumerate().filter(|(_, n)| *n == column);
        let (index, _) = matches.next().ok_or_else(AppError::not_found)?;
        if matches.next().is_some() {
            return Err(AppError::new(
                "repeated-column",
                "More than one column has that name.",
            ));
        }
        let mut groups = kh_clean::suggest_spelling_groups(s.table(), index);
        groups.truncate(MAX_SPELLING_GROUPS);
        Ok(groups)
    })
}

/// The current step list and result.
pub fn clean_state(shell: &Shell, id: &str) -> AppResult<CleanState> {
    with_session(shell, id, |s| Ok(s.state()))
}

/// Adds a step at the end. A step that cannot run is refused and the list stays as it was.
pub fn clean_add_step(shell: &Shell, id: &str, step: Step) -> AppResult<CleanState> {
    check_step(&step)?;
    with_session(shell, id, |s| {
        s.change(|list| {
            list.push(step);
            true
        })
    })
}

/// Takes the last step off the list.
pub fn clean_undo(shell: &Shell, id: &str) -> AppResult<CleanState> {
    with_session(shell, id, |s| {
        if s.steps.steps.is_empty() {
            return Ok(s.state());
        }
        s.change(StepList::undo)
    })
}

/// Puts back the step that undo took off.
pub fn clean_redo(shell: &Shell, id: &str) -> AppResult<CleanState> {
    with_session(shell, id, |s| {
        if !s.state().can_redo {
            return Ok(s.state());
        }
        s.change(StepList::redo)
    })
}

/// Moves a step to a new place in the list.
pub fn clean_move_step(shell: &Shell, id: &str, from: usize, to: usize) -> AppResult<CleanState> {
    with_session(shell, id, |s| s.change(|list| list.move_step(from, to)))
}

/// Turns a step on or off.
pub fn clean_set_enabled(
    shell: &Shell,
    id: &str,
    index: usize,
    enabled: bool,
) -> AppResult<CleanState> {
    with_session(shell, id, |s| {
        s.change(|list| list.set_enabled(index, enabled))
    })
}

/// Deletes a step.
pub fn clean_remove_step(shell: &Shell, id: &str, index: usize) -> AppResult<CleanState> {
    with_session(shell, id, |s| s.change(|list| list.remove(index)))
}

/// Replaces one cell with what the person typed. It is saved as a step and stays with its row.
pub fn clean_fix_cell(
    shell: &Shell,
    id: &str,
    row: usize,
    column: usize,
    value: &str,
) -> AppResult<CleanState> {
    with_session(shell, id, |s| {
        s.apply_fix(row, column, value)?;
        Ok(s.state())
    })
}

/// How a cleaned copy is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SaveFormat {
    /// Values only, one sheet.
    Csv,
    /// A new Excel workbook with one sheet.
    Xlsx,
}

/// Saves the cleaned table as a new file beside the original, in the same kind as the original: an
/// Excel file gives a new `.xlsx`, a CSV file a new `.csv`. The original is never changed.
pub fn clean_save(shell: &Shell, id: &str) -> AppResult<CleanSaved> {
    clean_save_as(shell, id, None)
}

/// Like `clean_save`, with the kind chosen. `None` means the same kind as the original.
pub fn clean_save_as(shell: &Shell, id: &str, format: Option<SaveFormat>) -> AppResult<CleanSaved> {
    with_session(shell, id, |s| {
        if matches!(s.view, View::Blocked(_)) {
            return Err(AppError::new(
                "blocked",
                "The steps cannot run on this file, so nothing was saved.",
            ));
        }
        let table = s.table();
        let source = s.format;
        let format = format.unwrap_or(match source {
            Format::Csv => SaveFormat::Csv,
            Format::Xlsx => SaveFormat::Xlsx,
        });
        let file = match format {
            SaveFormat::Csv => save_copy_beside(&s.project, &s.root, &s.file, "csv", &|file| {
                let mut out = BufWriter::new(file);
                kh_clean::save_csv(table, &mut out).map_err(io::Error::other)?;
                out.into_inner().map_err(io::Error::from)?;
                Ok(())
            })?,
            SaveFormat::Xlsx => {
                let bytes = xlsx_bytes(table, s.sheet_title.as_deref())?;
                save_copy_beside(&s.project, &s.root, &s.file, "xlsx", &|file| {
                    file.write_all(&bytes)
                })?
            }
        };
        let note = match (source, format) {
            (Format::Xlsx, SaveFormat::Csv) => Some(SAVED_AS_CSV.to_owned()),
            (Format::Xlsx, SaveFormat::Xlsx) => Some(SAVED_AS_XLSX.to_owned()),
            (Format::Csv, _) => None,
        };
        Ok(CleanSaved { file, note })
    })
}

/// The saved list to reuse from `from`: the sheet with the same key as the open one, else its first
/// sheet, else any sheet that has one (so "has steps" in the file list always means reusable).
fn steps_to_reuse(project: &Project, from: &FileId, key: &str) -> AppResult<Option<String>> {
    for sheet in [key, kh_store::clean_steps::FIRST_SHEET] {
        if let Some(text) = project.load_clean_steps_for(from, sheet)? {
            return Ok(Some(text));
        }
    }
    match project.clean_steps_sheets(from)?.first() {
        Some(sheet) => Ok(project.load_clean_steps_for(from, sheet)?),
        None => Ok(None),
    }
}

/// Uses the steps saved for another file of the project. They come from the same sheet as the one open
/// here, or from the other file's first sheet when it has none for that sheet. When this file lacks a
/// column they need, nothing changes and the report says which.
pub fn clean_reuse(shell: &Shell, id: &str, from: &FileId) -> AppResult<ReuseResult> {
    with_session(shell, id, |s| {
        let text = steps_to_reuse(&s.project, from, &s.sheet_key)?
            .ok_or_else(|| AppError::new("no-steps", "That file has no saved steps to use."))?;
        // A row number means a different row in another file, so typed cell fixes stay behind.
        let list = StepList::from_json(&text)
            .map_err(|e| steps_failure(&e))?
            .without_cell_fixes();
        let report = kh_clean::match_report(&s.source, &list);
        if !report.missing().is_empty() {
            return Ok(ReuseResult {
                report,
                state: None,
            });
        }
        let state = s.change(|current| {
            *current = list;
            true
        })?;
        Ok(ReuseResult {
            report,
            state: Some(state),
        })
    })
}

#[cfg(test)]
mod step_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod xlsx_tests;
