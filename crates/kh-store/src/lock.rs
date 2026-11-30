//! One editing window per project folder. A second window on the same folder would share recovery
//! files with the first and delete or mix its edits, so it is refused with a plain message.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

use crate::error::{Result, StoreError};
use crate::names::WORK_DIR;

const LOCK_FILE: &str = "open.lock";

/// Whether this is the lock file itself. Backups leave it out: Windows refuses to read a locked file.
pub fn is_lock_file(path: &Path) -> bool {
    let in_work = path.parent().and_then(Path::file_name) == Some(WORK_DIR.as_ref());
    in_work && path.file_name() == Some(LOCK_FILE.as_ref())
}
const BUSY: &str = "This folder is open in another Kola Hub window. Close that window first.";

/// Takes the editing lock of a project folder. Keep the returned file open for as long as the folder is
/// in use; the lock goes when it is dropped or the program stops, even after a crash.
pub fn lock_folder(root: &Path) -> Result<File> {
    let root = root.canonicalize().map_err(|_| StoreError::NotFound)?;
    let work = root.join(WORK_DIR);
    match fs::symlink_metadata(&work) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(StoreError::OutsideProject),
        Err(_) => fs::create_dir(&work)?,
    }
    let path = work.join(LOCK_FILE);
    if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
        return Err(StoreError::OutsideProject);
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(StoreError::Conflict(BUSY)),
        // Some drives cannot lock at all. Refusing the folder there would be worse than not guarding it.
        Err(TryLockError::Error(e)) if e.kind() == io::ErrorKind::Unsupported => Ok(file),
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_window_is_refused_until_the_first_lets_go() {
        let dir = tempfile::tempdir().expect("dir");
        let first = lock_folder(dir.path()).expect("first");
        assert!(matches!(
            lock_folder(dir.path()),
            Err(StoreError::Conflict(_))
        ));
        drop(first);
        lock_folder(dir.path()).expect("after release");
    }
}
