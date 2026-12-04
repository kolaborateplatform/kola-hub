//! Reading a file into a workbook, and writing a workbook as a new Excel or CSV file beside it.

use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use kh_formats::{
    ChartKind, CsvError, CsvLimits, MAX_SERIES, SavedValue, WriteBook, WriteCell, WriteChart,
    WriteFormat, WriteSheet, WriteValue, XlsxBook, XlsxContents, XlsxError, XlsxLimits,
    neutralise_cell, read_csv, sniff_delimiter,
};
use kh_sheets::{
    ExportValue, MAX_FILLED_CELLS, NumberFormat, SheetChart, SheetChartKind, SheetsError, Workbook,
};
use kh_store::{FileId, Project, SavedFile};

use crate::clean::Format;
use crate::error::{AppError, AppResult};

/// Largest CSV file Sheets opens. Bigger files go to Clean.
pub(crate) const MAX_CSV_BYTES: u64 = 40 << 20;
/// Largest Excel file Sheets opens.
pub(crate) const MAX_XLSX_BYTES: u64 = 25 << 20;
/// Most bytes of text one file may hold once read.
const MAX_TEXT_BYTES: usize = 64 << 20;
/// How many times the text limit all parts of an Excel file may unpack to, counting the markup around the text.
const UNPACKED_FACTOR: u64 = 4;
/// Most cells, filled or empty, one sheet may span when written as an Excel file, which writes every
/// cell of the rectangle.
const MAX_WRITE_SPAN: u64 = 3_000_000;
const SNIFF_BYTES: usize = 8192;
const MAX_NAME_TRIES: u32 = 1000;
const MAX_SHEET_NAME_CHARS: usize = 31;
const FORBIDDEN_SHEET_CHARS: &str = "[]:*?/\\";
const TOO_BIG: &str =
    "This spreadsheet is too big for Sheets. Open it in Clean instead, which handles large files.";

pub(crate) fn too_big() -> AppError {
    AppError::new("too-big-for-sheets", TOO_BIG)
}

pub(crate) fn format_of(name: &str) -> Option<Format> {
    let ext = Path::new(name)
        .extension()?
        .to_string_lossy()
        .to_lowercase();
    match ext.as_str() {
        "csv" => Some(Format::Csv),
        "xlsx" => Some(Format::Xlsx),
        _ => None,
    }
}

/// Refuses a file that is too big to read into memory, before reading it.
pub(crate) fn check_size(len: u64, format: Format) -> AppResult<()> {
    let limit = match format {
        Format::Csv => MAX_CSV_BYTES,
        Format::Xlsx => MAX_XLSX_BYTES,
    };
    if len > limit { Err(too_big()) } else { Ok(()) }
}

pub(crate) fn sheets_failure(error: &SheetsError) -> AppError {
    let code = match error {
        SheetsError::TooManyCells => "too-big-for-sheets",
        SheetsError::OutsideGrid => "outside-sheet",
        SheetsError::NoSuchSheet => "no-such-sheet",
        SheetsError::BadSheetName => "bad-sheet-name",
        SheetsError::LastSheet => "last-sheet",
        SheetsError::TooManySheets => "too-many-sheets",
        SheetsError::TextTooLong => "text-too-long",
        SheetsError::BadFormat => "bad-format",
        SheetsError::BadSearch => "bad-search",
        SheetsError::BadSortRange => "bad-sort-range",
        SheetsError::SortChangesFormulas => "sort-changes-formulas",
        SheetsError::BadFilter => "bad-filter",
        SheetsError::BadChart(_) => "bad-chart",
        SheetsError::JournalVersion(_) => "newer-version",
        SheetsError::JournalDamaged(_) => "journal-damaged",
        SheetsError::Load(_) => "cannot-open",
    };
    AppError::new(code, error.to_string())
}

fn csv_failure(error: &CsvError) -> AppError {
    match error {
        CsvError::Io(_) => AppError::new("cannot-open", "The file could not be read."),
        other => AppError::new(
            "cannot-open",
            format!("This file cannot be opened as a table: {other}."),
        ),
    }
}

