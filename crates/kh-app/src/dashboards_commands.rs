//! The Dashboards commands. Each is a thin wrapper over a function in `kh_service::dashboards`.

use std::sync::Arc;

use kh_dash::{Dashboard, Evaluation, Problems};
use kh_service::dashboards::{self, DashFiles, DashSession, DashState};
use kh_service::{AppError, AppResult, Shell};
use kh_store::{FileId, ProjectId, SavedFile};
use tauri::State;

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
pub async fn dash_files(shell: Shared<'_>, project_id: ProjectId) -> AppResult<DashFiles> {
    blocking(&shell, move |s| dashboards::dash_files(s, &project_id)).await
}

#[tauri::command]
pub async fn dash_sheets(
    shell: Shared<'_>,
    project_id: ProjectId,
    file_id: FileId,
) -> AppResult<Vec<String>> {
    blocking(&shell, move |s| {
        dashboards::dash_sheets(s, &project_id, &file_id)
    })
    .await
}

#[tauri::command]
pub async fn dash_open_source(
    shell: Shared<'_>,
    project_id: ProjectId,
    file_id: FileId,
    sheet: Option<String>,
) -> AppResult<DashSession> {
    blocking(&shell, move |s| {
        dashboards::dash_open_source(s, &project_id, &file_id, sheet.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn dash_close(shell: Shared<'_>, session_id: String) -> AppResult<()> {
    blocking(&shell, move |s| dashboards::dash_close(s, &session_id)).await
}

#[tauri::command]
pub async fn dash_state(shell: Shared<'_>, session_id: String) -> AppResult<DashState> {
    blocking(&shell, move |s| dashboards::dash_state(s, &session_id)).await
}

#[tauri::command]
pub async fn dash_columns(shell: Shared<'_>, session_id: String) -> AppResult<Problems> {
    blocking(&shell, move |s| dashboards::dash_columns(s, &session_id)).await
}

#[tauri::command]
pub async fn dash_new(shell: Shared<'_>, session_id: String, name: String) -> AppResult<DashState> {
    blocking(&shell, move |s| dashboards::dash_new(s, &session_id, &name)).await
}

#[tauri::command]
pub async fn dash_load(
    shell: Shared<'_>,
    session_id: String,
    file_id: FileId,
) -> AppResult<DashState> {
    blocking(&shell, move |s| {
        dashboards::dash_load(s, &session_id, &file_id)
    })
    .await
}

#[tauri::command]
pub async fn dash_set(
    shell: Shared<'_>,
    session_id: String,
    dashboard: Dashboard,
) -> AppResult<DashState> {
    blocking(&shell, move |s| {
        dashboards::dash_set(s, &session_id, dashboard)
    })
    .await
}

#[tauri::command]
pub async fn dash_save(shell: Shared<'_>, session_id: String) -> AppResult<SavedFile> {
    blocking(&shell, move |s| dashboards::dash_save(s, &session_id)).await
}

#[tauri::command]
pub async fn dash_refresh(shell: Shared<'_>, session_id: String) -> AppResult<Evaluation> {
    blocking(&shell, move |s| dashboards::dash_refresh(s, &session_id)).await
}
