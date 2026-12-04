//! The Sheets commands. Each is a thin wrapper over a function in `kh_service::sheets`.

use std::sync::Arc;

use kh_service::sheets::{
    self, Axis, Block, FillDirection, FindOptions, NumberFormat, Range, SheetChartData,
    SheetChartKind, SheetFile, SheetsReplaced, SheetsSaved, SheetsSession, SheetsState, WindowView,
};
use kh_service::{AppError, AppResult, Shell};
use kh_store::{FileId, ProjectId};
use tauri::State;

type Shared<'a> = State<'a, Arc<Shell>>;

async fn blocking<T, F>(shell: &Shared<'_>, work: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce(&Shell) -> AppResult<T> + Send + 'static,
{
    let shell = Arc::clone(shell.inner());
    tauri::async_runtime::spawn_blocking(move || work(&shell))
        .await
        .map_err(|_| AppError::internal())?
}

#[tauri::command]
pub async fn sheets_files(shell: Shared<'_>, project_id: ProjectId) -> AppResult<Vec<SheetFile>> {
    blocking(&shell, move |s| sheets::sheets_files(s, &project_id)).await
}

#[tauri::command]
pub async fn sheets_open(
    shell: Shared<'_>,
    project_id: ProjectId,
    file_id: FileId,
) -> AppResult<SheetsSession> {
    blocking(&shell, move |s| {
        sheets::sheets_open(s, &project_id, &file_id)
    })
    .await
}

#[tauri::command]
pub async fn sheets_close(shell: Shared<'_>, session_id: String) -> AppResult<()> {
    blocking(&shell, move |s| sheets::sheets_close(s, &session_id)).await
}

#[tauri::command]
pub async fn sheets_discard_changes(
    shell: Shared<'_>,
    session_id: String,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_discard_changes(s, &session_id)
    })
    .await
}

#[tauri::command]
pub async fn sheets_state(shell: Shared<'_>, session_id: String) -> AppResult<SheetsState> {
    blocking(&shell, move |s| sheets::sheets_state(s, &session_id)).await
}

#[tauri::command]
pub async fn sheets_window(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    row0: u32,
    col0: u32,
    rows: u32,
    cols: u32,
) -> AppResult<WindowView> {
    blocking(&shell, move |s| {
        sheets::sheets_window(s, &session_id, sheet, row0, col0, rows, cols)
    })
    .await
}

#[tauri::command]
pub async fn sheets_set_cell(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    col: u32,
    row: u32,
    input: String,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_set_cell(s, &session_id, sheet, col, row, &input)
    })
    .await
}

#[tauri::command]
pub async fn sheets_copy(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    range: Range,
) -> AppResult<Block> {
    blocking(&shell, move |s| {
        sheets::sheets_copy(s, &session_id, sheet, range)
    })
    .await
}

#[tauri::command]
pub async fn sheets_paste(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    col: u32,
    row: u32,
    block: Block,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_paste(s, &session_id, sheet, col, row, block)
    })
    .await
}

#[tauri::command]
pub async fn sheets_paste_text(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    col: u32,
    row: u32,
    rows: Vec<Vec<String>>,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_paste_text(s, &session_id, sheet, col, row, rows)
    })
    .await
}

#[tauri::command]
pub async fn sheets_clear(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    range: Range,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_clear(s, &session_id, sheet, range)
    })
    .await
}

#[tauri::command]
pub async fn sheets_fill(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    range: Range,
    direction: FillDirection,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_fill(s, &session_id, sheet, range, direction)
    })
    .await
}

#[tauri::command]
pub async fn sheets_replace(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    range: Option<Range>,
    find: String,
    with: String,
    options: FindOptions,
) -> AppResult<SheetsReplaced> {
    blocking(&shell, move |s| {
        sheets::sheets_replace(s, &session_id, sheet, range, &find, &with, options)
    })
    .await
}

#[tauri::command]
pub async fn sheets_sort(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    range: Range,
    by: u32,
    descending: bool,
    header: bool,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_sort(s, &session_id, sheet, range, by, descending, header)
    })
    .await
}

