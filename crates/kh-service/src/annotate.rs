//! Annotate: one labels engine per open project, kept in the project's own database.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub use kh_annotate::{
    Agreement, Choice, Decision, DisagreementPage, ExportOptions, LabelsReport, QueueView,
    RecordView, ReviewId, ReviewInfo, SetId, SetInfo, SetSpec,
};
use kh_annotate::{AnnotateError, Annotator, MAX_RECORDS, MAX_TOTAL_TEXT_BYTES};
use kh_formats::{CsvLimits, XlsxBook, XlsxError, XlsxLimits, read_csv, sniff_delimiter};
use kh_store::{FileId, Project, ProjectId};
use serde::{Deserialize, Serialize};

pub use crate::annotate_read::{annotate_peek_records, annotate_peek_sets};
use crate::error::{AppError, AppResult};
use crate::shell::Shell;

/// Most projects with Annotate open at once.
pub const MAX_ANNOTATE_SESSIONS: usize = 3;
/// Most records one list request may ask for.
pub const MAX_RECORD_WINDOW: u32 = 500;
/// Most disagreements one page may hold.
pub const MAX_DISAGREEMENT_PAGE: u32 = 500;
/// The database file inside a project's working folder. `kh-store` owns the name.
pub(crate) const PROJECT_DB: &str = "project.sqlite";
const SNIFF_BYTES: usize = 8192;
const NAME_CHARS: usize = 60;
/// Largest Excel file Annotate opens, matching Dashboards.
const MAX_XLSX_FILE_BYTES: u64 = 50 << 20;
/// Most cells an Excel sheet may span, matching Clean and Dashboards.
const XLSX_SPAN_CELLS: u64 = 8_000_000;
/// Most bytes the shared strings of one workbook may unpack to, matching Clean.
const XLSX_STRINGS_BYTES: u64 = 64 << 20;
/// Most bytes all parts of one workbook may unpack to, matching Clean.
const XLSX_UNPACKED_BYTES: u64 = 256 << 20;

struct Open {
    project: Project,
    annotator: Annotator,
}

type Shared = Arc<Mutex<Open>>;

/// The open Annotate sessions of a shell.
#[derive(Default)]
pub(crate) struct Registry {
    next: AtomicU64,
    open: Mutex<HashMap<String, (ProjectId, Shared)>>,
}

fn locked<T>(mutex: &Mutex<T>) -> AppResult<MutexGuard<'_, T>> {
    mutex.lock().map_err(|_| AppError::internal())
}

impl From<AnnotateError> for AppError {
    fn from(error: AnnotateError) -> Self {
        let code = match &error {
            AnnotateError::Database(_) => "annotate-database",
            AnnotateError::NewerVersion => "newer-version",
            AnnotateError::NotFound(_) => "not-found",
            AnnotateError::Invalid(_) => "invalid",
            AnnotateError::TooLarge(_) => "too-large",
            AnnotateError::WrongFile(_) => "wrong-file",
            AnnotateError::Io(_) => "io",
        };
        // The database text can name the project folder, so it never crosses to the interface.
        let message = match &error {
            AnnotateError::Database(_) => {
                "The labels could not be saved or read. Check that the disk is not full and the folder is not read only."
                    .to_owned()
            }
            other => other.message(),
        };
        Self::new(code, message)
    }
}

/// A project open in Annotate.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotateSession {
    /// Id for every later call.
    pub session_id: String,
    /// The sets in this project.
    pub sets: Vec<SetInfo>,
}

/// The columns of a file, so a person can pick the one that holds the text.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileColumns {
    /// The file's name.
    pub file_name: String,
    /// Sheet names when the file is an Excel workbook, empty for CSV.
    pub sheets: Vec<String>,
    /// The sheet that was read, or none for CSV.
    pub sheet: Option<String>,
    /// Column names, in order.
    pub columns: Vec<String>,
    /// Records the file would give.
    pub row_count: usize,
}

