//! The Posters commands. Each is a thin wrapper over a plain function in `kh_service::design`.

use std::sync::Arc;

use kh_design::{Command, Template};
use kh_store::{FileId, ProjectId, SavedFile};
use tauri::State;

use kh_service::design::{self, DesignOpened, DesignRow, DesignState, DesignTable, PictureRow};
use kh_service::docs::PictureData;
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
pub async fn design_list(shell: Shared<'_>, project_id: ProjectId) -> AppResult<Vec<DesignRow>> {
    blocking(&shell, move |s| design::design_list(s, &project_id)).await
}

#[tauri::command]
pub async fn design_list_pictures(
    shell: Shared<'_>,
    project_id: ProjectId,
) -> AppResult<Vec<PictureRow>> {
    blocking(&shell, move |s| {
        design::design_list_pictures(s, &project_id)
    })
    .await
}

#[tauri::command]
pub async fn design_list_drawings(
    shell: Shared<'_>,
    project_id: ProjectId,
) -> AppResult<Vec<PictureRow>> {
    blocking(&shell, move |s| {
        design::design_list_drawings(s, &project_id)
    })
    .await
}

#[tauri::command]
pub async fn design_create(
    shell: Shared<'_>,
    project_id: ProjectId,
    title: String,
    template: Template,
) -> AppResult<SavedFile> {
    blocking(&shell, move |s| {
        design::design_create(s, &project_id, &title, template)
    })
    .await
}

#[tauri::command]
pub async fn design_open(
    shell: Shared<'_>,
    project_id: ProjectId,
    file_id: FileId,
) -> AppResult<DesignOpened> {
    blocking(&shell, move |s| {
        design::design_open(s, &project_id, &file_id)
    })
    .await
}

#[tauri::command]
pub async fn design_close(shell: Shared<'_>, session_id: String) -> AppResult<()> {
    blocking(&shell, move |s| design::design_close(s, &session_id)).await
}

#[tauri::command]
pub async fn design_state(shell: Shared<'_>, session_id: String) -> AppResult<DesignState> {
    blocking(&shell, move |s| design::design_state(s, &session_id)).await
}

#[tauri::command]
pub async fn design_apply(
    shell: Shared<'_>,
    session_id: String,
    command: Command,
) -> AppResult<DesignState> {
    blocking(&shell, move |s| {
        design::design_apply(s, &session_id, command)
    })
    .await
}

#[tauri::command]
pub async fn design_select_page(
    shell: Shared<'_>,
    session_id: String,
    page: u32,
) -> AppResult<DesignState> {
    blocking(&shell, move |s| {
        design::design_select_page(s, &session_id, page)
    })
    .await
}

#[tauri::command]
pub async fn design_undo(shell: Shared<'_>, session_id: String) -> AppResult<DesignState> {
    blocking(&shell, move |s| design::design_undo(s, &session_id)).await
}

#[tauri::command]
pub async fn design_redo(shell: Shared<'_>, session_id: String) -> AppResult<DesignState> {
    blocking(&shell, move |s| design::design_redo(s, &session_id)).await
}

#[tauri::command]
pub async fn design_add_picture(
    shell: Shared<'_>,
    session_id: String,
    file_id: FileId,
    alt: String,
) -> AppResult<DesignState> {
    blocking(&shell, move |s| {
        design::design_add_picture(s, &session_id, &file_id, &alt)
    })
    .await
}

#[tauri::command]
pub async fn design_add_svg(
    shell: Shared<'_>,
    session_id: String,
    file_id: FileId,
) -> AppResult<design::DesignSvgAdded> {
    blocking(&shell, move |s| {
        design::design_add_svg(s, &session_id, &file_id)
    })
    .await
}

#[tauri::command]
pub async fn design_trace_picture(
    shell: Shared<'_>,
    session_id: String,
    file_id: FileId,
    mode: design::TraceMode,
) -> AppResult<design::DesignSvgAdded> {
    blocking(&shell, move |s| {
        design::design_trace_picture(s, &session_id, &file_id, mode)
    })
    .await
}

#[tauri::command]
pub async fn design_picture_data(
    shell: Shared<'_>,
    session_id: String,
    picture_id: FileId,
) -> AppResult<PictureData> {
    blocking(&shell, move |s| {
        design::design_picture_data(s, &session_id, &picture_id)
    })
    .await
}

#[tauri::command]
pub async fn design_save(shell: Shared<'_>, session_id: String) -> AppResult<SavedFile> {
    blocking(&shell, move |s| design::design_save(s, &session_id)).await
}

#[tauri::command]
pub async fn design_save_picture(
    shell: Shared<'_>,
    session_id: String,
    data_base64: String,
) -> AppResult<SavedFile> {
    blocking(&shell, move |s| {
        design::design_save_picture(s, &session_id, &data_base64)
    })
    .await
}

#[tauri::command]
pub async fn design_save_svg(
    shell: Shared<'_>,
    session_id: String,
    svg: String,
) -> AppResult<SavedFile> {
    blocking(&shell, move |s| {
        design::design_save_svg(s, &session_id, &svg)
    })
    .await
}

#[tauri::command]
pub async fn design_pdf_begin(shell: Shared<'_>, session_id: String, pages: u32) -> AppResult<()> {
    blocking(&shell, move |s| {
        design::design_pdf_begin(s, &session_id, pages)
    })
    .await
}

#[tauri::command]
pub async fn design_pdf_page(
    shell: Shared<'_>,
    session_id: String,
    svg: String,
    width: i32,
    height: i32,
) -> AppResult<usize> {
    blocking(&shell, move |s| {
        design::design_pdf_page(s, &session_id, &svg, width, height)
    })
    .await
}

#[tauri::command]
pub async fn design_pdf_finish(shell: Shared<'_>, session_id: String) -> AppResult<SavedFile> {
    blocking(&shell, move |s| design::design_pdf_finish(s, &session_id)).await
}

#[tauri::command]
pub async fn design_pdf_cancel(shell: Shared<'_>, session_id: String) -> AppResult<()> {
    blocking(&shell, move |s| design::design_pdf_cancel(s, &session_id)).await
}

#[tauri::command]
pub async fn design_table(
    shell: Shared<'_>,
    project_id: ProjectId,
    file_id: FileId,
    sheet: Option<String>,
) -> AppResult<DesignTable> {
    blocking(&shell, move |s| {
        design::design_table(s, &project_id, &file_id, sheet.as_deref())
    })
    .await
}
