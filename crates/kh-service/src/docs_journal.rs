//! The crash journal of an open document: the latest edits, kept inside the project's work folder so
//! they can be offered back after a crash. It is dropped when the document is saved.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use kh_docs::Document;
use kh_store::FileId;
use kh_store::atomic::atomic_write;
use kh_store::names::WORK_DIR;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

const JOURNAL_DIR: &str = "docs-journal";
const JOURNAL_VERSION: u32 = 1;
/// Larger than any document the engine reads, because the journal holds the model as JSON.
const MAX_JOURNAL_BYTES: u64 = 96 * 1024 * 1024;

/// Size and time of the saved file when the journal was written. A journal made for an older file
/// is not offered, so it can never bring back text over a newer file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Stamp {
    pub len: u64,
    pub modified: u64,
}

impl Stamp {
    pub(crate) fn of(path: &Path) -> AppResult<Self> {
        let meta = fs::metadata(path)?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            // To the nanosecond, so a file replaced within the same second is still told apart.
            .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX));
        Ok(Self {
            len: meta.len(),
            modified,
        })
    }
}

#[derive(Serialize, Deserialize)]
struct Journal {
    version: u32,
    source: Stamp,
    document: Document,
}

fn journal_path(root: &Path, file: &FileId) -> AppResult<PathBuf> {
    let id = file.as_str();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::not_found());
    }
    Ok(root
        .join(WORK_DIR)
        .join(JOURNAL_DIR)
        .join(format!("{id}.json")))
}

fn real_journal_dir(root: &Path) -> AppResult<PathBuf> {
    let dir = root.join(WORK_DIR).join(JOURNAL_DIR);
    match fs::create_dir(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    // A link in this place could send the journal outside the project.
    if !fs::symlink_metadata(&dir)?.is_dir() {
        return Err(AppError::internal());
    }
    Ok(dir)
}

/// True when a journal exists for the file.
pub(crate) fn exists(root: &Path, file: &FileId) -> bool {
    journal_path(root, file).is_ok_and(|p| fs::symlink_metadata(p).is_ok())
}

/// Writes the journal in one atomic step.
pub(crate) fn write(
    root: &Path,
    file: &FileId,
    source: Stamp,
    document: &Document,
) -> AppResult<()> {
    real_journal_dir(root)?;
    let journal = Journal {
        version: JOURNAL_VERSION,
        source,
        document: document.clone(),
    };
    let bytes = serde_json::to_vec(&journal).map_err(|_| AppError::internal())?;
    atomic_write(&journal_path(root, file)?, &bytes)?;
    Ok(())
}

/// The journal's document when it was made for this very file. A damaged, old or foreign journal is
/// removed and counts as none.
pub(crate) fn recover(root: &Path, file: &FileId, source: Stamp) -> Option<Document> {
    let path = journal_path(root, file).ok()?;
    let meta = fs::symlink_metadata(&path).ok()?;
    let usable = meta.is_file() && meta.len() <= MAX_JOURNAL_BYTES;
    let parsed = usable
        .then(|| fs::File::open(&path).ok())
        .flatten()
        .and_then(|f| {
            let mut bytes = Vec::new();
            f.take(MAX_JOURNAL_BYTES).read_to_end(&mut bytes).ok()?;
            serde_json::from_slice::<Journal>(&bytes).ok()
        })
        .filter(|j| j.version == JOURNAL_VERSION && j.source == source);
    match parsed {
        Some(journal) => Some(journal.document.normalized()),
        None => {
            remove(root, file);
            None
        }
    }
}

/// Removes the journal. A missing one is fine.
pub(crate) fn remove(root: &Path, file: &FileId) {
    if let Ok(path) = journal_path(root, file) {
        // Nothing useful can be done when this fails; the journal is checked again on the next open.
        let _ = fs::remove_file(path);
    }
}
