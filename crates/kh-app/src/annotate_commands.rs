//! The Annotate commands. Pack, labels and export files are chosen here, so paths never reach the interface.

use std::path::PathBuf;
use std::sync::Arc;

use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

use kh_service::annotate::{
    self, Agreement, AnnotateSession, Choice, Decision, DisagreementPage, ExportFormat,
    ExportOptions, ExportedFile, FileColumns, FileKind, LabelsReport, QueueView, ReviewId, SetId,
    SetInfo, SetSpec,
};
use kh_service::{AppError, AppResult, Shell};
use kh_store::{FileId, ProjectId};

type Shared<'a> = State<'a, Arc<Shell>>;

const PACK_FILTER: &str = "Kola Hub pack";
const LABELS_FILTER: &str = "Kola Hub labels";
const CSV_FILTER: &str = "Table (CSV)";
const JSONL_FILTER: &str = "JSON Lines";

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

/// What the person is asked to choose.
enum Choose {
    Open(FileKind),
    Save(FileKind, String),
}

fn filter_name(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Pack => PACK_FILTER,
        FileKind::Labels => LABELS_FILTER,
        FileKind::Export(ExportFormat::Csv) => CSV_FILTER,
        FileKind::Export(ExportFormat::Jsonl) => JSONL_FILTER,
    }
}

fn show(app: &AppHandle, what: Choose) -> Option<FilePath> {
    let dialog = app.dialog().file();
    match what {
        Choose::Open(kind) => dialog
            .add_filter(filter_name(kind), &[kind.extension()])
            .blocking_pick_file(),
        Choose::Save(kind, name) => {
            let mut save = dialog
                .add_filter(filter_name(kind), &[kind.extension()])
                .set_file_name(name);
            // Without this the system offers the last folder used, often the project itself.
            if let Ok(documents) = app.path().document_dir() {
                save = save.set_directory(documents);
            }
            save.blocking_save_file()
        }
    }
}

async fn choose(app: &AppHandle, what: Choose) -> AppResult<Option<PathBuf>> {
    let app = app.clone();
    let chosen = tauri::async_runtime::spawn_blocking(move || show(&app, what))
        .await
        .map_err(|_| AppError::internal())?;
    chosen
        .map(|file| {
            file.into_path().map_err(|_| {
                AppError::new(
                    "unusable-location",
                    "That place cannot be used. Choose a file on this computer.",
                )
            })
        })
        .transpose()
}

async fn suggested(
    shell: &Shared<'_>,
    session: &str,
    set: SetId,
    kind: FileKind,
) -> AppResult<String> {
    let session = session.to_owned();
    blocking(shell, move |s| {
        annotate::annotate_suggested_name(s, &session, set, kind)
    })
    .await
}

#[tauri::command]
pub async fn annotate_open(shell: Shared<'_>, project_id: ProjectId) -> AppResult<AnnotateSession> {
    blocking(&shell, move |s| annotate::annotate_open(s, &project_id)).await
}

#[tauri::command]
pub async fn annotate_close(shell: Shared<'_>, session_id: String) -> AppResult<()> {
    blocking(&shell, move |s| annotate::annotate_close(s, &session_id)).await
}

#[tauri::command]
pub async fn annotate_sets(shell: Shared<'_>, session_id: String) -> AppResult<Vec<SetInfo>> {
    blocking(&shell, move |s| annotate::annotate_sets(s, &session_id)).await
}

