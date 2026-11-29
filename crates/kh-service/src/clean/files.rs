//! Reading a file into a table (CSV, or one sheet of an Excel workbook) and saving the result beside it.

use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use kh_core::Table;
use kh_formats::{
    CsvError, CsvLimits, CsvReport, WriteBook, XlsxBook, XlsxContents, XlsxError, XlsxLimits,
    read_csv, sheet_from_table, sniff_delimiter, write_xlsx,
};
use kh_store::{FileId, Project, SavedFile};
use serde::Serialize;

use crate::error::{AppError, AppResult};

/// Most bytes of cell text one table may hold. A session keeps the table as read and the cleaned copy,
/// so two of these fit in the session memory budget (see `shell.rs`) with room left for the window.
pub(crate) const TABLE_LIMIT_BYTES: usize = 192 << 20;
/// Most cells an Excel sheet may span, counting empty ones between filled cells.
const XLSX_SPAN_CELLS: u64 = 8_000_000;
/// Most bytes the shared strings of one workbook may unpack to. The workbook library loads them whole
/// when it opens, so this stays well under the table limit.
const XLSX_STRINGS_BYTES: u64 = 64 << 20;
/// Most bytes all parts of one workbook may unpack to, counted while unpacking.
const XLSX_UNPACKED_BYTES: u64 = 256 << 20;
/// Sheet name used for a copy saved as Excel when the table did not come from a workbook.
const DEFAULT_SHEET: &str = "Cleaned";
const SNIFF_BYTES: usize = 8192;
const SAVE_LABEL: &str = "cleaned";
const MAX_NAME_TRIES: u32 = 1000;

/// What the file was read as. Cleaned results are always saved as CSV for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    /// A text file with one row per line.
    Csv,
    /// An Excel workbook.
    Xlsx,
}

/// A table and what the reader noticed on the way.
pub(crate) struct Opened {
    pub table: Table,
    pub format: Format,
    /// Every sheet of a workbook, empty for CSV.
    pub sheets: Vec<String>,
    /// The sheet that was read.
    pub sheet: Option<String>,
    /// Things in the workbook that the cleaned copy will not hold.
    pub not_kept: Vec<String>,
    /// Other things a person should know about how the file was read.
    pub notices: Vec<String>,
}

pub(crate) fn format_of(name: &str) -> Format {
    let is_xlsx = Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("xlsx"));
    if is_xlsx { Format::Xlsx } else { Format::Csv }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

fn csv_failure(error: &CsvError) -> AppError {
    let message = match error {
        CsvError::Io(_) => "The file could not be read.".to_owned(),
        other => format!("This file cannot be opened as a table: {other}."),
    };
    AppError::new("cannot-open", message)
}

fn xlsx_failure(error: &XlsxError) -> AppError {
    let (code, message) = match error {
        XlsxError::Locked => (
            "locked",
            "This Excel file is protected or packed in an unusual way. Save an unprotected copy in Excel and open that.",
        ),
        XlsxError::NotXlsx => ("not-xlsx", "This is not an Excel .xlsx file."),
        XlsxError::Damaged => ("damaged", "This Excel file is damaged and cannot be read."),
        XlsxError::TooLarge(_) => (
            "too-large",
            "This Excel file is too large to open here. Save a smaller copy, or only the sheet you need.",
        ),
        XlsxError::Unsupported(_) => (
            "unsupported",
            "Kola Hub cannot open this kind of Excel file.",
        ),
        XlsxError::NoSuchSheet => ("no-such-sheet", "That sheet is not in the file."),
        XlsxError::Empty => ("empty-sheet", "This sheet has nothing in it."),
        XlsxError::Io(_) => ("io", "The file could not be read."),
        _ => ("cannot-open", "This file cannot be opened as a table."),
    };
    AppError::new(code, message)
}

fn csv_notices(report: &CsvReport) -> Vec<String> {
    let mut notices = Vec::new();
    if report.renamed_headers > 0 {
        let n = plural(
            report.renamed_headers,
            "column name was",
            "column names were",
        );
        notices.push(format!(
            "{n} empty or repeated, so they were given new names."
        ));
    }
    if report.blank_lines_skipped > 0 {
        let n = plural(report.blank_lines_skipped, "blank line", "blank lines");
        notices.push(format!(
            "{n} in the file left out, because they are not rows."
        ));
    }
    if report.short_rows > 0 {
        let n = plural(report.short_rows, "row was", "rows were");
        notices.push(format!(
            "{n} shorter than the column names, so empty cells were added."
        ));
    }
    if report.decoded_windows_1252 {
        notices.push(
            "Some text was saved in an older way and was read as Western European (Windows-1252). Check names with accents."
                .to_owned(),
        );
    }
    if report.replaced_bad_bytes {
        notices.push("Some characters could not be read and were replaced by a mark.".to_owned());
    }
    if report.stopped_early {
        notices.push(
            "Only the first rows of this file were read. The rest is not in the table.".to_owned(),
        );
    }
    notices
}