fn xlsx_failure(error: &XlsxError) -> AppError {
    let (code, message) = match error {
        XlsxError::Locked => (
            "locked",
            "This Excel file is protected or packed in an unusual way. Save an unprotected copy in Excel and open that.",
        ),
        XlsxError::NotXlsx => ("not-xlsx", "This is not an Excel .xlsx file."),
        XlsxError::Damaged => ("damaged", "This Excel file is damaged and cannot be read."),
        XlsxError::TooLarge(_) => ("too-big-for-sheets", TOO_BIG),
        XlsxError::Unsupported(_) => (
            "unsupported",
            "Kola Hub cannot open this kind of Excel file.",
        ),
        XlsxError::Io(_) => ("io", "The file could not be read."),
        _ => ("cannot-open", "This file cannot be opened as a table."),
    };
    AppError::new(code, message)
}

/// A workbook read from a file, and what a person should know about it.
pub(crate) struct Loaded {
    pub book: Workbook,
    pub format: Format,
    pub not_kept: Vec<String>,
    pub notices: Vec<String>,
}

/// A sheet name Excel accepts, made from a file name.
fn sheet_name_from(file_name: &str) -> String {
    let stem = Path::new(file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if FORBIDDEN_SHEET_CHARS.contains(c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .take(MAX_SHEET_NAME_CHARS)
        .collect();
    let trimmed = cleaned.trim().trim_matches('\'').trim();
    if trimmed.is_empty() {
        "Sheet1".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Checks a name a person typed for a new sheet against what Excel will accept when saving.
pub(crate) fn check_sheet_name(name: &str) -> AppResult<()> {
    let name = name.trim();
    let bad = name.is_empty()
        || name.chars().count() > MAX_SHEET_NAME_CHARS
        || name
            .chars()
            .any(|c| FORBIDDEN_SHEET_CHARS.contains(c) || c.is_control())
        || name.starts_with('\'')
        || name.ends_with('\'');
    if bad {
        return Err(AppError::new(
            "bad-sheet-name",
            "Pick a different name for the sheet. Use up to 31 characters, without any of [ ] : * ? / \\",
        ));
    }
    Ok(())
}

fn not_kept(contents: XlsxContents) -> Vec<String> {
    let mut list = Vec::new();
    let parts = [
        (contents.rich_styles, "Colours and fonts are not kept."),
        (
            contents.inexact_formats,
            "Some number formats are shown another way here. Dates appear as year-month-day, and formats Sheets does not have show the plain number.",
        ),
        (
            contents.frozen_columns,
            "Frozen columns are not kept. Frozen rows are.",
        ),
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

fn read_csv_book(project: &Project, file: &FileId, name: &str) -> AppResult<Loaded> {
    let mut handle = project.open_file(file)?;
    let mut sample = vec![0u8; SNIFF_BYTES];
    let read = handle.read(&mut sample)?;
    let delimiter = sniff_delimiter(&sample[..read]);
    handle.seek(SeekFrom::Start(0))?;
    let limits = CsvLimits {
        max_total_bytes: MAX_TEXT_BYTES,
        ..CsvLimits::default()
    };
    let (table, report) =
        read_csv(BufReader::new(handle), delimiter, &limits).map_err(|e| csv_failure(&e))?;
    let book =
        Workbook::from_table(&sheet_name_from(name), &table).map_err(|e| sheets_failure(&e))?;
    let mut notices = Vec::new();
    if report.renamed_headers > 0 {
        notices.push(
            "Some column names were empty or repeated, so they were given new names.".to_owned(),
        );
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
    Ok(Loaded {
        book,
        format: Format::Csv,
        not_kept: Vec::new(),
        notices,
    })
}

fn read_xlsx_book(project: &Project, file: &FileId) -> AppResult<Loaded> {
    let handle = project.open_file(file)?;
    let limits = XlsxLimits {
        max_cells: MAX_FILLED_CELLS,
        max_total_bytes: MAX_TEXT_BYTES,
        // The whole book shares one budget (see `from_xlsx_book`), and the texts the reader loads
        // before any cell is read are held to what a sheet may hold anyway.
        max_shared_strings_bytes: MAX_TEXT_BYTES as u64,
        max_unpacked_bytes: UNPACKED_FACTOR * MAX_TEXT_BYTES as u64,
        ..XlsxLimits::default()
    };
    let mut xlsx = XlsxBook::open(BufReader::new(handle), limits).map_err(|e| xlsx_failure(&e))?;
    let book = Workbook::from_xlsx_book(&mut xlsx).map_err(|e| match e {
        SheetsError::Load(_) => AppError::new("cannot-open", "This Excel file cannot be read."),
        other => sheets_failure(&other),
    })?;
    Ok(Loaded {
        book,
        format: Format::Xlsx,
        not_kept: not_kept(xlsx.contents()),
        notices: Vec::new(),
    })
}

/// Reads the file into a workbook. Files that are too big are refused before they are read.
pub(crate) fn load(project: &Project, file: &FileId, name: &str, len: u64) -> AppResult<Loaded> {
    let format = format_of(name).ok_or_else(|| {
        AppError::new(
            "not-a-table",
            "Sheets opens CSV and Excel (.xlsx) files only.",
        )
    })?;
    check_size(len, format)?;
    match format {
        Format::Csv => read_csv_book(project, file, name),
        Format::Xlsx => read_xlsx_book(project, file),
    }
}

/// Writes `bytes` as a new file beside `original`, named `stem (label).ext`, then `(label 2)`. The
/// original is never opened for writing and no file is replaced.
pub(crate) fn save_new_beside(
    project: &Project,
    root: &Path,
    original: &FileId,
    stem: &str,
    ext: &str,
    bytes: &[u8],
) -> AppResult<SavedFile> {
    let original_path = project.file_path(original)?;
    let dir = original_path.parent().ok_or_else(AppError::internal)?;
    // The new file is registered by its bare name, so it must sit at the top of the project.
    if !same_folder(dir, root) {
        return Err(AppError::new(
            "cannot-save-here",
            "A copy of this file can only be saved when the file is at the top of the project folder.",
        ));
    }
    for n in 1..=MAX_NAME_TRIES {
        let tag = if n == 1 {
            "edited".to_owned()
        } else {
            format!("edited {n}")
        };
        let new_name = format!("{stem} ({tag}).{ext}");
        let candidate: PathBuf = dir.join(&new_name);
        if std::fs::symlink_metadata(&candidate).is_ok() {
            continue;
        }
        let written = kh_store::atomic::write_new_with(&candidate, |file| file.write_all(bytes));
        match written {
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

/// The file's name without its extension, safe to put in a new file name.
pub(crate) fn safe_stem(name: &str) -> String {
    let stem = Path::new(name)
        .file_stem()
        .map_or_else(|| name.to_owned(), |s| s.to_string_lossy().into_owned());
    stem.chars()
        .map(|c| {
            if c.is_control() || "<>\"|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// One sheet as CSV text. Cells that could run as formulas in another program get a quote in front.
pub(crate) fn csv_bytes(rows: &[Vec<String>]) -> Vec<u8> {
    let used_rows = rows
        .iter()
        .rposition(|r| r.iter().any(|c| !c.is_empty()))
        .map_or(0, |i| i + 1);
    let used_cols = rows[..used_rows]
        .iter()
        .map(|r| r.iter().rposition(|c| !c.is_empty()).map_or(0, |i| i + 1))
        .max()
        .unwrap_or(0);
    let mut out = String::new();
    for row in &rows[..used_rows] {
        let cells = &row[..used_cols.min(row.len())];
        if cells.iter().all(String::is_empty) {
            out.push_str("\"\"");
        }
        for (i, cell) in cells.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_field(&mut out, &neutralise_cell(cell));
        }
        out.push_str("\r\n");
    }
    out.into_bytes()
}

fn push_field(out: &mut String, text: &str) {
    if text.contains([',', '"', '\n', '\r']) {
        out.push('"');
        out.push_str(&text.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(text);
    }
}

/// What the Excel writer can say for each of our number formats, and whether it is exact.
fn write_format(format: &NumberFormat) -> (WriteFormat, bool) {
    match format {
        NumberFormat::General => (WriteFormat::General, true),
        NumberFormat::Number {
            decimals,
            thousands,
        } => {
            let exact = *thousands && (*decimals == 0 || *decimals == 2);
            let wf = if *decimals == 0 {
                WriteFormat::Integer
            } else {
                WriteFormat::Decimal
            };
            (wf, exact)
        }
        NumberFormat::Percent { decimals } => (WriteFormat::Percent, *decimals == 1),
        NumberFormat::Currency { code, decimals } => {
            let whole = ["UGX", "KES", "RWF", "TZS", "JPY"].contains(&code.as_str());
            (
                WriteFormat::Currency(code.clone()),
                *decimals == if whole { 0 } else { 2 },
            )
        }
        NumberFormat::Date => (WriteFormat::Date, true),
    }
}

fn saved_value(value: &ExportValue) -> Option<SavedValue> {
    match value {
        ExportValue::Empty => None,
        ExportValue::Number(n) => Some(SavedValue::Number(*n)),
        ExportValue::Text(t) => Some(SavedValue::Text(t.clone())),
        ExportValue::Bool(b) => Some(SavedValue::Bool(*b)),
        ExportValue::Error(e) => Some(SavedValue::Error(e.clone())),
    }
}

fn chart_kind(kind: SheetChartKind) -> ChartKind {
    match kind {
        SheetChartKind::Bar => ChartKind::Bar,
        SheetChartKind::StackedBar => ChartKind::StackedBar,
        SheetChartKind::Line => ChartKind::Line,
        SheetChartKind::Area => ChartKind::Area,
        SheetChartKind::Pie => ChartKind::Pie,
        SheetChartKind::Donut => ChartKind::Donut,
        SheetChartKind::Scatter => ChartKind::Scatter,
    }
}

fn cell_has_number(cell: Option<&WriteCell>) -> bool {
    matches!(
        cell.map(|c| &c.value),
        Some(
            WriteValue::Number(_)
                | WriteValue::Date(_)
                | WriteValue::Formula {
                    saved: Some(SavedValue::Number(_)),
                    ..
                }
        )
    )
}

fn cell_header_text(cell: Option<&WriteCell>) -> Option<String> {
    let text = match cell.map(|c| &c.value) {
        Some(WriteValue::Text(t)) => t.trim().to_owned(),
        Some(WriteValue::Number(n)) => n.to_string(),
        Some(WriteValue::Formula {
            saved: Some(SavedValue::Text(t)),
            ..
        }) => t.trim().to_owned(),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

fn build_write_chart(
    sheet_idx: usize,
    sheet_name: &str,
    grid: &[Vec<WriteCell>],
    chart: &SheetChart,
    notes: &mut Vec<String>,
) -> Option<WriteChart> {
    let r = chart.range.norm();
    let header_row = chart.header.then_some(r.row0 as usize);
    let first_row = if chart.header {
        r.row0 as usize + 1
    } else {
        r.row0 as usize
    };
    if grid.is_empty()
        || first_row >= grid.len()
        || header_row.is_some_and(|h| h >= grid.len())
        || r.col1 <= r.col0
    {
        notes.push(format!(
            "A chart on \"{sheet_name}\" was left out of the Excel file because its cells are empty."
        ));
        return None;
    }
    let last_row = (r.row1 as usize).min(grid.len() - 1);
    if last_row < first_row {
        notes.push(format!(
            "A chart on \"{sheet_name}\" was left out of the Excel file because its cells are empty."
        ));
        return None;
    }
    let label_col = r.col0 as usize;
    let max_series = if matches!(chart.kind, SheetChartKind::Pie | SheetChartKind::Donut) {
        1
    } else {
        MAX_SERIES
    };
    let total_cols = (r.col1 - r.col0) as usize;
    let candidate_cols: Vec<usize> = ((r.col0 + 1)..=r.col1)
        .take(max_series)
        .map(|c| c as usize)
        .collect();
    let series_cols: Vec<usize> = candidate_cols
        .into_iter()
        .filter(|&col| (first_row..=last_row).any(|row| cell_has_number(grid[row].get(col))))
        .collect();
    if series_cols.is_empty() {
        notes.push(format!(
            "A chart on \"{sheet_name}\" was left out of the Excel file because its value columns hold no numbers."
        ));
        return None;
    }
    if chart.kind == SheetChartKind::Scatter
        && !(first_row..=last_row).all(|row| cell_has_number(grid[row].get(label_col)))
    {
        notes.push(format!(
            "A scatter chart on \"{sheet_name}\" was left out of the Excel file because its left column has non-numeric cells."
        ));
        return None;
    }
    if total_cols > max_series {
        notes.push(format!(
            "A chart on \"{sheet_name}\" in the Excel file draws the first {max_series} value columns."
        ));
    }
    let x_title = header_row.and_then(|h| cell_header_text(grid[h].get(label_col)));
    let y_title = if series_cols.len() == 1 {
        header_row.and_then(|h| cell_header_text(grid[h].get(series_cols[0])))
    } else {
        None
    };
    let title = (!chart.title.trim().is_empty()).then(|| chart.title.trim().to_owned());
    Some(WriteChart {
        sheet: sheet_idx,
        kind: chart_kind(chart.kind),
        title,
        x_title,
        y_title,
        label_col,
        series_cols,
        header_row,
        first_row,
        last_row,
    })
}

/// The workbook as the Excel writer wants it, and notes on what could not be kept exactly.
pub(crate) fn write_book(book: &Workbook) -> AppResult<(WriteBook, Vec<String>)> {
    let mut notes: Vec<String> = Vec::new();
    let mut approx_format = false;
    let mut error_as_text = false;
    let mut sheets = Vec::new();
    let mut charts = Vec::new();
    for (sheet_idx, sheet) in book.export().into_iter().enumerate() {
        let rows = sheet
            .cells
            .iter()
            .map(|c| c.row)
            .max()
            .map_or(0, |r| r as usize + 1);
        let cols = sheet
            .cells
            .iter()
            .map(|c| c.col)
            .max()
            .map_or(0, |c| c as usize + 1);
        if (rows as u64) * (cols as u64) > MAX_WRITE_SPAN {
            return Err(AppError::new(
                "too-spread-out",
                format!(
                    "The sheet \"{}\" is spread over too many empty cells to save as an Excel file. Move its cells closer together, or save it as a CSV file.",
                    sheet.name
                ),
            ));
        }
        let mut grid = vec![vec![WriteCell::empty(); cols]; rows];
        for c in &sheet.cells {
            let (format, exact) = write_format(&c.format);
            approx_format |= !exact;
            let value = match (&c.formula, &c.value) {
                (Some(f), v) => WriteValue::Formula {
                    formula: f.clone(),
                    saved: saved_value(v),
                },
                (None, ExportValue::Empty) => WriteValue::Empty,
                (None, ExportValue::Number(n)) if c.format == NumberFormat::Date => {
                    WriteValue::Date(*n)
                }
                (None, ExportValue::Number(n)) => WriteValue::Number(*n),
                (None, ExportValue::Text(t)) => WriteValue::Text(t.clone()),
                (None, ExportValue::Bool(b)) => WriteValue::Bool(*b),
                (None, ExportValue::Error(e)) => {
                    error_as_text = true;
                    WriteValue::Text(e.clone())
                }
            };
            grid[c.row as usize][c.col as usize] = WriteCell { value, format };
        }
        let widths_len = sheet
            .column_widths
            .iter()
            .map(|w| w.col as usize + 1)
            .max()
            .unwrap_or(0);
        let mut widths = vec![None; widths_len];
        for w in &sheet.column_widths {
            widths[w.col as usize] = Some(f64::from(w.width));
        }
        if sheet.frozen_rows > 1 {
            notes.push(format!(
                "Only the first frozen row of \"{}\" is kept in the Excel file.",
                sheet.name
            ));
        }
        for chart in &sheet.charts {
            if let Some(wc) = build_write_chart(sheet_idx, &sheet.name, &grid, chart, &mut notes) {
                charts.push(wc);
            }
        }
        sheets.push(WriteSheet {
            name: sheet.name,
            rows: grid,
            widths,
            freeze_header: sheet.frozen_rows >= 1,
        });
    }
    if approx_format {
        notes.push("Some number formats were saved in the closest Excel style.".to_owned());
    }
    if error_as_text {
        notes.push("Error values in plain cells are saved as text.".to_owned());
    }
    Ok((WriteBook { sheets, charts }, notes))
}