/// A file that was written. Only its own name is returned.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedFile {
    /// The file's name.
    pub name: String,
}

/// How an export is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    /// One row per record, for spreadsheets.
    Csv,
    /// One line of JSON per record.
    Jsonl,
}

/// What a person is saving, to name the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// Records and labels for another person.
    Pack,
    /// Labels to send back.
    Labels,
    /// A finished export.
    Export(ExportFormat),
}

impl FileKind {
    /// The extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Pack => "khpack",
            Self::Labels => "khlabels",
            Self::Export(ExportFormat::Csv) => "csv",
            Self::Export(ExportFormat::Jsonl) => "jsonl",
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Self::Pack => "pack",
            Self::Labels => "labels",
            Self::Export(_) => "labelled",
        }
    }
}

fn with_open<T>(
    shell: &Shell,
    session: &str,
    run: impl FnOnce(&mut Open) -> AppResult<T>,
) -> AppResult<T> {
    let shared = {
        let open = locked(&shell.annotate.open)?;
        open.get(session)
            .map(|(_, s)| Arc::clone(s))
            .ok_or_else(AppError::not_found)?
    };
    let mut guard = locked(&shared)?;
    run(&mut guard)
}

/// Opens Annotate on a project. Opening the same project twice gives the same session.
pub fn annotate_open(shell: &Shell, project_id: &ProjectId) -> AppResult<AnnotateSession> {
    // Held until the session is listed, so two opens at once cannot pass the cap or both open one project.
    let mut registry = locked(&shell.annotate.open)?;
    let existing = registry
        .iter()
        .find(|(_, (p, _))| p == project_id)
        .map(|(id, (_, open))| (id.clone(), Arc::clone(open)));
    if let Some((session_id, open)) = existing {
        drop(registry);
        let sets = locked(&open)?.annotator.sets()?;
        return Ok(AnnotateSession { session_id, sets });
    }
    if registry.len() >= MAX_ANNOTATE_SESSIONS {
        return Err(AppError::new(
            "annotate-too-many-open",
            "Too many projects are open for labelling. Close one first.",
        ));
    }
    let project = shell.project(project_id)?;
    let db = shell
        .root_of(project_id)?
        .join(kh_store::names::WORK_DIR)
        .join(PROJECT_DB);
    let annotator = Annotator::open(&db)?;
    let sets = annotator.sets()?;
    let session_id = format!(
        "a{}",
        shell.annotate.next.fetch_add(1, Ordering::Relaxed) + 1
    );
    let open = Arc::new(Mutex::new(Open { project, annotator }));
    registry.insert(session_id.clone(), (project_id.clone(), open));
    Ok(AnnotateSession { session_id, sets })
}

/// Closes a session. Every label is already saved. Closing one that is not open is not an error.
pub fn annotate_close(shell: &Shell, session: &str) -> AppResult<()> {
    locked(&shell.annotate.open)?.remove(session);
    Ok(())
}

/// How many projects are open in Annotate.
pub fn annotate_open_count(shell: &Shell) -> usize {
    shell.annotate.open.lock().map_or(0, |o| o.len())
}

/// Every set in the project.
pub fn annotate_sets(shell: &Shell, session: &str) -> AppResult<Vec<SetInfo>> {
    with_open(shell, session, |o| Ok(o.annotator.sets()?))
}

fn is_xlsx(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("xlsx"))
}

fn xlsx_limits() -> XlsxLimits {
    XlsxLimits {
        max_file_bytes: MAX_XLSX_FILE_BYTES,
        max_unpacked_bytes: XLSX_UNPACKED_BYTES,
        max_shared_strings_bytes: XLSX_STRINGS_BYTES,
        max_total_bytes: MAX_TOTAL_TEXT_BYTES.saturating_mul(2),
        max_table_cells: XLSX_SPAN_CELLS,
        ..XlsxLimits::default()
    }
}

