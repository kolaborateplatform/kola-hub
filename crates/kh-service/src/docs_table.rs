//! Reading a CSV or Excel file in the project to insert a copy of its cells as a Docs table.
//! Reuses `kh_formats` readers and limits; nothing here keeps a live link to the source file.

use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use kh_core::Table;
use kh_docs::{Block, Document, MAX_MARKDOWN_BYTES, Span};
use kh_formats::{CsvError, CsvLimits, XlsxBook, XlsxError, XlsxLimits, read_csv, sniff_delimiter};
use kh_store::{FileId, Project, ProjectId};
use serde::Serialize;

use crate::docs_files::open_regular;
use crate::error::{AppError, AppResult};
use crate::projects;
use crate::shell::Shell;

/// Most data rows copied into a Docs table from a file.
pub const MAX_TABLE_INSERT_ROWS: usize = 200;
/// Most columns copied into a Docs table from a file.
pub const MAX_TABLE_INSERT_COLUMNS: usize = 12;

/// Same table memory ceiling as Clean and Dashboards.
const TABLE_LIMIT_BYTES: usize = 192 << 20;
const MAX_XLSX_FILE_BYTES: u64 = 50 << 20;
const XLSX_SPAN_CELLS: u64 = 8_000_000;
const SNIFF_BYTES: usize = 8192;

/// Kind of table file Docs can copy a table from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TableFileKind {
    /// A comma or tab separated file.
    Csv,
    /// An Excel `.xlsx` workbook.
    Xlsx,
}

/// One CSV or Excel file at the top of a project.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableFileRow {
    /// Id to read it by.
    pub id: FileId,
    /// The file's name.
    pub name: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// CSV or Excel.
    pub kind: TableFileKind,
}

/// Sheet names, column headers and row count of a CSV or Excel file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableSourceInfo {
    /// CSV or Excel.
    pub kind: TableFileKind,
    /// Sheet names for an Excel file; empty for CSV.
    pub sheets: Vec<String>,
    /// The sheet whose columns and row count are reported; none for CSV.
    pub sheet: Option<String>,
    /// Column headers in order.
    pub columns: Vec<String>,
    /// Data rows in the file or sheet.
    pub row_count: usize,
    /// Most rows Docs will copy into a table.
    pub max_rows: usize,
    /// Most columns Docs will copy into a table.
    pub max_columns: usize,
}

/// A Docs table block copied from a project file, with counts so the screen can explain any cutoff.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableInsertBlock {
    /// The table block to put into the document with `docs_set`.
    pub block: Block,
    /// Total data rows in the source file or sheet.
    pub total_rows: usize,
    /// Data rows copied into the table (at most 200).
    pub kept_rows: usize,
    /// Total columns in the source file or sheet.
    pub total_columns: usize,
    /// Columns copied into the table (at most 12).
    pub kept_columns: usize,
}

fn extension_of(name: &str) -> String {
    Path::new(name)
        .extension()
        .map_or_else(String::new, |e| e.to_string_lossy().to_ascii_lowercase())
}

fn kind_of(name: &str) -> Option<TableFileKind> {
    match extension_of(name).as_str() {
        "csv" => Some(TableFileKind::Csv),
        "xlsx" => Some(TableFileKind::Xlsx),
        _ => None,
    }
}

fn not_a_table_file() -> AppError {
    AppError::new(
        "not-a-table-file",
        "Choose a CSV or Excel (.xlsx) file to add a table from.",
    )
}

