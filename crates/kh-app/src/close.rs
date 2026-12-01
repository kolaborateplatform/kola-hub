//! Closing the window without losing typing. The window is not closed at once: the interface is
//! asked to send what is still being typed, then the open documents are journaled, then the
//! window closes. If the interface does not answer in time, the documents are journaled anyway.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use kh_service::Shell;
use kh_service::design::design_flush_all;
use kh_service::docs::docs_flush_all;
use kh_service::sheets::sheets_flush_all;
use kh_service::slides::slides_flush_all;
use tauri::{Emitter, Manager, Runtime, WebviewWindow, Window};

use crate::update_commands::Updates;

/// How long the interface gets to send its last typing before the window closes without it.
const GRACE: Duration = Duration::from_secs(3);
/// Event the interface listens for.
const ASK_EVENT: &str = "kh-before-close";

/// Nothing is asked yet (the starting value, zero).
const ASKED: u8 = 1;
/// Something could not be kept and the person was told. The next close goes through.
const WARNED: u8 = 2;

/// Where the close is, shared by the window handler and the command.
#[derive(Default)]
pub struct CloseState(AtomicU8);

/// Makes the next close try to keep the open work again.
pub fn ask_again<R: Runtime>(window: &WebviewWindow<R>) {
    if let Some(state) = window.try_state::<CloseState>() {
        state.0.store(0, Ordering::SeqCst);
    }
}

/// Called for every close request. Returns true when the window may close now.
pub fn on_close_requested<R: Runtime>(window: &Window<R>) -> bool {
    let Some(state) = window.try_state::<CloseState>() else {
        return true;
    };
    match state.0.load(Ordering::SeqCst) {
        WARNED => return true,
        ASKED => return false,
        _ => {}
    }
    state.0.store(ASKED, Ordering::SeqCst);
    if window.emit(ASK_EVENT, ()).is_err() {
        flush(window);
        return true;
    }
    let late = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(GRACE);
        let waiting = late
            .try_state::<CloseState>()
            .is_some_and(|s| s.0.load(Ordering::SeqCst) == ASKED);
        if waiting {
            flush(&late);
            let _ = late.destroy();
        }
    });
    false
}

fn flush<R: Runtime>(window: &Window<R>) -> Vec<String> {
    match window.try_state::<Arc<Shell>>() {
        Some(shell) => {
            let mut failed = docs_flush_all(&shell);
            failed.extend(slides_flush_all(&shell));
            failed.extend(design_flush_all(&shell));
            failed.extend(sheets_flush_all(&shell));
            // The window may stay open, so an update must not start behind the person's back.
            if !failed.is_empty()
                && let Some(updates) = window.try_state::<Arc<Updates>>()
            {
                updates.cancel();
            }
            failed
        }
        None => Vec::new(),
    }
}

/// The interface has sent its last typing. Journals every open document and closes the window.
/// Returns the names of documents whose changes could not be kept. The window then stays open, and
/// closing it again leaves anyway.
#[tauri::command]
pub async fn app_close_ready(window: WebviewWindow) -> Vec<String> {
    let inner = window.as_ref().window();
    let flusher = inner.clone();
    let failed = tauri::async_runtime::spawn_blocking(move || flush(&flusher))
        .await
        .unwrap_or_default();
    if let Some(state) = window.try_state::<CloseState>() {
        if failed.is_empty() {
            state.0.store(ASKED, Ordering::SeqCst);
            let _ = inner.destroy();
        } else {
            state.0.store(WARNED, Ordering::SeqCst);
        }
    }
    failed
}