fn xlsx_too_big() -> AppError {
    AppError::new(
        "too-large",
        "This Excel file is too big for Annotate. Open it in Clean, keep the column you need, and use the smaller copy.",
    )
}

fn xlsx_failure(error: &XlsxError) -> AppError {
    match error {
        XlsxError::TooLarge(_) => xlsx_too_big(),
        XlsxError::Io(_) => AppError::new("cannot-open", "The file could not be read."),
        other => AppError::new(
            "cannot-open",
            format!("This file cannot be opened as a table: {other}."),
        ),
    }
}

struct ReadTable {
    file_name: String,
    table: kh_core::Table,
    sheets: Vec<String>,
    sheet: Option<String>,
}

fn read_table(project: &Project, file: &FileId, sheet: Option<&str>) -> AppResult<ReadTable> {
    let file_name = project.display_name(file)?;
    if is_xlsx(&file_name) {
        let handle = project.open_file(file)?;
        if handle.metadata()?.len() > MAX_XLSX_FILE_BYTES {
            return Err(xlsx_too_big());
        }
        let mut book =
            XlsxBook::open(BufReader::new(handle), xlsx_limits()).map_err(|e| xlsx_failure(&e))?;
        let sheets = book.sheet_names();
        let chosen = match sheet {
            Some(name) => name.to_owned(),
            None => sheets
                .first()
                .cloned()
                .ok_or_else(|| AppError::new("cannot-open", "This Excel file has no sheets."))?,
        };
        let table = book.read_table(&chosen).map_err(|e| xlsx_failure(&e))?;
        return Ok(ReadTable {
            file_name,
            table,
            sheets,
            sheet: Some(chosen),
        });
    }
    let mut handle = project.open_file(file)?;
    let mut sample = vec![0u8; SNIFF_BYTES];
    let read = handle.read(&mut sample)?;
    handle.seek(SeekFrom::Start(0))?;
    let limits = CsvLimits {
        max_rows: Some(MAX_RECORDS + 1),
        max_total_bytes: MAX_TOTAL_TEXT_BYTES.saturating_mul(2),
        ..CsvLimits::default()
    };
    let (table, _) = read_csv(
        BufReader::new(handle),
        sniff_delimiter(&sample[..read]),
        &limits,
    )
    .map_err(|e| {
        AppError::new(
            "cannot-open",
            format!("This file cannot be opened as a table: {e}."),
        )
    })?;
    Ok(ReadTable {
        file_name,
        table,
        sheets: Vec::new(),
        sheet: None,
    })
}

/// The column names of a project file. `sheet` chooses which sheet to read from an Excel file.
pub fn annotate_file_columns(
    shell: &Shell,
    session: &str,
    file: &FileId,
    sheet: Option<&str>,
) -> AppResult<FileColumns> {
    with_open(shell, session, |o| {
        let read = read_table(&o.project, file, sheet)?;
        Ok(FileColumns {
            file_name: read.file_name,
            sheets: read.sheets,
            sheet: read.sheet,
            columns: read.table.column_names().to_vec(),
            row_count: read.table.row_count(),
        })
    })
}

/// Makes a set from one column of a project file. `sheet` chooses which sheet to read from an Excel file.
pub fn annotate_create_set(
    shell: &Shell,
    session: &str,
    file: &FileId,
    sheet: Option<&str>,
    column: usize,
    spec: &SetSpec,
) -> AppResult<SetInfo> {
    with_open(shell, session, |o| {
        let read = read_table(&o.project, file, sheet)?;
        Ok(o.annotator.create_set(spec, &read.table, column)?)
    })
}

/// Edits a set. A label that has been used keeps its number and its name.
pub fn annotate_update_set(
    shell: &Shell,
    session: &str,
    set: SetId,
    spec: &SetSpec,
) -> AppResult<SetInfo> {
    with_open(shell, session, |o| Ok(o.annotator.update_set(set, spec)?))
}

