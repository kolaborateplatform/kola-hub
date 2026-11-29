//! Dashboards: one table from a project file, one dashboard definition on top of it.
//!
//! A dashboard is an ordinary `.khdash` file in the project folder. It is never written over
//! another file: the first save makes a new file, later saves make a new version beside it.

use std::collections::HashMap;
use std::fs;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use kh_core::Table;
use kh_dash::{
    DashError, Dashboard, Evaluation, Problems, check_columns, evaluate, load_definition,
    save_definition,
};
use kh_formats::{CsvLimits, XlsxBook, XlsxError, XlsxLimits, read_csv, sniff_delimiter};
use kh_store::atomic::write_new_with;
use kh_store::names::{WORK_DIR, resolve_new};
use kh_store::{FileId, Project, ProjectId, SavedFile};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::shell::Shell;

mod journal;

/// Most dashboards open at once. Each holds the whole table of its source in memory.
pub const MAX_DASH_SESSIONS: usize = 3;
/// Most files listed, so a huge folder cannot flood the window.
const MAX_LISTED: usize = 10_000;
const SNIFF_BYTES: usize = 8192;
const SAVE_LABEL: &str = "saved";
const EXTENSION: &str = "khdash";
const MAX_STEM_BYTES: usize = 80;
const MAX_NAME_TRIES: u32 = 1000;

/// What kind of table file a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TableKind {
    /// A CSV file.
    Csv,
    /// An Excel `.xlsx` file. Pick a sheet.
    Xlsx,
}

/// A file a dashboard can read numbers from.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableFile {
    /// Id to use the file by.
    pub id: FileId,
    /// The file's name.
    pub name: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// CSV or Excel.
    pub kind: TableKind,
}

/// A saved dashboard file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardFile {
    /// Id to open it by.
    pub id: FileId,
    /// The file's name.
    pub name: String,
    /// Size in bytes.
    pub size_bytes: u64,
}

/// The files a person can choose from.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashFiles {
    /// CSV and Excel files.
    pub tables: Vec<TableFile>,
    /// Saved dashboards.
    pub dashboards: Vec<DashboardFile>,
}

/// A file's id and name.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRef {
    /// Id of the file.
    pub id: FileId,
    /// Its name.
    pub name: String,
}

/// The dashboard being worked on.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashState {
    /// The definition as it stands now.
    pub dashboard: Dashboard,
    /// The file it was opened from or first saved to. Later saves are new versions beside it.
    pub file: Option<FileRef>,
    /// True when the definition has changed since it was opened or saved.
    pub unsaved: bool,
    /// Columns the dashboard names that the table cannot give.
    pub problems: Problems,
    /// True when the safety copy of the unsaved changes could not be written.
    pub journal_failed: bool,
}

/// A newly opened source.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashSession {
    /// Id for every later call.
    pub session_id: String,
    /// The source file's name.
    pub source_name: String,
    /// The sheet read, for an Excel source.
    pub sheet: Option<String>,
    /// Rows in the table.
    pub row_count: usize,
    /// Column names of the table.
    pub columns: Vec<String>,
    /// A dashboard: blank and named after the source, or the unsaved one from the last visit.
    pub state: DashState,
    /// True when `state` holds unsaved changes brought back from the last visit.
    pub recovered: bool,
}

pub(crate) struct Open {
    project: Project,
    table: Table,
    dashboard: Dashboard,
    file: Option<FileId>,
    unsaved: bool,
    root: PathBuf,
    source: FileId,
    sheet: Option<String>,
    journal_failed: bool,
}

type Shared = Arc<Mutex<Open>>;

/// The open dashboards, held by the shell.
#[derive(Default)]
pub struct Registry {
    open: Mutex<HashMap<String, Shared>>,
    next: AtomicU64,
}

fn locked<T>(m: &Mutex<T>) -> AppResult<MutexGuard<'_, T>> {
    m.lock().map_err(|_| AppError::internal())
}

