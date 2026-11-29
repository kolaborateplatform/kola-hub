//! Reading the source table of a dashboard under limits, and the link from a saved dashboard file to
//! the table it was made from. The link lives in the project's work folder beside the file, never inside
//! the `.khdash` file, and only ever holds ids.

use std::fs;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use kh_core::Table;
use kh_formats::{CsvError, CsvLimits, XlsxBook, XlsxError, XlsxLimits, read_csv, sniff_delimiter};
use kh_store::names::WORK_DIR;
use kh_store::work_file::{read_here, write_here};
use kh_store::{FileId, Project};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// Most bytes of cell text, and of a CSV file, one dashboard table may take. The same as Clean's table
/// limit, so a file Clean can open is a file Dashboards can open.
pub(super) const TABLE_LIMIT_BYTES: usize = 192 << 20;
/// Largest Excel file Dashboards opens.
const MAX_XLSX_FILE_BYTES: u64 = 50 << 20;
/// Most cells an Excel sheet may span, counting empty ones between filled cells.
const XLSX_SPAN_CELLS: u64 = 8_000_000;
const SNIFF_BYTES: usize = 8192;
const LINK_DIR: &str = "dashboard-sources";
const LINK_VERSION: u32 = 1;
const MAX_LINK_BYTES: u64 = 64 * 1024;
/// Bytes of a sheet name kept in a link. Longer names cannot exist in an Excel file.
const MAX_SHEET_BYTES: usize = 256;

pub(super) fn too_big() -> AppError {
    AppError::new(
        "too-big-for-dashboards",
        "This table is too big for Dashboards. Open it in Clean, keep the columns you need, and use the smaller copy.",
    )
}

fn xlsx_limits() -> XlsxLimits {
    XlsxLimits {
        max_file_bytes: MAX_XLSX_FILE_BYTES,
        max_unpacked_bytes: 2 * TABLE_LIMIT_BYTES as u64,
        max_shared_strings_bytes: TABLE_LIMIT_BYTES as u64,
        max_total_bytes: TABLE_LIMIT_BYTES,
        max_table_cells: XLSX_SPAN_CELLS,
        ..XlsxLimits::default()
    }
}

pub(super) fn xlsx_failure(error: &XlsxError) -> AppError {
    match error {
        XlsxError::TooLarge(_) => too_big(),
        XlsxError::Io(_) => AppError::new("cannot-open", "The file could not be read."),
        other => AppError::new(
            "cannot-open",
            format!("This file cannot be opened as a table: {other}."),
        ),
    }
}

fn csv_failure(error: &CsvError) -> AppError {
    match error {
        CsvError::TooMuchData { .. } => too_big(),
        CsvError::Io(_) => AppError::new("cannot-open", "The file could not be read."),
        other => AppError::new(
            "cannot-open",
            format!("This file cannot be opened as a table: {other}."),
        ),
    }
}

/// The sheet names of an Excel file, read under the same limits as the table.
pub(super) fn sheet_names(project: &Project, file: &FileId) -> AppResult<Vec<String>> {
    let handle = project.open_file(file)?;
    if handle.metadata()?.len() > MAX_XLSX_FILE_BYTES {
        return Err(too_big());
    }
    let book =
        XlsxBook::open(BufReader::new(handle), xlsx_limits()).map_err(|e| xlsx_failure(&e))?;
    Ok(book.sheet_names())
}

pub(super) fn read_csv_table(project: &Project, file: &FileId) -> AppResult<Table> {
    let mut handle = project.open_file(file)?;
    if handle.metadata()?.len() > TABLE_LIMIT_BYTES as u64 {
        return Err(too_big());
    }
    let mut sample = vec![0u8; SNIFF_BYTES];
    let read = handle.read(&mut sample)?;
    let delimiter = sniff_delimiter(&sample[..read]);
    handle.seek(SeekFrom::Start(0))?;
    let limits = CsvLimits {
        max_total_bytes: TABLE_LIMIT_BYTES,
        ..CsvLimits::default()
    };
    let (table, _report) =
        read_csv(BufReader::new(handle), delimiter, &limits).map_err(|e| csv_failure(&e))?;
    Ok(table)
}

pub(super) fn read_xlsx_table(
    project: &Project,
    file: &FileId,
    sheet: Option<&str>,
) -> AppResult<(Table, String)> {
    let handle = project.open_file(file)?;
    if handle.metadata()?.len() > MAX_XLSX_FILE_BYTES {
        return Err(too_big());
    }
    let mut book =
        XlsxBook::open(BufReader::new(handle), xlsx_limits()).map_err(|e| xlsx_failure(&e))?;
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

/// What a saved dashboard file was made from.
#[derive(Serialize, Deserialize)]
struct Link {
    version: u32,
    source: FileId,
    sheet: Option<String>,
}

/// A table and sheet a saved dashboard remembers.
pub(super) struct Linked {
    pub source: FileId,
    pub sheet: Option<String>,
}

fn link_path(root: &Path, dashboard: &FileId) -> AppResult<PathBuf> {
    let id = dashboard.as_str();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::not_found());
    }
    Ok(root
        .join(WORK_DIR)
        .join(LINK_DIR)
        .join(format!("{id}.json")))
}

fn real_dir(root: &Path) -> AppResult<()> {
    let dir = root.join(WORK_DIR).join(LINK_DIR);
    match fs::create_dir(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    // A link in this place could send the file outside the project.
    if !fs::symlink_metadata(&dir)?.is_dir() {
        return Err(AppError::internal());
    }
    Ok(())
}

/// Remembers the table and sheet a saved dashboard file was made from.
pub(super) fn write_link(
    root: &Path,
    dashboard: &FileId,
    source: &FileId,
    sheet: Option<&str>,
) -> AppResult<()> {
    real_dir(root)?;
    let link = Link {
        version: LINK_VERSION,
        source: source.clone(),
        sheet: sheet.map(str::to_owned),
    };
    let bytes = serde_json::to_vec(&link).map_err(|_| AppError::internal())?;
    write_here(&link_path(root, dashboard)?, &bytes)?;
    Ok(())
}

/// The table a saved dashboard file remembers, if the note is there and makes sense.
pub(super) fn read_link(root: &Path, dashboard: &FileId) -> Option<Linked> {
    let path = link_path(root, dashboard).ok()?;
    let bytes = read_here(&path, MAX_LINK_BYTES).ok()?;
    let link: Link = serde_json::from_slice(&bytes).ok()?;
    let fits = link.version == LINK_VERSION
        && link
            .sheet
            .as_ref()
            .is_none_or(|s| s.len() <= MAX_SHEET_BYTES);
    fits.then_some(Linked {
        source: link.source,
        sheet: link.sheet,
    })
}