/// Removes a set and all its labels, history, comparisons and decisions from the project database.
/// Never touches the source table file in the project folder.
pub fn annotate_delete_set(shell: &Shell, session: &str, set: SetId) -> AppResult<()> {
    with_open(shell, session, |o| Ok(o.annotator.delete_set(set)?))
}

/// The labelling screen state.
pub fn annotate_queue(shell: &Shell, session: &str, set: SetId) -> AppResult<QueueView> {
    with_open(shell, session, |o| Ok(o.annotator.queue(set)?))
}

/// Gives the record on screen a label.
pub fn annotate_label(shell: &Shell, session: &str, set: SetId, key: u8) -> AppResult<QueueView> {
    with_open(shell, session, |o| Ok(o.annotator.label(set, key)?))
}

/// Skips the record on screen.
pub fn annotate_skip(shell: &Shell, session: &str, set: SetId) -> AppResult<QueueView> {
    with_open(shell, session, |o| Ok(o.annotator.skip(set)?))
}

/// Flags or unflags the record on screen.
pub fn annotate_toggle_flag(shell: &Shell, session: &str, set: SetId) -> AppResult<QueueView> {
    with_open(shell, session, |o| Ok(o.annotator.toggle_flag(set)?))
}

/// Undoes the last action.
pub fn annotate_undo(shell: &Shell, session: &str, set: SetId) -> AppResult<QueueView> {
    with_open(shell, session, |o| Ok(o.annotator.undo(set)?))
}

/// Redoes the last undone action.
pub fn annotate_redo(shell: &Shell, session: &str, set: SetId) -> AppResult<QueueView> {
    with_open(shell, session, |o| Ok(o.annotator.redo(set)?))
}

/// Goes to a record by its zero based index.
pub fn annotate_move_to(
    shell: &Shell,
    session: &str,
    set: SetId,
    index: u32,
) -> AppResult<QueueView> {
    with_open(shell, session, |o| Ok(o.annotator.move_to(set, index)?))
}

/// Goes forward or back by some records.
pub fn annotate_move_by(
    shell: &Shell,
    session: &str,
    set: SetId,
    delta: i32,
) -> AppResult<QueueView> {
    with_open(shell, session, |o| Ok(o.annotator.move_by(set, delta)?))
}

/// A window of records, for the list view.
pub fn annotate_records(
    shell: &Shell,
    session: &str,
    set: SetId,
    start: u32,
    count: u32,
) -> AppResult<Vec<RecordView>> {
    with_open(shell, session, |o| {
        Ok(o.annotator
            .records_window(set, start, count.min(MAX_RECORD_WINDOW))?)
    })
}

/// The labels files loaded for a set.
pub fn annotate_reviews(shell: &Shell, session: &str, set: SetId) -> AppResult<Vec<ReviewInfo>> {
    with_open(shell, session, |o| Ok(o.annotator.reviews(set)?))
}

/// Forgets a loaded labels file and the decisions made against it.
pub fn annotate_delete_review(shell: &Shell, session: &str, review: ReviewId) -> AppResult<()> {
    with_open(shell, session, |o| Ok(o.annotator.delete_review(review)?))
}

/// How much two labellers agree.
pub fn annotate_agreement(shell: &Shell, session: &str, review: ReviewId) -> AppResult<Agreement> {
    with_open(shell, session, |o| Ok(o.annotator.agreement(review)?))
}

/// A page of disagreements.
pub fn annotate_disagreements(
    shell: &Shell,
    session: &str,
    review: ReviewId,
    offset: u32,
    limit: u32,
) -> AppResult<DisagreementPage> {
    with_open(shell, session, |o| {
        Ok(o.annotator
            .disagreements(review, offset, limit.min(MAX_DISAGREEMENT_PAGE))?)
    })
}

/// Records who settled a disagreement.
pub fn annotate_decide(
    shell: &Shell,
    session: &str,
    review: ReviewId,
    index: u32,
    choice: Choice,
    other_labels: &[u8],
    decided_by: &str,
) -> AppResult<Decision> {
    with_open(shell, session, |o| {
        Ok(o.annotator
            .decide(review, index, choice, other_labels, decided_by)?)
    })
}