impl Registry {
    fn add(&self, open: Open) -> AppResult<String> {
        let mut map = locked(&self.open)?;
        if map.len() >= MAX_DASH_SESSIONS {
            return Err(AppError::new(
                "too-many-dashboards",
                "Too many dashboards are open. Close one first.",
            ));
        }
        let id = format!("d{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        map.insert(id.clone(), Arc::new(Mutex::new(open)));
        Ok(id)
    }

    fn get(&self, id: &str) -> AppResult<Shared> {
        locked(&self.open)?
            .get(id)
            .cloned()
            .ok_or_else(AppError::not_found)
    }

    fn remove(&self, id: &str) -> AppResult<()> {
        locked(&self.open)?.remove(id);
        Ok(())
    }

    /// How many dashboards are open.
    pub fn len(&self) -> usize {
        self.open.lock().map_or(0, |m| m.len())
    }

    /// True when none are open.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn dash_failure(error: &DashError) -> AppError {
    let code = match error {
        DashError::Unreadable(_) => "dashboard-unreadable",
        DashError::TooNew { .. } => "newer-version",
        DashError::TooLarge => "dashboard-too-large",
        DashError::Invalid(_) => "dashboard-invalid",
        DashError::Io(_) => "io",
    };
    AppError::new(code, format!("The dashboard cannot be used: {error}."))
}

fn xlsx_failure(error: &XlsxError) -> AppError {
    let message = match error {
        XlsxError::Io(_) => "The file could not be read.".to_owned(),
        other => format!("This file cannot be opened as a table: {other}."),
    };
    AppError::new("cannot-open", message)
}

fn extension_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn table_kind(name: &str) -> Option<TableKind> {
    match extension_of(name).as_str() {
        "csv" => Some(TableKind::Csv),
        "xlsx" => Some(TableKind::Xlsx),
        _ => None,
    }
}

/// CSV and Excel files, and saved dashboards, at the top of the project folder.
pub fn dash_files(shell: &Shell, id: &ProjectId) -> AppResult<DashFiles> {
    let root = shell.root_of(id)?;
    let project = Project::open_or_create(&root)?;
    let mut out = DashFiles {
        tables: Vec::new(),
        dashboards: Vec::new(),
    };
    for entry in fs::read_dir(&root)?.flatten() {
        if out.tables.len() + out.dashboards.len() >= MAX_LISTED {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_file = entry.file_type().is_ok_and(|t| t.is_file());
        if !is_file || name.starts_with('.') || name == WORK_DIR {
            continue;
        }
        let kind = table_kind(&name);
        let is_dash = extension_of(&name) == EXTENSION;
        if kind.is_none() && !is_dash {
            continue;
        }
        let Ok(file_id) = project.register_file(&name) else {
            continue;
        };
        let size_bytes = entry.metadata().map_or(0, |m| m.len());
        match kind {
            Some(kind) => out.tables.push(TableFile {
                id: file_id,
                name,
                size_bytes,
                kind,
            }),
            None => out.dashboards.push(DashboardFile {
                id: file_id,
                name,
                size_bytes,
            }),
        }
    }
    out.tables.sort_by_key(|f| f.name.to_lowercase());
    out.dashboards.sort_by_key(|f| f.name.to_lowercase());
    Ok(out)
}

/// The sheet names of an Excel file. A CSV file has none.
pub fn dash_sheets(shell: &Shell, project: &ProjectId, file: &FileId) -> AppResult<Vec<String>> {
    let project = shell.project(project)?;
    let name = project.display_name(file)?;
    match table_kind(&name) {
        Some(TableKind::Csv) => Ok(Vec::new()),
        Some(TableKind::Xlsx) => {
            let book = XlsxBook::open(project.open_file(file)?, XlsxLimits::default())
                .map_err(|e| xlsx_failure(&e))?;
            Ok(book.sheet_names())
        }
        None => Err(not_a_table()),
    }
}

fn not_a_table() -> AppError {
    AppError::new(
        "not-a-table",
        "Dashboards can read CSV and Excel (.xlsx) files.",
    )
}

fn read_csv_table(project: &Project, file: &FileId) -> AppResult<Table> {
    let mut handle = project.open_file(file)?;
    let mut sample = vec![0u8; SNIFF_BYTES];
    let read = handle.read(&mut sample)?;
    let delimiter = sniff_delimiter(&sample[..read]);
    handle.seek(SeekFrom::Start(0))?;
    let (table, _report) = read_csv(BufReader::new(handle), delimiter, &CsvLimits::default())
        .map_err(|e| {
            let message = match e {
                kh_formats::CsvError::Io(_) => "The file could not be read.".to_owned(),
                other => format!("This file cannot be opened as a table: {other}."),
            };
            AppError::new("cannot-open", message)
        })?;
    Ok(table)
}

fn read_xlsx_table(
    project: &Project,
    file: &FileId,
    sheet: Option<&str>,
) -> AppResult<(Table, String)> {
    let mut book = XlsxBook::open(project.open_file(file)?, XlsxLimits::default())
        .map_err(|e| xlsx_failure(&e))?;
    let name = match sheet {
        Some(s) => s.to_owned(),
        None => book
            .sheet_names()
            .into_iter()
            .next()
            .ok_or_else(|| AppError::new("cannot-open", "This Excel file has no sheets."))?,
    };
    let table = book.read_table(&name).map_err(|e| xlsx_failure(&e))?;
    Ok((table, name))
}

fn stem_of(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

fn clip(name: &str) -> String {
    name.chars().take(100).collect()
}

/// Opens a CSV file, or one sheet of an Excel file (the first when none is named), and starts a
/// blank dashboard on it.
pub fn dash_open_source(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
    sheet: Option<&str>,
) -> AppResult<DashSession> {
    let project = shell.project(project)?;
    let source_name = project.display_name(file)?;
    let (table, sheet) = match table_kind(&source_name) {
        Some(TableKind::Csv) => (read_csv_table(&project, file)?, None),
        Some(TableKind::Xlsx) => {
            let (table, name) = read_xlsx_table(&project, file, sheet)?;
            (table, Some(name))
        }
        None => return Err(not_a_table()),
    };
    let root = shell.root_of(&project.id())?;
    let mut open = Open {
        project,
        dashboard: Dashboard::new(clip(stem_of(&source_name))),
        table,
        file: None,
        unsaved: false,
        root,
        source: file.clone(),
        sheet: sheet.clone(),
        journal_failed: false,
    };
    let recovered = match journal::read(&open.root, file, sheet.as_deref()) {
        Some(found) => {
            open.dashboard = found.dashboard;
            open.file = found.file;
            open.unsaved = true;
            true
        }
        None => false,
    };
    let row_count = open.table.row_count();
    let columns = open.table.column_names().to_vec();
    let state = open.state();
    let session_id = shell.dashboards.add(open)?;
    Ok(DashSession {
        session_id,
        source_name,
        sheet,
        row_count,
        columns,
        state,
        recovered,
    })
}

impl Open {
    fn state(&self) -> DashState {
        let file = self.file.as_ref().and_then(|id| {
            let name = self.project.display_name(id).ok()?;
            Some(FileRef {
                id: id.clone(),
                name,
            })
        });
        DashState {
            dashboard: self.dashboard.clone(),
            file,
            unsaved: self.unsaved,
            problems: check_columns(&self.dashboard, &self.table),
            journal_failed: self.journal_failed,
        }
    }

    /// Keeps a safety copy of the unsaved dashboard. A failure is shown to the person, not hidden,
    /// and does not undo the edit.
    fn write_journal(&mut self) {
        let result = journal::write(
            &self.root,
            &self.source,
            self.sheet.as_deref(),
            self.file.as_ref(),
            &self.dashboard,
        );
        self.journal_failed = result.is_err();
    }

    /// The dashboard is in a file now, or was replaced by one, so the safety copy is not needed.
    fn forget_journal(&mut self) {
        journal::remove(&self.root, &self.source, self.sheet.as_deref());
        self.journal_failed = false;
    }
}

fn with_open<T>(
    shell: &Shell,
    id: &str,
    run: impl FnOnce(&mut Open) -> AppResult<T>,
) -> AppResult<T> {
    let shared = shell.dashboards.get(id)?;
    let mut open = locked(&shared)?;
    run(&mut open)
}

/// Closes a dashboard and frees its table. Closing one that is not open is not an error.
pub fn dash_close(shell: &Shell, session: &str) -> AppResult<()> {
    shell.dashboards.remove(session)
}

/// The dashboard as it stands, and which of its columns the table lacks.
pub fn dash_state(shell: &Shell, session: &str) -> AppResult<DashState> {
    with_open(shell, session, |o| Ok(o.state()))
}

/// Which columns the dashboard names that the table cannot give.
pub fn dash_columns(shell: &Shell, session: &str) -> AppResult<Problems> {
    with_open(shell, session, |o| {
        Ok(check_columns(&o.dashboard, &o.table))
    })
}

/// Starts a new blank dashboard on the open table. Nothing is written until it is saved.
pub fn dash_new(shell: &Shell, session: &str, name: &str) -> AppResult<DashState> {
    with_open(shell, session, |o| {
        let dashboard = Dashboard::new(name.trim());
        dashboard.validate().map_err(|e| dash_failure(&e))?;
        o.dashboard = dashboard;
        o.file = None;
        o.unsaved = true;
        o.write_journal();
        Ok(o.state())
    })
}

/// Opens a saved dashboard file onto the open table. Missing columns are reported, not guessed.
pub fn dash_load(shell: &Shell, session: &str, file: &FileId) -> AppResult<DashState> {
    with_open(shell, session, |o| {
        let name = o.project.display_name(file)?;
        if extension_of(&name) != EXTENSION {
            return Err(AppError::new(
                "not-a-dashboard",
                "That file is not a Kola Hub dashboard.",
            ));
        }
        let handle = o.project.open_file(file)?;
        let dashboard = load_definition(BufReader::new(handle)).map_err(|e| dash_failure(&e))?;
        o.dashboard = dashboard;
        o.file = Some(file.clone());
        o.unsaved = false;
        o.forget_journal();
        Ok(o.state())
    })
}

/// Replaces the definition with an edited one. Nothing is written until it is saved.
pub fn dash_set(shell: &Shell, session: &str, dashboard: Dashboard) -> AppResult<DashState> {
    with_open(shell, session, |o| {
        dashboard.validate().map_err(|e| dash_failure(&e))?;
        o.dashboard = dashboard;
        o.unsaved = true;
        o.write_journal();
        Ok(o.state())
    })
}

/// Works out every tile and chart over the open table.
pub fn dash_refresh(shell: &Shell, session: &str) -> AppResult<Evaluation> {
    with_open(shell, session, |o| {
        evaluate(&o.dashboard, &o.table).map_err(|e| dash_failure(&e))
    })
}

/// A file name stem made only of plain characters.
fn safe_stem(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let mut stem = plain.trim().trim_matches('.').trim().to_owned();
    while stem.len() > MAX_STEM_BYTES {
        stem.pop();
    }
    if stem.is_empty() {
        "Dashboard".to_owned()
    } else {
        stem
    }
}

fn write_to(dashboard: &Dashboard, file: &mut fs::File) -> io::Result<()> {
    let mut out = BufWriter::new(file);
    save_definition(dashboard, &mut out).map_err(io::Error::other)?;
    io::Write::flush(&mut out)
}

/// The first save of a dashboard: a new file named after it, numbered when the name is taken.
/// An existing file is never replaced.
fn create_first_file(
    shell: &Shell,
    project: &Project,
    dashboard: &Dashboard,
) -> AppResult<SavedFile> {
    let root = shell.root_of(&project.id())?.canonicalize()?;
    let stem = safe_stem(&dashboard.name);
    for n in 1..=MAX_NAME_TRIES {
        let name = if n == 1 {
            format!("{stem}.{EXTENSION}")
        } else {
            format!("{stem} {n}.{EXTENSION}")
        };
        let full = resolve_new(&root, std::path::Path::new(&name))?;
        if fs::symlink_metadata(&full).is_ok() {
            continue;
        }
        match write_new_with(&full, |f| write_to(dashboard, f)) {
            Ok(()) => {
                let id = project.register_file(&name)?;
                return Ok(SavedFile { id, name });
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(AppError::new(
        "too-many-copies",
        "Too many saved dashboards share that name. Move some away and try again.",
    ))
}

/// Saves the dashboard. The first save makes a new `.khdash` file. After that each save is a new
/// version beside it, such as `Sales (saved).khdash`. No existing file is ever written over.
pub fn dash_save(shell: &Shell, session: &str) -> AppResult<SavedFile> {
    with_open(shell, session, |o| {
        o.dashboard.validate().map_err(|e| dash_failure(&e))?;
        let saved = match &o.file {
            Some(file) => o
                .project
                .save_beside(file, SAVE_LABEL, |f| write_to(&o.dashboard, f))?,
            None => create_first_file(shell, &o.project, &o.dashboard)?,
        };
        if o.file.is_none() {
            o.file = Some(saved.id.clone());
        }
        o.unsaved = false;
        o.forget_journal();
        Ok(saved)
    })
}

#[cfg(test)]
mod contract_tests;
#[cfg(test)]
mod tests;