fn too_big() -> AppError {
    AppError::new(
        "table-file-too-big",
        "This file is too big to read here. Open it in Clean, keep the columns you need, and use the smaller copy.",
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

fn xlsx_failure(error: &XlsxError) -> AppError {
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

fn read_csv_table(project: &Project, file: &FileId) -> AppResult<Table> {
    let (mut handle, len) = open_regular(project, file)?;
    if len > TABLE_LIMIT_BYTES as u64 {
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
    let (table, _) =
        read_csv(BufReader::new(handle), delimiter, &limits).map_err(|e| csv_failure(&e))?;
    Ok(table)
}

fn read_xlsx_table(
    project: &Project,
    file: &FileId,
    sheet: Option<&str>,
) -> AppResult<(Table, Vec<String>, String)> {
    let (handle, len) = open_regular(project, file)?;
    if len > MAX_XLSX_FILE_BYTES {
        return Err(too_big());
    }
    let mut book =
        XlsxBook::open(BufReader::new(handle), xlsx_limits()).map_err(|e| xlsx_failure(&e))?;
    let sheets = book.sheet_names();
    let chosen = match sheet {
        Some(name) if sheets.iter().any(|s| s == name) => name.to_owned(),
        Some(_) => {
            return Err(AppError::new(
                "sheet-not-found",
                "That sheet is not in this Excel file.",
            ));
        }
        None => sheets
            .first()
            .cloned()
            .ok_or_else(|| AppError::new("cannot-open", "This Excel file has no sheets."))?,
    };
    let table = book.read_table(&chosen).map_err(|e| xlsx_failure(&e))?;
    Ok((table, sheets, chosen))
}

pub(crate) fn load_table(
    project: &Project,
    file: &FileId,
    sheet: Option<&str>,
) -> AppResult<(TableFileKind, Table, Vec<String>, Option<String>)> {
    let name = project.display_name(file)?;
    let kind = kind_of(&name).ok_or_else(not_a_table_file)?;
    match kind {
        TableFileKind::Csv => Ok((kind, read_csv_table(project, file)?, Vec::new(), None)),
        TableFileKind::Xlsx => {
            let (table, sheets, chosen) = read_xlsx_table(project, file, sheet)?;
            Ok((kind, table, sheets, Some(chosen)))
        }
    }
}

/// CSV and Excel files at the top of a project that Docs can copy a table from.
pub fn docs_table_files(shell: &Shell, project: &ProjectId) -> AppResult<Vec<TableFileRow>> {
    Ok(projects::files_list(shell, project)?
        .into_iter()
        .filter_map(|row| {
            let kind = kind_of(&row.name)?;
            Some(TableFileRow {
                id: row.id,
                name: row.name,
                size_bytes: row.size_bytes,
                kind,
            })
        })
        .collect())
}

/// Sheets, column headers and row count of a CSV or Excel file in the project.
pub fn docs_table_info(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
    sheet: Option<&str>,
) -> AppResult<TableSourceInfo> {
    let project = shell.project(project)?;
    let (kind, table, sheets, sheet) = load_table(&project, file, sheet)?;
    Ok(TableSourceInfo {
        kind,
        sheets,
        sheet,
        columns: table.column_names().to_vec(),
        row_count: table.row_count(),
        max_rows: MAX_TABLE_INSERT_ROWS,
        max_columns: MAX_TABLE_INSERT_COLUMNS,
    })
}

fn cell_spans(text: &str) -> Vec<Span> {
    if text.is_empty() {
        Vec::new()
    } else {
        vec![Span::plain(text)]
    }
}

fn chosen_columns(columns: &[usize], total: usize) -> AppResult<Vec<usize>> {
    if total == 0 {
        return Err(AppError::new(
            "empty-table",
            "This file has no columns to add as a table.",
        ));
    }
    if columns.is_empty() {
        return Err(AppError::new(
            "no-columns-chosen",
            "Choose at least one column to add.",
        ));
    }
    if columns.len() > MAX_TABLE_INSERT_COLUMNS {
        return Err(AppError::new(
            "too-many-columns",
            "A Docs table can take at most 12 columns at once. Choose 12 or fewer columns.",
        ));
    }
    let mut kept = Vec::with_capacity(columns.len());
    for &col in columns {
        if col >= total {
            return Err(AppError::new(
                "bad-column",
                "One of the chosen columns is not in this file.",
            ));
        }
        if !kept.contains(&col) {
            kept.push(col);
        }
    }
    Ok(kept)
}

/// Builds a Docs table block copied from a CSV or Excel file in the session's project.
pub(crate) fn table_block(
    project: &Project,
    file: &FileId,
    sheet: Option<&str>,
    columns: &[usize],
) -> AppResult<TableInsertBlock> {
    let (_, table, _, _) = load_table(project, file, sheet)?;
    let total_columns = table.column_count();
    let total_rows = table.row_count();
    let chosen = chosen_columns(columns, total_columns)?;
    let kept_rows = total_rows.min(MAX_TABLE_INSERT_ROWS);
    let names = table.column_names();

    let mut text_bytes = 0usize;
    let mut header = Vec::with_capacity(chosen.len());
    for &col in &chosen {
        let name = names.get(col).map_or("", String::as_str);
        text_bytes = text_bytes.saturating_add(name.len());
        header.push(cell_spans(name));
    }

    let mut rows = Vec::with_capacity(kept_rows);
    for r in 0..kept_rows {
        let mut row = Vec::with_capacity(chosen.len());
        for &col in &chosen {
            let value = table.cell(r, col).unwrap_or("");
            text_bytes = text_bytes.saturating_add(value.len());
            if text_bytes > MAX_MARKDOWN_BYTES {
                return Err(AppError::new(
                    "docs-tooLarge",
                    "This document is too big. Remove some of it and try again.",
                ));
            }
            row.push(cell_spans(value));
        }
        rows.push(row);
    }

    let mut doc = Document {
        blocks: vec![Block::Table { header, rows }],
    };
    doc.normalize();
    let block = doc.blocks.pop().ok_or_else(|| {
        AppError::new("empty-table", "This file has no columns to add as a table.")
    })?;
    Ok(TableInsertBlock {
        block,
        total_rows,
        kept_rows,
        total_columns,
        kept_columns: chosen.len(),
    })
}
