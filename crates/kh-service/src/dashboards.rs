//! Dashboards: one table from a project file, one dashboard definition on top of it.
//!
//! A dashboard is an ordinary `.khdash` file in the project folder. It is never written over
//! another file: the first save makes a new file, later saves make a new version beside it.

use std::collections::HashMap;
use std::fs;
use std::io::{self, BufReader, BufWriter};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use kh_core::Table;
use kh_dash::{
    DashError, Dashboard, Evaluation, Problems, check_columns, evaluate, load_definition,
    save_definition,
};
use kh_store::atomic::write_new_with;
use kh_store::names::{WORK_DIR, resolve_new};
use kh_store::{FileId, Project, ProjectId, SavedFile};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::shell::{Ledger, Shell};

mod export;
mod journal;
mod picture;
mod source;

pub use picture::{PictureKind, decode_picture, picture_file_name, write_picture};

use source::{read_csv_table, read_xlsx_table};

/// Most dashboards open at once. Each holds the whole table of its source in memory.
pub const MAX_DASH_SESSIONS: usize = 3;
/// Most files listed, so a huge folder cannot flood the window.
const MAX_LISTED: usize = 10_000;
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
    /// The file last opened or saved. Saves are new versions beside the one first opened or saved.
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
    /// The newest version saved beside `file` in this session.
    latest: Option<FileId>,
    unsaved: bool,
    root: PathBuf,
    source: FileId,
    sheet: Option<String>,
    journal_failed: bool,
    ledger: Arc<Ledger>,
    /// Bytes of the shared memory budget this table holds.
    charged: usize,
    /// A read-only session never reads, writes, sets aside or removes the safety copy.
    read_only: bool,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.ledger.give_back(self.charged);
    }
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
    let project = Project::open_without_repair(&root)?;
    let mut out = DashFiles {
        tables: Vec::new(),
        dashboards: Vec::new(),
    };
    let mut found = Vec::new();
    for entry in fs::read_dir(&root)?.flatten() {
        if found.len() >= MAX_LISTED {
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
        let size_bytes = entry.metadata().map_or(0, |m| m.len());
        found.push((name, size_bytes, kind));
    }
    let names: Vec<&str> = found.iter().map(|(n, _, _)| n.as_str()).collect();
    let ids = project.register_files(&names)?;
    for ((name, size_bytes, kind), id) in found.into_iter().zip(ids) {
        let Some(id) = id else {
            continue;
        };
        match kind {
            Some(kind) => out.tables.push(TableFile {
                id,
                name,
                size_bytes,
                kind,
            }),
            None => out.dashboards.push(DashboardFile {
                id,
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
        Some(TableKind::Xlsx) => source::sheet_names(&project, file),
        None => Err(not_a_table()),
    }
}

fn not_a_table() -> AppError {
    AppError::new(
        "not-a-table",
        "Dashboards can read CSV and Excel (.xlsx) files.",
    )
}

fn stem_of(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

fn clip(name: &str) -> String {
    name.chars().take(100).collect()
}

fn memory_failure() -> AppError {
    AppError::new(
        "too-much-memory",
        "There is not enough memory to hold this table. Close another file and try again.",
    )
}

/// Reads the source under the table limits. Excel gives back the sheet it read.
fn read_source(
    project: &Project,
    file: &FileId,
    name: &str,
    sheet: Option<&str>,
) -> AppResult<(Table, Option<String>)> {
    match table_kind(name) {
        Some(TableKind::Csv) => Ok((read_csv_table(project, file)?, None)),
        Some(TableKind::Xlsx) => {
            let (table, sheet) = read_xlsx_table(project, file, sheet)?;
            Ok((table, Some(sheet)))
        }
        None => Err(not_a_table()),
    }
}

/// Opens a CSV file, or one sheet of an Excel file (the first when none is named), and starts a
/// blank dashboard on it.
pub fn dash_open_source(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
    sheet: Option<&str>,
) -> AppResult<DashSession> {
    open_source(shell, project, file, sheet, false)
}

/// Like `dash_open_source`, for the AI server: a safety copy the window left is not read, set aside,
/// written or removed, now or by a later load, edit or save.
pub fn dash_open_source_read_only(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
    sheet: Option<&str>,
) -> AppResult<DashSession> {
    open_source(shell, project, file, sheet, true)
}

fn open_source(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
    sheet: Option<&str>,
    read_only: bool,
) -> AppResult<DashSession> {
    let project = shell.project(project)?;
    let source_name = project.display_name(file)?;
    let (table, sheet) = read_source(&project, file, &source_name, sheet)?;
    start_session(shell, project, file, source_name, table, sheet, read_only)
}

fn start_session(
    shell: &Shell,
    project: Project,
    file: &FileId,
    source_name: String,
    table: Table,
    sheet: Option<String>,
    read_only: bool,
) -> AppResult<DashSession> {
    let root = shell.root_of(&project.id())?;
    let ledger = shell.memory();
    let charged = table.heap_bytes();
    ledger.take(charged).map_err(|_| memory_failure())?;
    let mut open = Open {
        project,
        dashboard: Dashboard::new(clip(stem_of(&source_name))),
        table,
        file: None,
        latest: None,
        unsaved: false,
        root,
        source: file.clone(),
        sheet: sheet.clone(),
        journal_failed: false,
        ledger,
        charged,
        read_only,
    };
    let found = if read_only {
        None
    } else {
        journal::read(&open.root, file, sheet.as_deref())
    };
    let recovered = match found {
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

/// Opens a saved dashboard together with the table and sheet it was made from, which the service
/// remembers beside the file. A missing table is named plainly and nothing is guessed.
pub fn dash_open_saved(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
) -> AppResult<DashSession> {
    open_saved(shell, project, file, false)
}

/// The saved file on its table, without reading, writing or removing any recovery file.
pub(crate) fn dash_open_saved_read_only(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
) -> AppResult<DashSession> {
    open_saved(shell, project, file, true)
}

fn open_saved(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
    read_only: bool,
) -> AppResult<DashSession> {
    let project = shell.project(project)?;
    let name = project.display_name(file)?;
    if extension_of(&name) != EXTENSION {
        return Err(not_a_dashboard());
    }
    let root = shell.root_of(&project.id())?;
    let linked = source::read_link(&root, file).ok_or_else(|| {
        AppError::new(
            "source-unknown",
            "This dashboard does not remember its table. Open the table first, then load the dashboard on it.",
        )
    })?;
    let gone = || {
        AppError::new(
            "source-missing",
            "The table this dashboard was made from is gone or has been renamed. Open a table and load the dashboard on it.",
        )
    };
    let source_name = project.display_name(&linked.source).map_err(|_| gone())?;
    if table_kind(&source_name).is_none() {
        return Err(gone());
    }
    let (table, sheet) = match read_source(
        &project,
        &linked.source,
        &source_name,
        linked.sheet.as_deref(),
    ) {
        Ok(read) => read,
        Err(e) if e.code == "cannot-open" || e.code == "not-found" => return Err(gone()),
        Err(e) => return Err(e),
    };
    let mut session = start_session(
        shell,
        project,
        &linked.source,
        source_name,
        table,
        sheet,
        read_only,
    )?;
    let kept = session.recovered && session.state.file.as_ref().is_some_and(|f| f.id == *file);
    if session.recovered && !kept {
        // Loading would remove the safety copy of work the person has not saved.
        let _ = dash_close(shell, &session.session_id);
        return Err(AppError::new(
            "unsaved-dashboard",
            "There is an unsaved dashboard for this table. Open the table to see it, or save it first.",
        ));
    }
    if !kept {
        let id = session.session_id.clone();
        session.state = match with_open(shell, &id, |o| load_into(o, file)) {
            Ok(state) => state,
            Err(e) => {
                let _ = dash_close(shell, &id);
                return Err(e);
            }
        };
        session.recovered = false;
    }
    Ok(session)
}

/// What reading the source again gave.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reread {
    /// True only when the file was read again and the table replaced. When false the numbers still
    /// come from the table read earlier, and `problem` says why.
    pub reread: bool,
    /// Plain words about why the file could not be read again.
    pub problem: Option<String>,
    /// Rows in the table now.
    pub row_count: usize,
    /// Column names of the table now.
    pub columns: Vec<String>,
    /// The dashboard, with the columns it names that the table now lacks.
    pub state: DashState,
}

/// Reads the source file again, so a table that was replaced on disk shows its new numbers. When the
/// file cannot be read the earlier table stays and the answer says so.
pub fn dash_reread(shell: &Shell, session: &str) -> AppResult<Reread> {
    with_open(shell, session, |o| {
        let problem = reread_into(o).err().map(|e| e.message);
        Ok(Reread {
            reread: problem.is_none(),
            problem,
            row_count: o.table.row_count(),
            columns: o.table.column_names().to_vec(),
            state: o.state(),
        })
    })
}

fn reread_into(o: &mut Open) -> AppResult<()> {
    let name = o.project.display_name(&o.source).map_err(|_| {
        AppError::new(
            "source-missing",
            "The table file is gone or was renamed, so the numbers are from when it was opened.",
        )
    })?;
    let (table, _) =
        read_source(&o.project, &o.source, &name, o.sheet.as_deref()).map_err(|e| {
            if e.code == "not-found" {
                AppError::new(
                    "source-missing",
                    "The table file is gone, so the numbers are from when it was opened.",
                )
            } else {
                e
            }
        })?;
    // The new table is charged before the old one is let go, so a failure leaves the old one whole.
    let now = table.heap_bytes();
    if now > o.charged {
        o.ledger
            .take(now - o.charged)
            .map_err(|_| memory_failure())?;
    } else {
        o.ledger.give_back(o.charged - now);
    }
    o.charged = now;
    o.table = table;
    Ok(())
}

impl Open {
    fn state(&self) -> DashState {
        let file = self.latest.as_ref().or(self.file.as_ref()).and_then(|id| {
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
        if self.read_only {
            return;
        }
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
        if self.read_only {
            return;
        }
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
        o.latest = None;
        o.unsaved = true;
        o.write_journal();
        Ok(o.state())
    })
}

fn not_a_dashboard() -> AppError {
    AppError::new("not-a-dashboard", "That file is not a Kola Hub dashboard.")
}

fn load_into(o: &mut Open, file: &FileId) -> AppResult<DashState> {
    let name = o.project.display_name(file)?;
    if extension_of(&name) != EXTENSION {
        return Err(not_a_dashboard());
    }
    let handle = o.project.open_file(file)?;
    let dashboard = load_definition(BufReader::new(handle)).map_err(|e| dash_failure(&e))?;
    o.dashboard = dashboard;
    o.file = Some(file.clone());
    o.latest = None;
    o.unsaved = false;
    o.forget_journal();
    // A dashboard loaded onto a table that has no note yet remembers that table from now on.
    if source::read_link(&o.root, file).is_none() {
        let _ = source::write_link(&o.root, file, &o.source, o.sheet.as_deref());
    }
    Ok(o.state())
}

/// Opens a saved dashboard file onto the open table. Missing columns are reported, not guessed.
pub fn dash_load(shell: &Shell, session: &str, file: &FileId) -> AppResult<DashState> {
    with_open(shell, session, |o| load_into(o, file))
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
    create_new_file(shell, project, &dashboard.name, EXTENSION, |f| {
        write_to(dashboard, f)
    })
}

/// A new file named after `name`, numbered when the name is taken. An existing file is never replaced.
fn create_new_file(
    shell: &Shell,
    project: &Project,
    name: &str,
    extension: &str,
    fill: impl Fn(&mut fs::File) -> io::Result<()>,
) -> AppResult<SavedFile> {
    let root = shell.root_of(&project.id())?.canonicalize()?;
    let stem = safe_stem(name);
    for n in 1..=MAX_NAME_TRIES {
        let name = if n == 1 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem} {n}.{extension}")
        };
        let full = resolve_new(&root, std::path::Path::new(&name))?;
        if fs::symlink_metadata(&full).is_ok() {
            continue;
        }
        match write_new_with(&full, &fill) {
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
        "Too many saved files share that name. Move some away and try again.",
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
        // Without the note the saved file still works, it just cannot find its table by itself.
        let _ = source::write_link(&o.root, &saved.id, &o.source, o.sheet.as_deref());
        if o.file.is_none() {
            o.file = Some(saved.id.clone());
        }
        o.latest = Some(saved.id.clone());
        o.unsaved = false;
        o.forget_journal();
        Ok(saved)
    })
}

/// Saves the numbers and charts as a new Excel workbook beside the project files. The dashboard
/// file and the table are not touched.
pub fn dash_export_xlsx(shell: &Shell, session: &str) -> AppResult<SavedFile> {
    with_open(shell, session, |o| {
        o.dashboard.validate().map_err(|e| dash_failure(&e))?;
        let evaluation = evaluate(&o.dashboard, &o.table).map_err(|e| dash_failure(&e))?;
        let source = o
            .project
            .display_name(&o.source)
            .unwrap_or_else(|_| "the table".to_owned());
        let bytes = export::build(&o.dashboard, &evaluation, &source, o.sheet.as_deref())?;
        create_new_file(shell, &o.project, &o.dashboard.name, "xlsx", |f| {
            io::Write::write_all(f, &bytes)
        })
    })
}

#[cfg(test)]
mod contract_tests;
#[cfg(test)]
mod tests;