fn not_kept(contents: XlsxContents) -> Vec<String> {
    let mut list = vec!["Colours, fonts and column widths are not kept.".to_owned()];
    let parts = [
        (contents.macros, "Macros are not run and are not kept."),
        (contents.charts, "Charts are not kept."),
        (contents.pictures, "Pictures are not kept."),
        (contents.comments, "Comments are not kept."),
        (
            contents.pivot_tables,
            "Pivot tables are not kept, only the numbers they show.",
        ),
    ];
    list.extend(
        parts
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, text)| (*text).to_owned()),
    );
    list
}

fn read_csv_table(project: &Project, file: &FileId) -> AppResult<Opened> {
    let mut handle = project.open_file(file)?;
    let mut sample = vec![0u8; SNIFF_BYTES];
    let read = handle.read(&mut sample)?;
    let delimiter = sniff_delimiter(&sample[..read]);
    handle.seek(SeekFrom::Start(0))?;
    let limits = CsvLimits {
        max_total_bytes: TABLE_LIMIT_BYTES,
        ..CsvLimits::default()
    };
    let (table, report) =
        read_csv(BufReader::new(handle), delimiter, &limits).map_err(|e| csv_failure(&e))?;
    Ok(Opened {
        table,
        format: Format::Csv,
        sheets: Vec::new(),
        sheet: None,
        not_kept: Vec::new(),
        notices: csv_notices(&report),
    })
}

fn read_xlsx_table(project: &Project, file: &FileId, sheet: Option<&str>) -> AppResult<Opened> {
    let handle = project.open_file(file)?;
    let limits = XlsxLimits {
        max_total_bytes: TABLE_LIMIT_BYTES,
        max_table_cells: XLSX_SPAN_CELLS,
        max_shared_strings_bytes: XLSX_STRINGS_BYTES,
        max_unpacked_bytes: XLSX_UNPACKED_BYTES,
        ..XlsxLimits::default()
    };
    let mut book = XlsxBook::open(BufReader::new(handle), limits).map_err(|e| xlsx_failure(&e))?;
    let sheets = book.sheet_names();
    let chosen = match sheet {
        Some(name) => name.to_owned(),
        None => sheets
            .first()
            .cloned()
            .ok_or_else(|| xlsx_failure(&XlsxError::Empty))?,
    };
    let table = book.read_table(&chosen).map_err(|e| xlsx_failure(&e))?;
    Ok(Opened {
        table,
        format: Format::Xlsx,
        sheets,
        sheet: Some(chosen),
        not_kept: not_kept(book.contents()),
        notices: Vec::new(),
    })
}

/// Reads the file as a table. `sheet` only means something for a workbook.
pub(crate) fn open_table(
    project: &Project,
    file: &FileId,
    name: &str,
    sheet: Option<&str>,
) -> AppResult<Opened> {
    match format_of(name) {
        Format::Csv => read_csv_table(project, file),
        Format::Xlsx => read_xlsx_table(project, file, sheet),
    }
}

/// The bytes of a workbook with one sheet holding the table. Numbers and dates are typed only when
/// writing them back gives the same text, so codes with leading zeros and text such as `=1+1` stay text.
pub(crate) fn xlsx_bytes(table: &Table, sheet: Option<&str>) -> AppResult<Vec<u8>> {
    let book = WriteBook {
        sheets: vec![sheet_from_table(sheet.unwrap_or(DEFAULT_SHEET), table)],
        charts: Vec::new(),
    };
    write_xlsx(&book).map_err(|e| {
        AppError::new(
            "cannot-save",
            format!("The Excel file could not be saved: {e}. Save it as a CSV file instead."),
        )
    })
}

/// Writes a new file with extension `ext` beside the original, which `save_beside` cannot do because it
/// keeps the original's extension. The original is never opened for writing and no file is replaced.
pub(crate) fn save_copy_beside(
    project: &Project,
    root: &Path,
    original: &FileId,
    ext: &str,
    write: &dyn Fn(&mut std::fs::File) -> io::Result<()>,
) -> AppResult<SavedFile> {
    let original_path = project.file_path(original)?;
    let dir = original_path.parent().ok_or_else(AppError::internal)?;
    // The new file is registered by its bare name, so it must sit at the top of the project.
    if !same_folder(dir, root) {
        return Err(AppError::new(
            "cannot-save-here",
            "A cleaned copy of this file can only be saved when the file is at the top of the project folder.",
        ));
    }
    let name = project.display_name(original)?;
    let stem = Path::new(&name)
        .file_stem()
        .map_or_else(|| name.clone(), |s| s.to_string_lossy().into_owned());
    for n in 1..=MAX_NAME_TRIES {
        let tag = if n == 1 {
            SAVE_LABEL.to_owned()
        } else {
            format!("{SAVE_LABEL} {n}")
        };
        let new_name = format!("{stem} ({tag}).{ext}");
        let candidate: PathBuf = dir.join(&new_name);
        if std::fs::symlink_metadata(&candidate).is_ok() {
            continue;
        }
        match kh_store::atomic::write_new_with(&candidate, |file| write(file)) {
            Ok(()) => {
                let id = project.register_file(&new_name)?;
                let name = project.display_name(&id)?;
                return Ok(SavedFile { id, name });
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(AppError::new(
        "too-many-copies",
        "Too many saved copies share that name. Move some away and try again.",
    ))
}

fn same_folder(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}