/// Takes a decision back.
pub fn annotate_clear_decision(
    shell: &Shell,
    session: &str,
    review: ReviewId,
    index: u32,
) -> AppResult<()> {
    with_open(shell, session, |o| {
        Ok(o.annotator.clear_decision(review, index)?)
    })
}

/// A file name to offer in a save dialog: the set's name made safe, then what the file is.
pub fn annotate_suggested_name(
    shell: &Shell,
    session: &str,
    set: SetId,
    kind: FileKind,
) -> AppResult<String> {
    with_open(shell, session, |o| {
        let info = o.annotator.set_info(set)?;
        let stem: String = info
            .spec
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' {
                    c
                } else {
                    '-'
                }
            })
            .take(NAME_CHARS)
            .collect();
        Ok(format!(
            "{} {}.{}",
            stem.trim(),
            kind.suffix(),
            kind.extension()
        ))
    })
}

/// Opens a file the person chose outside the project. Anything but a plain file is refused, so a
/// pipe or device cannot hang the app.
fn open_chosen(path: &Path) -> AppResult<File> {
    let refused = || AppError::new("not-a-file", "That is not a file Kola Hub can read.");
    // Looked at before opening: Windows will not open a folder, and opening a pipe would wait forever.
    if !std::fs::metadata(path)?.is_file() {
        return Err(refused());
    }
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(refused());
    }
    Ok(file)
}

/// Writes a new file and never replaces one. The bytes are whole on disk before the name appears.
fn write_new(
    dest: &Path,
    produce: impl FnOnce(&mut BufWriter<&mut File>) -> Result<(), AnnotateError>,
) -> AppResult<ExportedFile> {
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| AppError::new("unusable-location", "Choose a file name."))?;
    let mut failure = None;
    let result = kh_store::atomic::write_new_with(dest, |file| {
        let mut out = BufWriter::new(file);
        match produce(&mut out) {
            Ok(()) => out.flush(),
            Err(e) => {
                failure = Some(e);
                Err(io::Error::other("not written"))
            }
        }
    });
    if let Some(e) = failure {
        return Err(e.into());
    }
    match result {
        Ok(()) => Ok(ExportedFile { name }),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(AppError::new(
            "file-exists",
            "A file with that name is already there. Nothing was changed. Choose a new name.",
        )),
        Err(e) => Err(e.into()),
    }
}

/// Writes a pack for another labeller.
pub fn annotate_make_pack(
    shell: &Shell,
    session: &str,
    set: SetId,
    dest: &Path,
) -> AppResult<ExportedFile> {
    with_open(shell, session, |o| {
        write_new(dest, |w| o.annotator.make_pack(set, w))
    })
}

/// Opens a pack someone sent as a new set.
pub fn annotate_import_pack(
    shell: &Shell,
    session: &str,
    source: &Path,
    labeller: &str,
) -> AppResult<SetInfo> {
    let file = open_chosen(source)?;
    with_open(shell, session, |o| {
        Ok(o.annotator.import_pack(file, labeller)?)
    })
}

/// Writes this set's labels to send back.
pub fn annotate_save_labels(
    shell: &Shell,
    session: &str,
    set: SetId,
    dest: &Path,
) -> AppResult<ExportedFile> {
    with_open(shell, session, |o| {
        write_new(dest, |w| o.annotator.export_labels(set, w))
    })
}

/// Loads another labeller's file for comparing.
pub fn annotate_load_labels(
    shell: &Shell,
    session: &str,
    set: SetId,
    source: &Path,
) -> AppResult<LabelsReport> {
    let file = open_chosen(source)?;
    with_open(shell, session, |o| {
        Ok(o.annotator.load_labels(set, file)?)
    })
}

