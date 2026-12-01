//! Update commands, and starting the installer once the window has closed.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use kh_service::{AppError, AppResult, Shell, projects};
use kh_update::{UpdateStatus, Updater};
use tauri::{AppHandle, State, WebviewWindow};

use crate::close;
use crate::dialogs::{self, Pick};

/// The updater, and the installer to start when the app exits.
pub struct Updates {
    updater: Updater,
    pending: Mutex<Option<PathBuf>>,
    /// Whether no second copy can be running, so an installer may close the app without asking.
    only_copy: bool,
}

impl Updates {
    pub fn new(folder: PathBuf, only_copy: bool) -> Self {
        Self {
            updater: Updater::new(folder, env!("CARGO_PKG_VERSION")),
            pending: Mutex::new(None),
            only_copy,
        }
    }

    fn pending(&self) -> std::sync::MutexGuard<'_, Option<PathBuf>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Forgets the install, for example because the window has to stay open.
    pub fn cancel(&self) {
        self.pending().take();
    }

    /// Starts the installer the person asked for, if any. Called as the app exits.
    pub fn start_pending(&self) {
        let Some(file) = self.pending().take() else {
            return;
        };
        // Checked again here, because the file could have changed while the window was closing.
        if self.updater.ready().ok().as_ref() != Some(&file) {
            eprintln!("The installer changed after it was checked, so it was not started.");
            return;
        }
        if let Err(error) = kh_update::start_installer(&file, self.only_copy) {
            eprintln!("Failed to start the installer: {error}");
        }
    }
}

type Hub<'a> = State<'a, Arc<Updates>>;

fn failed(error: kh_update::Error) -> AppError {
    AppError::new(error.code(), error.message())
}

async fn blocking<T: Send + 'static>(
    updates: &Hub<'_>,
    work: impl FnOnce(&Updates) -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    let updates = Arc::clone(updates.inner());
    tauri::async_runtime::spawn_blocking(move || work(&updates))
        .await
        .map_err(|_| AppError::internal())?
}

/// `asked` is true when the person pressed the button. Otherwise the setting decides, at most one
/// request is made a day and a failure stays quiet.
#[tauri::command]
pub async fn update_check(
    shell: State<'_, Arc<Shell>>,
    updates: Hub<'_>,
    asked: bool,
) -> AppResult<UpdateStatus> {
    let shell = Arc::clone(shell.inner());
    blocking(&updates, move |u| {
        let known = u.updater.status();
        if asked {
            if !known.supported {
                return Ok(known);
            }
            return u.updater.check(true).map_err(failed);
        }
        if !projects::settings_get(&shell)?.update_check {
            return Ok(UpdateStatus {
                offer: None,
                ..known
            });
        }
        Ok(u.updater.check(false).unwrap_or(known))
    })
    .await
}

/// Asks for the `update.json` on a stick and takes the update from it. Works with the check switched
/// off and with no internet. `None` means the person cancelled.
#[tauri::command]
pub async fn update_from_stick(
    app: AppHandle,
    updates: Hub<'_>,
) -> AppResult<Option<UpdateStatus>> {
    let Some(list) = dialogs::pick(&app, Pick::UpdateList).await? else {
        return Ok(None);
    };
    blocking(&updates, move |u| {
        u.updater.from_stick(&list).map_err(failed)
    })
    .await
    .map(Some)
}

#[tauri::command]
pub async fn update_download(updates: Hub<'_>) -> AppResult<UpdateStatus> {
    blocking(&updates, |u| u.updater.download().map_err(failed)).await
}

/// Closes the window the usual way, so open work is kept, then starts the installer.
#[tauri::command]
pub async fn update_install(window: WebviewWindow, updates: Hub<'_>) -> AppResult<()> {
    let file = blocking(&updates, |u| u.updater.ready().map_err(failed)).await?;
    *updates.pending() = Some(file);
    // An earlier warning must not let this close skip keeping the open work.
    close::ask_again(&window);
    window.close().map_err(|_| AppError::internal())
}
