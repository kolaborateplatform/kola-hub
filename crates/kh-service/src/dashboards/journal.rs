//! The safety copy of an unsaved dashboard, kept in the project's work folder so it can be offered
//! back after a crash or after the table was closed by mistake. One copy per source table and sheet.
//! A copy that no longer fits is kept under a `.old` name, never thrown away.

use std::fs;
use std::path::{Path, PathBuf};

use kh_dash::Dashboard;
use kh_store::FileId;
use kh_store::names::WORK_DIR;
use kh_store::work_file::{read_here, set_aside, write_here};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

const JOURNAL_DIR: &str = "dashboards-journal";
const JOURNAL_VERSION: u32 = 1;
/// Bytes of a sheet name that go into the copy's file name. The name is also checked inside the file.
const SHEET_NAME_BYTES: usize = 32;
/// A dashboard definition is small. Anything bigger than this is not one of ours.
const MAX_JOURNAL_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Journal {
    version: u32,
    sheet: Option<String>,
    /// The saved dashboard file the edits started from, if any.
    file: Option<FileId>,
    dashboard: Dashboard,
}

/// What was found for a table.
pub(super) struct Recovered {
    pub dashboard: Dashboard,
    pub file: Option<FileId>,
}

fn path_of(root: &Path, source: &FileId, sheet: Option<&str>) -> AppResult<PathBuf> {
    let id = source.as_str();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::not_found());
    }
    let mut name = id.to_owned();
    if let Some(sheet) = sheet {
        name.push('-');
        for byte in sheet.bytes().take(SHEET_NAME_BYTES) {
            name.push_str(&format!("{byte:02x}"));
        }
    }
    Ok(root
        .join(WORK_DIR)
        .join(JOURNAL_DIR)
        .join(format!("{name}.json")))
}

fn real_dir(root: &Path) -> AppResult<()> {
    let dir = root.join(WORK_DIR).join(JOURNAL_DIR);
    match fs::create_dir(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    // A link in this place could send the copy outside the project.
    if !fs::symlink_metadata(&dir)?.is_dir() {
        return Err(AppError::internal());
    }
    Ok(())
}

/// Writes the copy in one atomic step.
pub(super) fn write(
    root: &Path,
    source: &FileId,
    sheet: Option<&str>,
    file: Option<&FileId>,
    dashboard: &Dashboard,
) -> AppResult<()> {
    real_dir(root)?;
    let path = path_of(root, source, sheet)?;
    let journal = Journal {
        version: JOURNAL_VERSION,
        sheet: sheet.map(str::to_owned),
        file: file.cloned(),
        dashboard: dashboard.clone(),
    };
    let bytes = serde_json::to_vec(&journal).map_err(|_| AppError::internal())?;
    write_here(&path, &bytes)?;
    Ok(())
}

/// The copy for this table and sheet. A damaged one, or one for another sheet, counts as none and is
/// set aside.
pub(super) fn read(root: &Path, source: &FileId, sheet: Option<&str>) -> Option<Recovered> {
    let path = path_of(root, source, sheet).ok()?;
    fs::symlink_metadata(&path).ok()?;
    let usable = read_here(&path, MAX_JOURNAL_BYTES)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Journal>(&bytes).ok())
        .filter(|journal| {
            journal.version == JOURNAL_VERSION
                && journal.sheet.as_deref() == sheet
                && journal.dashboard.validate().is_ok()
        });
    let Some(journal) = usable else {
        // Left in place it would be written over by the next edit.
        let _ = set_aside(&path);
        return None;
    };
    Some(Recovered {
        dashboard: journal.dashboard,
        file: journal.file,
    })
}

/// Removes the copy. A missing one is fine.
pub(super) fn remove(root: &Path, source: &FileId, sheet: Option<&str>) {
    if let Ok(path) = path_of(root, source, sheet) {
        // A copy that stays is checked again, and refused if it does not fit, on the next open.
        let _ = fs::remove_file(path);
    }
}
