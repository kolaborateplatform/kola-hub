//! Tauri commands for first-job actions: new project, example project, file import, open folder.

use std::path::PathBuf;
use std::sync::Arc;

use kh_service::projects::{FileRow, ProjectView};
use kh_service::{AppError, AppResult, Shell, first_job};
use kh_store::ProjectId;
use tauri::{AppHandle, Manager, State};

use crate::dialogs::{self, Pick};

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

fn documents_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path().document_dir().map_err(|_| {
        AppError::new(
            "unusable-location",
            "Kola Hub could not find your Documents folder. Use Open a folder I already have instead.",
        )
    })
}

#[tauri::command]
pub async fn project_create(
    app: AppHandle,
    shell: Shared<'_>,
    name: String,
) -> AppResult<ProjectView> {
    let documents = documents_dir(&app)?;
    blocking(&shell, move |s| {
        first_job::project_create(s, &documents, &name)
    })
    .await
}

#[tauri::command]
pub async fn project_open_example(app: AppHandle, shell: Shared<'_>) -> AppResult<ProjectView> {
    let documents = documents_dir(&app)?;
    blocking(&shell, move |s| {
        first_job::project_open_example(s, &documents)
    })
    .await
}

#[tauri::command]
pub async fn file_import(
    app: AppHandle,
    shell: Shared<'_>,
    project_id: ProjectId,
) -> AppResult<Option<FileRow>> {
    let Some(source) = dialogs::pick(&app, Pick::FileToImport).await? else {
        return Ok(None);
    };
    blocking(&shell, move |s| {
        first_job::file_import(s, &project_id, &source)
    })
    .await
    .map(Some)
}

#[tauri::command]
pub async fn project_open_in_file_manager(
    shell: Shared<'_>,
    project_id: ProjectId,
) -> AppResult<()> {
    blocking(&shell, move |s| {
        first_job::project_open_in_file_manager(s, &project_id)
    })
    .await
}
