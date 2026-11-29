//! The crash journal of an open workbook: every edit as one line, kept in the project's work folder.
//! The first line says which version of the file the edits start from, so a journal made for an
//! older file is never replayed over a newer one.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use kh_sheets::journal_header;
use kh_store::FileId;
use kh_store::names::WORK_DIR;
use kh_store::work_file::set_aside;

use crate::docs_journal::Stamp;
use crate::error::{AppError, AppResult};

const JOURNAL_DIR: &str = "sheets-journal";
/// Past this the journal stops growing and the person is told recovery is off.
pub(crate) const MAX_JOURNAL_BYTES: u64 = 64 * 1024 * 1024;

/// A journal found on disk for this very file.
pub(crate) struct Found {
    /// The edit lines, with the engine's own header first.
    pub text: String,
    /// Bytes up to and including the last complete line.
    pub keep: u64,
}

fn path_of(root: &Path, file: &FileId) -> AppResult<PathBuf> {
    let id = file.as_str();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::not_found());
    }
    Ok(root
        .join(WORK_DIR)
        .join(JOURNAL_DIR)
        .join(format!("{id}.jsonl")))
}

fn real_dir(root: &Path) -> AppResult<()> {
    let dir = root.join(WORK_DIR).join(JOURNAL_DIR);
    match fs::create_dir(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    // A link here could send the journal outside the project.
    if !fs::symlink_metadata(&dir)?.is_dir() {
        return Err(AppError::internal());
    }
    Ok(())
}

pub(crate) fn exists(root: &Path, file: &FileId) -> bool {
    path_of(root, file).is_ok_and(|p| fs::symlink_metadata(p).is_ok())
}

pub(crate) fn remove(root: &Path, file: &FileId) {
    if let Ok(path) = path_of(root, file) {
        // A journal that cannot be removed is checked again, and refused if stale, on the next open.
        let _ = fs::remove_file(path);
    }
}

/// Starts a new journal over any old one.
pub(crate) fn begin(root: &Path, file: &FileId, source: Stamp) -> AppResult<File> {
    real_dir(root)?;
    let path = path_of(root, file)?;
    // Removed and made afresh, so a link left at this name is never written through.
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let mut out = OpenOptions::new().write(true).create_new(true).open(path)?;
    let stamp = serde_json::to_string(&source).map_err(|_| AppError::internal())?;
    writeln!(out, "{stamp}")?;
    writeln!(out, "{}", journal_header())?;
    out.sync_data()?;
    Ok(out)
}

/// Adds lines and makes sure they reached the disk.
pub(crate) fn append(out: &mut File, lines: &[String]) -> AppResult<()> {
    let mut chunk = String::new();
    for line in lines {
        chunk.push_str(line);
        chunk.push('\n');
    }
    out.write_all(chunk.as_bytes())?;
    out.sync_data()?;
    Ok(())
}

/// The journal made for this version of the file, if there is one. Any other is put aside under a
/// `.old` name, never deleted, and the second value says so.
pub(crate) fn find(root: &Path, file: &FileId, source: Stamp) -> (Option<Found>, bool) {
    let Ok(path) = path_of(root, file) else {
        return (None, false);
    };
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return (None, false);
    };
    let readable = meta.is_file() && meta.len() <= MAX_JOURNAL_BYTES;
    let found = readable.then(|| read_found(&path, source)).flatten();
    if found.is_some() {
        return (found, false);
    }
    let kept = meta.is_file() && set_aside(&path).is_ok();
    if !kept {
        remove(root, file);
    }
    (None, kept)
}

/// Puts a journal that could not be replayed aside, so its edits stay on disk.
pub(crate) fn keep_aside(root: &Path, file: &FileId) {
    match path_of(root, file) {
        Ok(path) if set_aside(&path).is_ok() => {}
        _ => remove(root, file),
    }
}

fn read_found(path: &Path, source: Stamp) -> Option<Found> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_JOURNAL_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let (first, rest) = text.split_once('\n')?;
    let stamp: Stamp = serde_json::from_str(first).ok()?;
    if stamp != source {
        return None;
    }
    let keep = text.rfind('\n')? as u64 + 1;
    Some(Found {
        text: rest.to_owned(),
        keep,
    })
}

/// Opens an existing journal to add to, cutting off a last line a crash left half written.
pub(crate) fn reopen(root: &Path, file: &FileId, keep: u64) -> AppResult<File> {
    let path = path_of(root, file)?;
    OpenOptions::new().write(true).open(&path)?.set_len(keep)?;
    Ok(OpenOptions::new().append(true).open(path)?)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_link_at_the_journal_name_is_replaced_not_followed() {
        let root = tempfile::tempdir().expect("folder");
        fs::create_dir_all(root.path().join(WORK_DIR).join(JOURNAL_DIR)).expect("dirs");
        let file: FileId = serde_json::from_str("\"abc\"").expect("id");
        let target = root.path().join("keep.txt");
        fs::write(&target, "keep me").expect("target");
        let journal = path_of(root.path(), &file).expect("path");
        std::os::unix::fs::symlink(&target, &journal).expect("link");
        let stamp = Stamp::of(&target).expect("stamp");
        begin(root.path(), &file, stamp).expect("begin");
        assert_eq!(fs::read_to_string(&target).expect("read"), "keep me");
        assert!(fs::symlink_metadata(&journal).expect("meta").is_file());
    }
}
