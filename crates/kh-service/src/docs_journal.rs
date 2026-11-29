//! The crash journal of an open document: the latest edits, kept inside the project's work folder so
//! they can be offered back after a crash. It is dropped when the document is saved.

use std::fs;
use std::path::{Path, PathBuf};

use kh_docs::{Document, MAX_BLOCKS};
use kh_store::FileId;
use kh_store::names::WORK_DIR;
use kh_store::work_file::{read_here, set_aside, write_here};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

const JOURNAL_DIR: &str = "docs-journal";
const JOURNAL_VERSION: u32 = 1;
/// Larger than any document the engine reads, because the journal holds the model as JSON.
const MAX_JOURNAL_BYTES: u64 = 96 * 1024 * 1024;

/// Size and content digest of the saved file when the journal was written. A journal made for a
/// different file is not offered, so it can never bring back text over a newer file. It does not use
/// the modified time, which a restore or a copy to another disk changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Stamp {
    pub len: u64,
    pub digest: u64,
}

impl Stamp {
    pub(crate) fn of(path: &Path) -> AppResult<Self> {
        let (len, digest) = kh_store::work_file::fingerprint(path)?;
        Ok(Self { len, digest })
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
    write_here(&journal_path(root, file)?, &bytes)?;
    Ok(())
}

/// The journal's document when it was made for this very file, and whether a journal that does not
/// fit was put aside (kept under a `.old` name, never deleted) so the person can be told.
pub(crate) fn recover(root: &Path, file: &FileId, source: Stamp) -> (Option<Document>, bool) {
    let Ok(path) = journal_path(root, file) else {
        return (None, false);
    };
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return (None, false);
    };
    let usable = meta.is_file() && meta.len() <= MAX_JOURNAL_BYTES;
    let parsed = usable
        .then(|| read_here(&path, MAX_JOURNAL_BYTES).ok())
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<Journal>(&bytes).ok())
        .filter(|j| {
            j.version == JOURNAL_VERSION
                && j.source == source
                && j.document.blocks.len() <= MAX_BLOCKS
        });
    match parsed {
        Some(journal) => (Some(journal.document.normalized()), false),
        None => {
            // A link or a folder here is not ours to keep; anything else may hold the person's edits.
            let kept = meta.is_file() && set_aside(&path).is_ok();
            if !kept {
                remove(root, file);
            }
            (None, kept)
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_link_at_the_journal_name_never_reaches_another_file() {
        let root = tempfile::tempdir().expect("folder");
        fs::create_dir_all(root.path().join(WORK_DIR).join(JOURNAL_DIR)).expect("dirs");
        let file: FileId = serde_json::from_str("\"abc\"").expect("id");
        let outside = root.path().join("keep.txt");
        fs::write(&outside, "keep me").expect("outside");
        std::os::unix::fs::symlink(&outside, journal_path(root.path(), &file).expect("path"))
            .expect("link");
        let stamp = Stamp { len: 1, digest: 1 };
        write(root.path(), &file, stamp, &Document::default()).expect("write");
        assert_eq!(fs::read_to_string(&outside).expect("read"), "keep me");
    }
}

#[cfg(test)]
mod limit_tests {
    use super::*;
    use kh_docs::{Block, Span};

    #[test]
    fn a_journal_with_too_many_blocks_is_put_aside_not_opened() {
        let root = tempfile::tempdir().expect("folder");
        fs::create_dir(root.path().join(WORK_DIR)).expect("work folder");
        let file: FileId = serde_json::from_str("\"abc\"").expect("id");
        let stamp = Stamp { len: 1, digest: 1 };
        let block = Block::Paragraph {
            spans: vec![Span::plain("x")],
        };
        let document = Document {
            blocks: vec![block; MAX_BLOCKS + 1],
        };
        write(root.path(), &file, stamp, &document).expect("write");
        let (found, kept) = recover(root.path(), &file, stamp);
        assert!(found.is_none() && kept);
    }
}
