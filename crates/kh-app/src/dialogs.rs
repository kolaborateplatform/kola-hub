//! Folder and file choosing, from Rust only, so paths never reach the interface.

use std::path::PathBuf;

use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, FilePath};

use kh_service::dashboards::PictureKind;
use kh_service::{AppError, AppResult};

const BACKUP_FILTER_NAME: &str = "Kola Hub backup";
const BACKUP_EXTENSION: &str = "khbackup";
const BACKUP_FILE_NAME: &str = "kola-hub.khbackup";
const UPDATE_FILTER_NAME: &str = "Update list";
const UPDATE_EXTENSION: &str = "json";

/// What the person is asked to choose.
#[derive(Debug, Clone, Copy)]
pub enum Pick {
    /// A project folder, or an empty folder to restore into.
    Folder,
    /// A backup file to read.
    ArchiveToRead,
    /// Where a new backup file goes.
    ArchiveToWrite,
    /// The `update.json` list on an update stick.
    UpdateList,
    /// A file from Downloads (or elsewhere) to copy into the open project.
    FileToImport,
}

fn show(app: &AppHandle, what: Pick) -> Option<FilePath> {
    let dialog = app.dialog().file();
    let backups = |d: tauri_plugin_dialog::FileDialogBuilder<_>| {
        d.add_filter(BACKUP_FILTER_NAME, &[BACKUP_EXTENSION])
    };
    match what {
        Pick::Folder => dialog.blocking_pick_folder(),
        Pick::ArchiveToRead => backups(dialog).blocking_pick_file(),
        Pick::UpdateList => dialog
            .add_filter(UPDATE_FILTER_NAME, &[UPDATE_EXTENSION])
            .blocking_pick_file(),
        Pick::ArchiveToWrite => {
            let mut save = backups(dialog).set_file_name(BACKUP_FILE_NAME);
            // Without this the system offers the last folder used, often the project itself.
            if let Ok(documents) = app.path().document_dir() {
                save = save.set_directory(documents);
            }
            save.blocking_save_file()
        }
        Pick::FileToImport => {
            let mut pick = dialog;
            if let Ok(downloads) = app.path().download_dir() {
                pick = pick.set_directory(downloads);
            } else if let Ok(documents) = app.path().document_dir() {
                pick = pick.set_directory(documents);
            }
            pick.blocking_pick_file()
        }
    }
}

/// Shows the dialog and waits on a worker thread. `None` means the person cancelled.
pub async fn pick(app: &AppHandle, what: Pick) -> AppResult<Option<PathBuf>> {
    let app = app.clone();
    let chosen = tauri::async_runtime::spawn_blocking(move || show(&app, what))
        .await
        .map_err(|_| AppError::internal())?;
    chosen
        .map(|file| {
            file.into_path().map_err(|_| {
                AppError::new(
                    "unusable-location",
                    "That place cannot be used. Choose a folder on this computer.",
                )
            })
        })
        .transpose()
}

const PICTURE_FILTER_NAME: &str = "Picture";

/// Asks where a new picture file goes. `None` means the person cancelled.
pub async fn pick_picture_to_write(
    app: &AppHandle,
    kind: PictureKind,
    file_name: String,
) -> AppResult<Option<PathBuf>> {
    let app = app.clone();
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        let mut save = app
            .dialog()
            .file()
            .add_filter(PICTURE_FILTER_NAME, &[kind.extension()])
            .set_file_name(file_name);
        if let Ok(documents) = app.path().document_dir() {
            save = save.set_directory(documents);
        }
        save.blocking_save_file()
    })
    .await
    .map_err(|_| AppError::internal())?;
    chosen
        .map(|file| {
            file.into_path().map_err(|_| {
                AppError::new(
                    "unusable-location",
                    "That place cannot be used. Choose a folder on this computer.",
                )
            })
        })
        .transpose()
}