#[tauri::command]
pub async fn sheets_sort_by(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    range: Range,
    keys: Vec<sheets::SortKey>,
    header: bool,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_sort_by(s, &session_id, sheet, range, keys, header)
    })
    .await
}

#[tauri::command]
pub async fn sheets_filter_view(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    query: sheets::FilterQuery,
) -> AppResult<sheets::FilterPage> {
    blocking(&shell, move |s| {
        sheets::sheets_filter_view(s, &session_id, sheet, query)
    })
    .await
}

#[tauri::command]
pub async fn sheets_insert(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    axis: Axis,
    at: u32,
    count: u32,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_insert(s, &session_id, sheet, axis, at, count)
    })
    .await
}

#[tauri::command]
pub async fn sheets_delete(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    axis: Axis,
    at: u32,
    count: u32,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_delete(s, &session_id, sheet, axis, at, count)
    })
    .await
}

#[tauri::command]
pub async fn sheets_add_sheet(
    shell: Shared<'_>,
    session_id: String,
    name: String,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_add_sheet(s, &session_id, &name)
    })
    .await
}

#[tauri::command]
pub async fn sheets_rename_sheet(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    name: String,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_rename_sheet(s, &session_id, sheet, &name)
    })
    .await
}

#[tauri::command]
pub async fn sheets_delete_sheet(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_delete_sheet(s, &session_id, sheet)
    })
    .await
}

#[tauri::command]
pub async fn sheets_move_sheet(
    shell: Shared<'_>,
    session_id: String,
    from: usize,
    to: usize,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_move_sheet(s, &session_id, from, to)
    })
    .await
}

#[tauri::command]
pub async fn sheets_set_format(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    range: Range,
    format: NumberFormat,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_set_format(s, &session_id, sheet, range, format)
    })
    .await
}

#[tauri::command]
pub async fn sheets_set_width(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    col: u32,
    width: f32,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_set_width(s, &session_id, sheet, col, width)
    })
    .await
}

#[tauri::command]
pub async fn sheets_set_frozen(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    rows: u32,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_set_frozen(s, &session_id, sheet, rows)
    })
    .await
}

#[tauri::command]
pub async fn sheets_charts(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
) -> AppResult<Vec<SheetChartData>> {
    blocking(&shell, move |s| {
        sheets::sheets_charts(s, &session_id, sheet)
    })
    .await
}

#[tauri::command]
pub async fn sheets_add_chart(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    kind: SheetChartKind,
    range: Range,
    header: bool,
    title: String,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_add_chart(s, &session_id, sheet, kind, range, header, &title)
    })
    .await
}

#[tauri::command]
pub async fn sheets_remove_chart(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
    chart_id: u64,
) -> AppResult<SheetsState> {
    blocking(&shell, move |s| {
        sheets::sheets_remove_chart(s, &session_id, sheet, chart_id)
    })
    .await
}

#[tauri::command]
pub async fn sheets_undo(shell: Shared<'_>, session_id: String) -> AppResult<SheetsState> {
    blocking(&shell, move |s| sheets::sheets_undo(s, &session_id)).await
}

#[tauri::command]
pub async fn sheets_redo(shell: Shared<'_>, session_id: String) -> AppResult<SheetsState> {
    blocking(&shell, move |s| sheets::sheets_redo(s, &session_id)).await
}

#[tauri::command]
pub async fn sheets_save_xlsx(shell: Shared<'_>, session_id: String) -> AppResult<SheetsSaved> {
    blocking(&shell, move |s| sheets::sheets_save_xlsx(s, &session_id)).await
}

#[tauri::command]
pub async fn sheets_save_csv(
    shell: Shared<'_>,
    session_id: String,
    sheet: usize,
) -> AppResult<SheetsSaved> {
    blocking(&shell, move |s| {
        sheets::sheets_save_csv(s, &session_id, sheet)
    })
    .await
}