/// Writes the finished labels as CSV or JSON Lines.
pub fn annotate_export(
    shell: &Shell,
    session: &str,
    set: SetId,
    format: ExportFormat,
    options: &ExportOptions,
    dest: &Path,
) -> AppResult<ExportedFile> {
    with_open(shell, session, |o| {
        write_new(dest, |w| match format {
            ExportFormat::Csv => o.annotator.export_csv(set, options, w),
            ExportFormat::Jsonl => o.annotator.export_jsonl(set, options, w),
        })
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;

    use kh_annotate::LabelDef;

    use super::*;
    use crate::projects::tests::shell_with_project;

    const REVIEWS: &str = "id,comment\n1,Great service\n2,Terrible\n3,Okay\n";

    pub(crate) fn spec() -> SetSpec {
        let label = |key, name: &str| LabelDef {
            key,
            name: name.to_owned(),
            description: String::new(),
            colour: String::new(),
        };
        SetSpec {
            name: "Reviews".to_owned(),
            multi: false,
            notes: String::new(),
            labeller: "Ana".to_owned(),
            labels: vec![label(1, "Good"), label(2, "Bad")],
        }
    }

    pub(crate) fn opened() -> (
        tempfile::TempDir,
        tempfile::TempDir,
        Shell,
        AnnotateSession,
        FileId,
    ) {
        let (data, folder, shell, view) = shell_with_project();
        fs::write(folder.path().join("reviews.csv"), REVIEWS).expect("csv");
        let file = crate::projects::files_list(&shell, &view.id).expect("files")[0]
            .id
            .clone();
        let session = annotate_open(&shell, &view.id).expect("open");
        (data, folder, shell, session, file)
    }

    #[test]
    fn labels_live_in_the_project_database_and_no_path_leaves() {
        let (data, folder, shell, session, file) = opened();
        let id = &session.session_id;
        assert!(
            folder
                .path()
                .join(kh_store::names::WORK_DIR)
                .join(PROJECT_DB)
                .is_file()
        );
        let columns = annotate_file_columns(&shell, id, &file, None).expect("columns");
        assert_eq!(columns.columns, ["id", "comment"]);
        assert!(columns.sheets.is_empty());
        assert_eq!(columns.sheet, None);
        let set = annotate_create_set(&shell, id, &file, None, 1, &spec()).expect("set");
        let queue = annotate_label(&shell, id, set.id, 1).expect("label");
        assert_eq!(queue.progress.labelled, 1);
        let text = serde_json::to_string(&(&columns, &set, &queue)).expect("json");
        for root in [folder.path(), data.path()] {
            assert!(!text.contains(&*root.to_string_lossy()), "{text}");
        }
        // A second session on the same project is the same session, and keeps the labels.
        let project = shell.library().expect("library").list()[0].id.clone();
        let again = annotate_open(&shell, &project).expect("again");
        assert_eq!(again.session_id, *id);
        assert_eq!(annotate_open_count(&shell), 1);
        annotate_close(&shell, id).expect("close");
        let reopened = annotate_open(&shell, &project).expect("reopen");
        assert_eq!(reopened.sets[0].record_count, 3);
        assert_eq!(
            annotate_queue(&shell, &reopened.session_id, set.id)
                .expect("queue")
                .progress
                .labelled,
            1
        );
    }

    #[test]
    fn files_are_written_new_and_never_over_another() {
        let (_data, folder, shell, session, file) = opened();
        let id = &session.session_id;
        let set = annotate_create_set(&shell, id, &file, None, 1, &spec()).expect("set");
        annotate_label(&shell, id, set.id, 2).expect("label");
        let out = folder.path().join("out.csv");
        let written = annotate_export(
            &shell,
            id,
            set.id,
            ExportFormat::Csv,
            &ExportOptions::default(),
            &out,
        )
        .expect("export");
        assert_eq!(written.name, "out.csv");
        let before = fs::read(&out).expect("read");
        let clash = annotate_export(
            &shell,
            id,
            set.id,
            ExportFormat::Csv,
            &ExportOptions::default(),
            &out,
        )
        .expect_err("exists");
        assert_eq!(clash.code, "file-exists");
        assert_eq!(fs::read(&out).expect("read"), before);
        // The original table is untouched and no stray temporary file is left.
        assert_eq!(
            fs::read_to_string(folder.path().join("reviews.csv")).expect("read"),
            REVIEWS
        );
        let names: Vec<_> = fs::read_dir(folder.path())
            .expect("dir")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
    }

    #[test]
    fn a_pack_and_a_labels_file_travel_to_another_labeller() {
        let (_data, folder, shell, session, file) = opened();
        let id = &session.session_id;
        let set = annotate_create_set(&shell, id, &file, None, 1, &spec()).expect("set");
        annotate_label(&shell, id, set.id, 1).expect("label");
        let pack = folder.path().join("a.khpack");
        annotate_make_pack(&shell, id, set.id, &pack).expect("pack");
        let theirs = annotate_import_pack(&shell, id, &pack, "Ben").expect("import");
        assert_eq!(theirs.pack_id, set.pack_id);
        annotate_label(&shell, id, theirs.id, 2).expect("label");
        let labels = folder.path().join("b.khlabels");
        annotate_save_labels(&shell, id, theirs.id, &labels).expect("labels");
        let report = annotate_load_labels(&shell, id, set.id, &labels).expect("load");
        assert_eq!(report.accepted, 1);
        let agreement = annotate_agreement(&shell, id, report.review_id).expect("agreement");
        assert_eq!(agreement.disagreements, 1);
        let page = annotate_disagreements(&shell, id, report.review_id, 0, 9_999).expect("page");
        assert_eq!(page.total, 1);
        assert_eq!(
            annotate_suggested_name(&shell, id, set.id, FileKind::Pack).expect("name"),
            "Reviews pack.khpack"
        );
    }

    #[test]
    fn hostile_files_and_unknown_sessions_get_plain_errors() {
        let (_data, folder, shell, session, file) = opened();
        let id = &session.session_id;
        let set = annotate_create_set(&shell, id, &file, None, 1, &spec()).expect("set");
        let junk = folder.path().join("junk.khpack");
        fs::write(&junk, "{ not a pack").expect("junk");
        assert_eq!(
            annotate_import_pack(&shell, id, &junk, "Ben")
                .expect_err("junk")
                .code,
            "wrong-file"
        );
        assert_eq!(
            annotate_import_pack(&shell, id, folder.path(), "Ben")
                .expect_err("folder")
                .code,
            "not-a-file"
        );
        assert_eq!(
            annotate_queue(&shell, "a999", set.id)
                .expect_err("gone")
                .code,
            "not-found"
        );
        assert_eq!(
            annotate_queue(&shell, id, 4242).expect_err("set").code,
            "not-found"
        );
        let bad = annotate_create_set(&shell, id, &file, None, 9, &spec()).expect_err("column");
        assert_eq!(bad.code, "invalid");
    }

    #[test]
    fn xlsx_sheet_can_be_picked_and_hostile_xlsx_is_refused() {
        use kh_formats::{WriteBook, WriteCell, WriteSheet, write_xlsx};

        let (_data, folder, shell, session, _csv) = opened();
        let id = &session.session_id;
        let book = WriteBook {
            sheets: vec![
                WriteSheet {
                    name: "Summary".to_owned(),
                    rows: vec![
                        vec![WriteCell::text("metric")],
                        vec![WriteCell::text("total")],
                    ],
                    ..WriteSheet::default()
                },
                WriteSheet {
                    name: "Feedback".to_owned(),
                    rows: vec![
                        vec![WriteCell::text("id"), WriteCell::text("note")],
                        vec![WriteCell::text("1"), WriteCell::text("Quick reply")],
                        vec![WriteCell::text("2"), WriteCell::text("Needs work")],
                    ],
                    ..WriteSheet::default()
                },
            ],
            charts: Vec::new(),
        };
        let bytes = write_xlsx(&book).expect("xlsx");
        fs::write(folder.path().join("survey.xlsx"), &bytes).expect("write");
        fs::write(folder.path().join("broken.xlsx"), b"not a zip").expect("bad");
        let project = shell.library().expect("library").list()[0].id.clone();
        let files = crate::projects::files_list(&shell, &project).expect("files");
        let xlsx = files
            .iter()
            .find(|f| f.name == "survey.xlsx")
            .expect("survey")
            .id
            .clone();
        let broken = files
            .iter()
            .find(|f| f.name == "broken.xlsx")
            .expect("broken")
            .id
            .clone();

        let first = annotate_file_columns(&shell, id, &xlsx, None).expect("default sheet");
        assert_eq!(first.sheets, ["Summary", "Feedback"]);
        assert_eq!(first.sheet.as_deref(), Some("Summary"));
        assert_eq!(first.columns, ["metric"]);
        assert_eq!(first.row_count, 1);

        let second =
            annotate_file_columns(&shell, id, &xlsx, Some("Feedback")).expect("picked sheet");
        assert_eq!(second.sheet.as_deref(), Some("Feedback"));
        assert_eq!(second.columns, ["id", "note"]);
        assert_eq!(second.row_count, 2);

        let set =
            annotate_create_set(&shell, id, &xlsx, Some("Feedback"), 1, &spec()).expect("set");
        assert_eq!(set.record_count, 2);
        let recs = annotate_records(&shell, id, set.id, 0, 10).expect("recs");
        assert_eq!(recs[0].text, "Quick reply");
        assert_eq!(recs[1].text, "Needs work");

        assert_eq!(
            annotate_file_columns(&shell, id, &xlsx, Some("Missing"))
                .expect_err("missing sheet")
                .code,
            "cannot-open"
        );
        assert_eq!(
            annotate_file_columns(&shell, id, &broken, None)
                .expect_err("broken xlsx")
                .code,
            "cannot-open"
        );
        // The workbook on disk is untouched.
        assert_eq!(
            fs::read(folder.path().join("survey.xlsx")).expect("read"),
            bytes
        );
    }

    #[test]
    fn deleting_a_set_removes_only_the_set_and_never_touches_source_files() {
        let (_data, folder, shell, session, file) = opened();
        let id = &session.session_id;
        let project = shell.library().expect("library").list()[0].id.clone();
        let set = annotate_create_set(&shell, id, &file, None, 1, &spec()).expect("set");
        annotate_label(&shell, id, set.id, 1).expect("label");

        annotate_delete_set(&shell, id, set.id).expect("delete");
        assert!(annotate_sets(&shell, id).expect("sets").is_empty());
        assert_eq!(
            annotate_delete_set(&shell, id, set.id)
                .expect_err("gone")
                .code,
            "not-found"
        );
        // The source file is untouched and nothing was moved to Recently deleted.
        assert_eq!(
            fs::read_to_string(folder.path().join("reviews.csv")).expect("read"),
            REVIEWS
        );
        assert!(
            crate::projects::trash_list(&shell, &project)
                .expect("trash")
                .is_empty()
        );
    }

    #[test]
    fn only_a_few_projects_open_at_once() {
        let (_data, _folder, shell, _session, _file) = opened();
        let mut folders = Vec::new();
        for _ in 1..MAX_ANNOTATE_SESSIONS {
            let folder = tempfile::tempdir().expect("folder");
            let view = crate::projects::project_open_folder(&shell, folder.path()).expect("p");
            annotate_open(&shell, &view.id).expect("open");
            folders.push(folder);
        }
        let folder = tempfile::tempdir().expect("folder");
        let view = crate::projects::project_open_folder(&shell, folder.path()).expect("p");
        assert_eq!(
            annotate_open(&shell, &view.id).expect_err("cap").code,
            "annotate-too-many-open"
        );
    }
}
