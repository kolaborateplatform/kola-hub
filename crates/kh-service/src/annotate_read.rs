//! Reading labelling sets for the AI server without touching the project's database. Opening the real
//! database would switch it to another journal mode, make missing tables and move its version on.
//! Instead a private copy is read in a temporary folder and removed again.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use kh_annotate::{Annotator, RecordView, SetId, SetInfo};
use kh_store::ProjectId;
use kh_store::names::WORK_DIR;

use crate::annotate::{MAX_RECORD_WINDOW, PROJECT_DB};
use crate::error::{AppError, AppResult};
use crate::shell::Shell;

/// Largest database that is copied for reading. A bigger one is refused so a hostile file cannot fill the disk.
const MAX_COPY_BYTES: u64 = 256 * 1024 * 1024;
/// Files kept next to the database while the window has it open.
const SIDE_FILES: [&str; 2] = ["-wal", "-shm"];

static COPIES: AtomicU64 = AtomicU64::new(0);

/// A temporary folder holding a copy of the database, removed when dropped.
struct Copy {
    dir: PathBuf,
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn too_big() -> AppError {
    AppError::new(
        "annotate-too-big",
        "The labels for this project are too big to read this way.",
    )
}

fn copy_file(from: &Path, to: &Path) -> AppResult<bool> {
    let Ok(meta) = fs::symlink_metadata(from) else {
        return Ok(false);
    };
    // A link in the work folder is not ours to follow.
    if !meta.is_file() {
        return Ok(false);
    }
    if meta.len() > MAX_COPY_BYTES {
        return Err(too_big());
    }
    fs::copy(from, to)?;
    Ok(true)
}

fn make_copy(project_root: &Path) -> AppResult<Option<(Copy, PathBuf)>> {
    let source = project_root.join(WORK_DIR).join(PROJECT_DB);
    if !fs::symlink_metadata(&source).is_ok_and(|m| m.is_file()) {
        return Ok(None);
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "kola-hub-read-{}-{nanos}-{}",
        std::process::id(),
        COPIES.fetch_add(1, Ordering::Relaxed)
    ));
    make_private_dir(&dir)?;
    let copy = Copy { dir };
    let target = copy.dir.join(PROJECT_DB);
    copy_file(&source, &target)?;
    for suffix in SIDE_FILES {
        let from = source.with_file_name(format!("{PROJECT_DB}{suffix}"));
        copy_file(&from, &copy.dir.join(format!("{PROJECT_DB}{suffix}")))?;
    }
    Ok(Some((copy, target)))
}

#[cfg(unix)]
fn make_private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(dir)
}

#[cfg(not(unix))]
fn make_private_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir(dir)
}

/// Runs `work` on a private copy of the labels database. A project with no labels yet gives `None`.
fn with_copy<T>(
    shell: &Shell,
    project: &ProjectId,
    work: impl FnOnce(&Annotator) -> AppResult<T>,
) -> AppResult<Option<T>> {
    let root = shell.root_of(project)?;
    let Some((_guard, path)) = make_copy(&root)? else {
        return Ok(None);
    };
    let annotator = Annotator::open(&path)?;
    work(&annotator).map(Some)
}

/// Every set in the project, read from a copy. The project's own database is not opened.
pub fn annotate_peek_sets(shell: &Shell, project: &ProjectId) -> AppResult<Vec<SetInfo>> {
    Ok(with_copy(shell, project, |a| Ok(a.sets()?))?.unwrap_or_default())
}

/// A window of records of one set, read from a copy.
pub fn annotate_peek_records(
    shell: &Shell,
    project: &ProjectId,
    set: SetId,
    start: u32,
    count: u32,
) -> AppResult<Vec<RecordView>> {
    with_copy(shell, project, |a| {
        Ok(a.records_window(set, start, count.min(MAX_RECORD_WINDOW))?)
    })?
    .ok_or_else(AppError::not_found)
}