#[tauri::command]
pub async fn annotate_file_columns(
    shell: Shared<'_>,
    session_id: String,
    file_id: FileId,
    sheet: Option<String>,
) -> AppResult<FileColumns> {
    blocking(&shell, move |s| {
        annotate::annotate_file_columns(s, &session_id, &file_id, sheet.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn annotate_create_set(
    shell: Shared<'_>,
    session_id: String,
    file_id: FileId,
    sheet: Option<String>,
    column: usize,
    spec: SetSpec,
) -> AppResult<SetInfo> {
    blocking(&shell, move |s| {
        annotate::annotate_create_set(s, &session_id, &file_id, sheet.as_deref(), column, &spec)
    })
    .await
}

#[tauri::command]
pub async fn annotate_update_set(
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
    spec: SetSpec,
) -> AppResult<SetInfo> {
    blocking(&shell, move |s| {
        annotate::annotate_update_set(s, &session_id, set_id, &spec)
    })
    .await
}

#[tauri::command]
pub async fn annotate_delete_set(
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
) -> AppResult<()> {
    blocking(&shell, move |s| {
        annotate::annotate_delete_set(s, &session_id, set_id)
    })
    .await
}

#[tauri::command]
pub async fn annotate_queue(
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
) -> AppResult<QueueView> {
    blocking(&shell, move |s| {
        annotate::annotate_queue(s, &session_id, set_id)
    })
    .await
}

#[tauri::command]
pub async fn annotate_label(
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
    key: u8,
) -> AppResult<QueueView> {
    blocking(&shell, move |s| {
        annotate::annotate_label(s, &session_id, set_id, key)
    })
    .await
}

#[tauri::command]
pub async fn annotate_skip(
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
) -> AppResult<QueueView> {
    blocking(&shell, move |s| {
        annotate::annotate_skip(s, &session_id, set_id)
    })
    .await
}

#[tauri::command]
pub async fn annotate_toggle_flag(
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
) -> AppResult<QueueView> {
    blocking(&shell, move |s| {
        annotate::annotate_toggle_flag(s, &session_id, set_id)
    })
    .await
}

#[tauri::command]
pub async fn annotate_undo(
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
) -> AppResult<QueueView> {
    blocking(&shell, move |s| {
        annotate::annotate_undo(s, &session_id, set_id)
    })
    .await
}

#[tauri::command]
pub async fn annotate_redo(
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
) -> AppResult<QueueView> {
    blocking(&shell, move |s| {
        annotate::annotate_redo(s, &session_id, set_id)
    })
    .await
}

#[tauri::command]
pub async fn annotate_move_to(
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
    index: u32,
) -> AppResult<QueueView> {
    blocking(&shell, move |s| {
        annotate::annotate_move_to(s, &session_id, set_id, index)
    })
    .await
}

#[tauri::command]
pub async fn annotate_move_by(
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
    delta: i32,
) -> AppResult<QueueView> {
    blocking(&shell, move |s| {
        annotate::annotate_move_by(s, &session_id, set_id, delta)
    })
    .await
}

#[tauri::command]
pub async fn annotate_records(
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
    start: u32,
    count: u32,
) -> AppResult<Vec<annotate::RecordView>> {
    blocking(&shell, move |s| {
        annotate::annotate_records(s, &session_id, set_id, start, count)
    })
    .await
}

#[tauri::command]
pub async fn annotate_pack_make(
    app: AppHandle,
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
) -> AppResult<Option<ExportedFile>> {
    let name = suggested(&shell, &session_id, set_id, FileKind::Pack).await?;
    let Some(dest) = choose(&app, Choose::Save(FileKind::Pack, name)).await? else {
        return Ok(None);
    };
    blocking(&shell, move |s| {
        annotate::annotate_make_pack(s, &session_id, set_id, &dest)
    })
    .await
    .map(Some)
}

#[tauri::command]
pub async fn annotate_pack_open(
    app: AppHandle,
    shell: Shared<'_>,
    session_id: String,
    labeller: String,
) -> AppResult<Option<SetInfo>> {
    let Some(source) = choose(&app, Choose::Open(FileKind::Pack)).await? else {
        return Ok(None);
    };
    blocking(&shell, move |s| {
        annotate::annotate_import_pack(s, &session_id, &source, &labeller)
    })
    .await
    .map(Some)
}

#[tauri::command]
pub async fn annotate_labels_save(
    app: AppHandle,
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
) -> AppResult<Option<ExportedFile>> {
    let name = suggested(&shell, &session_id, set_id, FileKind::Labels).await?;
    let Some(dest) = choose(&app, Choose::Save(FileKind::Labels, name)).await? else {
        return Ok(None);
    };
    blocking(&shell, move |s| {
        annotate::annotate_save_labels(s, &session_id, set_id, &dest)
    })
    .await
    .map(Some)
}

#[tauri::command]
pub async fn annotate_labels_load(
    app: AppHandle,
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
) -> AppResult<Option<LabelsReport>> {
    let Some(source) = choose(&app, Choose::Open(FileKind::Labels)).await? else {
        return Ok(None);
    };
    blocking(&shell, move |s| {
        annotate::annotate_load_labels(s, &session_id, set_id, &source)
    })
    .await
    .map(Some)
}

#[tauri::command]
pub async fn annotate_reviews(
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
) -> AppResult<Vec<annotate::ReviewInfo>> {
    blocking(&shell, move |s| {
        annotate::annotate_reviews(s, &session_id, set_id)
    })
    .await
}

#[tauri::command]
pub async fn annotate_delete_review(
    shell: Shared<'_>,
    session_id: String,
    review_id: ReviewId,
) -> AppResult<()> {
    blocking(&shell, move |s| {
        annotate::annotate_delete_review(s, &session_id, review_id)
    })
    .await
}

#[tauri::command]
pub async fn annotate_agreement(
    shell: Shared<'_>,
    session_id: String,
    review_id: ReviewId,
) -> AppResult<Agreement> {
    blocking(&shell, move |s| {
        annotate::annotate_agreement(s, &session_id, review_id)
    })
    .await
}

#[tauri::command]
pub async fn annotate_disagreements(
    shell: Shared<'_>,
    session_id: String,
    review_id: ReviewId,
    offset: u32,
    limit: u32,
) -> AppResult<DisagreementPage> {
    blocking(&shell, move |s| {
        annotate::annotate_disagreements(s, &session_id, review_id, offset, limit)
    })
    .await
}

#[tauri::command]
pub async fn annotate_decide(
    shell: Shared<'_>,
    session_id: String,
    review_id: ReviewId,
    index: u32,
    choice: Choice,
    other_labels: Vec<u8>,
    decided_by: String,
) -> AppResult<Decision> {
    blocking(&shell, move |s| {
        annotate::annotate_decide(
            s,
            &session_id,
            review_id,
            index,
            choice,
            &other_labels,
            &decided_by,
        )
    })
    .await
}

#[tauri::command]
pub async fn annotate_clear_decision(
    shell: Shared<'_>,
    session_id: String,
    review_id: ReviewId,
    index: u32,
) -> AppResult<()> {
    blocking(&shell, move |s| {
        annotate::annotate_clear_decision(s, &session_id, review_id, index)
    })
    .await
}

#[tauri::command]
pub async fn annotate_export(
    app: AppHandle,
    shell: Shared<'_>,
    session_id: String,
    set_id: SetId,
    format: ExportFormat,
    options: ExportOptions,
) -> AppResult<Option<ExportedFile>> {
    let kind = FileKind::Export(format);
    let name = suggested(&shell, &session_id, set_id, kind).await?;
    let Some(dest) = choose(&app, Choose::Save(kind, name)).await? else {
        return Ok(None);
    };
    blocking(&shell, move |s| {
        annotate::annotate_export(s, &session_id, set_id, format, &options, &dest)
    })
    .await
    .map(Some)
}
