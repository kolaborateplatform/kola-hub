//! The Slides commands. Each is a thin wrapper over a plain function in `kh_service::slides`.

use std::sync::Arc;

use kh_slides::Command;
use kh_store::{FileId, ProjectId, SavedFile};
use tauri::State;

use kh_service::docs::PictureData;
use kh_service::slides::{
    self, DeckOpened, DeckRow, DeckState, ExportView, PictureRow, PptxImportView,
};
use kh_service::{AppError, AppResult, Shell};

type Shared<'a> = State<'a, Arc<Shell>>;

/// Runs `work` on a worker thread so the window keeps responding.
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
pub async fn slides_list(shell: Shared<'_>, project_id: ProjectId) -> AppResult<Vec<DeckRow>> {
    blocking(&shell, move |s| slides::slides_list(s, &project_id)).await
}

#[tauri::command]
pub async fn slides_list_powerpoint(
    shell: Shared<'_>,
    project_id: ProjectId,
) -> AppResult<Vec<DeckRow>> {
    blocking(&shell, move |s| {
        slides::slides_list_powerpoint(s, &project_id)
    })
    .await
}

#[tauri::command]
pub async fn slides_import_pptx(
    shell: Shared<'_>,
    project_id: ProjectId,
    file_id: FileId,
) -> AppResult<PptxImportView> {
    blocking(&shell, move |s| {
        slides::slides_import_pptx(s, &project_id, &file_id)
    })
    .await
}

#[tauri::command]
pub async fn slides_list_pictures(
    shell: Shared<'_>,
    project_id: ProjectId,
) -> AppResult<Vec<PictureRow>> {
    blocking(&shell, move |s| {
        slides::slides_list_pictures(s, &project_id)
    })
    .await
}

#[tauri::command]
pub async fn slides_create(
    shell: Shared<'_>,
    project_id: ProjectId,
    title: String,
) -> AppResult<SavedFile> {
    blocking(&shell, move |s| {
        slides::slides_create(s, &project_id, &title)
    })
    .await
}

#[tauri::command]
pub async fn slides_open(
    shell: Shared<'_>,
    project_id: ProjectId,
    file_id: FileId,
) -> AppResult<DeckOpened> {
    blocking(&shell, move |s| {
        slides::slides_open(s, &project_id, &file_id)
    })
    .await
}

#[tauri::command]
pub async fn slides_close(shell: Shared<'_>, session_id: String) -> AppResult<()> {
    blocking(&shell, move |s| slides::slides_close(s, &session_id)).await
}

#[tauri::command]
pub async fn slides_state(shell: Shared<'_>, session_id: String) -> AppResult<DeckState> {
    blocking(&shell, move |s| slides::slides_state(s, &session_id)).await
}

#[tauri::command]
pub async fn slides_apply(
    shell: Shared<'_>,
    session_id: String,
    command: Command,
) -> AppResult<DeckState> {
    blocking(&shell, move |s| {
        slides::slides_apply(s, &session_id, command)
    })
    .await
}

#[tauri::command]
pub async fn slides_undo(shell: Shared<'_>, session_id: String) -> AppResult<DeckState> {
    blocking(&shell, move |s| slides::slides_undo(s, &session_id)).await
}

#[tauri::command]
pub async fn slides_redo(shell: Shared<'_>, session_id: String) -> AppResult<DeckState> {
    blocking(&shell, move |s| slides::slides_redo(s, &session_id)).await
}

#[tauri::command]
pub async fn slides_add_picture(
    shell: Shared<'_>,
    session_id: String,
    index: usize,
    file_id: FileId,
    alt: String,
) -> AppResult<DeckState> {
    blocking(&shell, move |s| {
        slides::slides_add_picture(s, &session_id, index, &file_id, &alt)
    })
    .await
}

#[tauri::command]
pub async fn slides_picture_data(
    shell: Shared<'_>,
    session_id: String,
    picture_id: FileId,
) -> AppResult<PictureData> {
    blocking(&shell, move |s| {
        slides::slides_picture_data(s, &session_id, &picture_id)
    })
    .await
}

#[tauri::command]
pub async fn slides_dashboard_charts(
    shell: Shared<'_>,
    project_id: ProjectId,
    file_id: FileId,
) -> AppResult<Vec<slides::ChartChoice>> {
    blocking(&shell, move |s| {
        slides::slides_dashboard_charts(s, &project_id, &file_id)
    })
    .await
}

#[tauri::command]
pub async fn slides_add_chart(
    shell: Shared<'_>,
    session_id: String,
    project_id: ProjectId,
    file_id: FileId,
    chart: usize,
    after: usize,
) -> AppResult<slides::ChartAdded> {
    blocking(&shell, move |s| {
        slides::slides_add_chart(s, &session_id, &project_id, &file_id, chart, after)
    })
    .await
}

#[tauri::command]
pub async fn slides_save(shell: Shared<'_>, session_id: String) -> AppResult<SavedFile> {
    blocking(&shell, move |s| slides::slides_save(s, &session_id)).await
}

#[tauri::command]
pub async fn slides_export(shell: Shared<'_>, session_id: String) -> AppResult<ExportView> {
    blocking(&shell, move |s| slides::slides_export(s, &session_id)).await
}
