//! The Docs commands. Each is a thin wrapper over a function in `kh_service::docs`.

use std::sync::Arc;

use kh_service::docs::{
    self, Block, DocChange, DocRow, DocSaved, DocSessionView, Document, ExportReport, FindMatch,
    FindOptions, ImportReport, PictureData, PictureRow, ReplaceResult, TableFileRow,
    TableInsertBlock, TableSourceInfo, TemplateKind,
};

use kh_service::{AppError, AppResult, Shell};
use kh_store::{FileId, ProjectId, SavedFile};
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
pub async fn docs_list(shell: Shared<'_>, project_id: ProjectId) -> AppResult<Vec<DocRow>> {
    blocking(&shell, move |s| docs::docs_list(s, &project_id)).await
}

#[tauri::command]
pub async fn docs_create(
    shell: Shared<'_>,
    project_id: ProjectId,
    name: String,
    template: Option<TemplateKind>,
) -> AppResult<SavedFile> {
    let kind = template.unwrap_or_default();
    blocking(&shell, move |s| {
        docs::docs_create_with_template(s, &project_id, &name, kind)
    })
    .await
}

#[tauri::command]
pub async fn docs_open(
    shell: Shared<'_>,
    project_id: ProjectId,
    file_id: FileId,
) -> AppResult<DocSessionView> {
    blocking(&shell, move |s| docs::docs_open(s, &project_id, &file_id)).await
}

#[tauri::command]
pub async fn docs_close(shell: Shared<'_>, session_id: String) -> AppResult<()> {
    blocking(&shell, move |s| docs::docs_close(s, &session_id)).await
}

#[tauri::command]
pub async fn docs_set(
    shell: Shared<'_>,
    session_id: String,
    document: Document,
) -> AppResult<DocChange> {
    blocking(&shell, move |s| docs::docs_set(s, &session_id, document)).await
}

#[tauri::command]
pub async fn docs_checkpoint(shell: Shared<'_>, session_id: String) -> AppResult<()> {
    blocking(&shell, move |s| docs::docs_checkpoint(s, &session_id)).await
}

#[tauri::command]
pub async fn docs_undo(shell: Shared<'_>, session_id: String) -> AppResult<DocChange> {
    blocking(&shell, move |s| docs::docs_undo(s, &session_id)).await
}

#[tauri::command]
pub async fn docs_redo(shell: Shared<'_>, session_id: String) -> AppResult<DocChange> {
    blocking(&shell, move |s| docs::docs_redo(s, &session_id)).await
}

#[tauri::command]
pub async fn docs_discard_changes(shell: Shared<'_>, session_id: String) -> AppResult<DocChange> {
    blocking(&shell, move |s| docs::docs_discard_changes(s, &session_id)).await
}

#[tauri::command]
pub async fn docs_save(shell: Shared<'_>, session_id: String) -> AppResult<DocSaved> {
    blocking(&shell, move |s| docs::docs_save(s, &session_id)).await
}

#[tauri::command]
pub async fn docs_find(
    shell: Shared<'_>,
    session_id: String,
    query: String,
    options: FindOptions,
) -> AppResult<Vec<FindMatch>> {
    blocking(&shell, move |s| {
        docs::docs_find(s, &session_id, &query, options)
    })
    .await
}

#[tauri::command]
pub async fn docs_replace_all(
    shell: Shared<'_>,
    session_id: String,
    query: String,
    with: String,
    options: FindOptions,
) -> AppResult<ReplaceResult> {
    blocking(&shell, move |s| {
        docs::docs_replace_all(s, &session_id, &query, &with, options)
    })
    .await
}

#[tauri::command]
pub async fn docs_replace_one(
    shell: Shared<'_>,
    session_id: String,
    query: String,
    with: String,
    options: FindOptions,
    ordinal: usize,
) -> AppResult<ReplaceResult> {
    blocking(&shell, move |s| {
        docs::docs_replace_one(s, &session_id, &query, &with, options, ordinal)
    })
    .await
}

#[tauri::command]
pub async fn docs_picture_files(
    shell: Shared<'_>,
    project_id: ProjectId,
) -> AppResult<Vec<PictureRow>> {
    blocking(&shell, move |s| docs::docs_picture_files(s, &project_id)).await
}

#[tauri::command]
pub async fn docs_picture(
    shell: Shared<'_>,
    session_id: String,
    file_id: FileId,
    alt: String,
) -> AppResult<Block> {
    blocking(&shell, move |s| {
        docs::docs_picture(s, &session_id, &file_id, &alt)
    })
    .await
}

#[tauri::command]
pub async fn docs_picture_data(
    shell: Shared<'_>,
    session_id: String,
    name: String,
) -> AppResult<PictureData> {
    blocking(&shell, move |s| {
        docs::docs_picture_data(s, &session_id, &name)
    })
    .await
}

#[tauri::command]
pub async fn docs_import_word(
    shell: Shared<'_>,
    project_id: ProjectId,
    file_id: FileId,
) -> AppResult<ImportReport> {
    blocking(&shell, move |s| {
        docs::docs_import_word(s, &project_id, &file_id)
    })
    .await
}

#[tauri::command]
pub async fn docs_table_files(
    shell: Shared<'_>,
    project_id: ProjectId,
) -> AppResult<Vec<TableFileRow>> {
    blocking(&shell, move |s| docs::docs_table_files(s, &project_id)).await
}

#[tauri::command]
pub async fn docs_table_info(
    shell: Shared<'_>,
    project_id: ProjectId,
    file_id: FileId,
    sheet: Option<String>,
) -> AppResult<TableSourceInfo> {
    blocking(&shell, move |s| {
        docs::docs_table_info(s, &project_id, &file_id, sheet.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn docs_table_from_file(
    shell: Shared<'_>,
    session_id: String,
    file_id: FileId,
    sheet: Option<String>,
    columns: Vec<usize>,
) -> AppResult<TableInsertBlock> {
    blocking(&shell, move |s| {
        docs::docs_table_from_file(s, &session_id, &file_id, sheet.as_deref(), &columns)
    })
    .await
}

#[tauri::command]
pub async fn docs_export_word(shell: Shared<'_>, session_id: String) -> AppResult<ExportReport> {
    blocking(&shell, move |s| docs::docs_export_word(s, &session_id)).await
}
