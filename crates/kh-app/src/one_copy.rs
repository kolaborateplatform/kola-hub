//! Only one copy of the app runs at a time. The one press online update closes a running copy without
//! asking, so a second copy must never be able to start beside the first.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

const LOCK_FILE: &str = "app.lock";
/// Shown in a native box because the window may not exist yet.
pub const ALREADY_OPEN: &str =
    "Kola Hub is already open. Look for it on the bar at the bottom of your screen.";

/// Whether this process now holds the app lock.
pub enum Claim {
    /// Keep the file alive for the whole run. The system frees the lock when the process ends, even
    /// after a crash, so a stale lock cannot block the next start.
    Held(File),
    /// This drive cannot lock files, so the app opens but cannot promise it is the only copy.
    Unprotected,
    /// Another copy is running.
    Taken,
}

/// Takes the lock file in the app data folder.
pub fn claim(data_dir: &Path) -> io::Result<Claim> {
    fs::create_dir_all(data_dir)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data_dir.join(LOCK_FILE))?;
    match file.try_lock() {
        Ok(()) => Ok(Claim::Held(file)),
        Err(TryLockError::WouldBlock) => Ok(Claim::Taken),
        // A drive that cannot lock must not stop the app from opening.
        Err(TryLockError::Error(e)) if e.kind() == io::ErrorKind::Unsupported => {
            Ok(Claim::Unprotected)
        }
        Err(TryLockError::Error(e)) => Err(e),
    }
}
