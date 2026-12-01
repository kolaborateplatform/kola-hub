//! State shared by every command: the recent projects list, the per-user folder and open Clean sessions.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use kh_store::{Library, Project, ProjectId};

use crate::clean::Session;
use crate::error::{AppError, AppResult};

/// Most Clean sessions open at once, on top of the memory budget below. Each holds the whole table of its
/// file in memory, so a second open of the same file costs a full extra copy.
pub const MAX_SESSIONS: usize = 3;

/// Most memory, in bytes, all open Clean sessions may hold between them (the tables as read and the
/// cleaned copies). Sessions are counted by size, so one large file can use what three small ones would.
pub const SESSION_MEMORY_BYTES: usize = 400 << 20;

/// Keeps count of the memory the open sessions hold, so a hostile or huge file cannot push past the budget.
pub(crate) struct Ledger {
    used: AtomicUsize,
    budget: AtomicUsize,
}

impl Ledger {
    fn new(budget: usize) -> Self {
        Self {
            used: AtomicUsize::new(0),
            budget: AtomicUsize::new(budget),
        }
    }

    /// Takes `bytes` more from the budget, or refuses and takes nothing.
    pub(crate) fn take(&self, bytes: usize) -> AppResult<()> {
        let budget = self.budget.load(Ordering::Relaxed);
        let taken = self
            .used
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |used| {
                used.checked_add(bytes).filter(|total| *total <= budget)
            });
        taken.map(|_| ()).map_err(|_| {
            AppError::new(
                "too-much-memory",
                "There is not enough memory to hold this table and the cleaned copy. Close another file, or turn a step off.",
            )
        })
    }

    /// Gives `bytes` back. Giving back never fails.
    pub(crate) fn give_back(&self, bytes: usize) {
        // The closure always answers, so the update cannot fail.
        let _ = self
            .used
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |used| {
                Some(used.saturating_sub(bytes))
            });
    }

    #[cfg(test)]
    pub(crate) fn used(&self) -> usize {
        self.used.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub(crate) fn set_budget(&self, bytes: usize) {
        self.budget.store(bytes, Ordering::Relaxed);
    }
}

/// Folders this process has locked for editing. Another process is refused; this one may reopen them.
static HELD_FOLDERS: Mutex<BTreeMap<PathBuf, File>> = Mutex::new(BTreeMap::new());

pub(crate) type SharedSession = Arc<Mutex<Session>>;

/// Everything the commands share. Held behind an `Arc` so long work can run on a worker thread.
pub struct Shell {
    data_dir: PathBuf,
    library: Mutex<Library>,
    sessions: Mutex<HashMap<String, SharedSession>>,
    next_session: AtomicU64,
    pub(crate) dashboards: crate::dashboards::Registry,
    pub(crate) annotate: crate::annotate::Registry,
    pub(crate) decks: crate::slides::Decks,
    pub(crate) designs: crate::design::Designs,
    pub(crate) docs: crate::docs::DocSessions,
    pub(crate) sheets: crate::sheets::SheetSessions,
    memory: Arc<Ledger>,
}

fn locked<T>(mutex: &Mutex<T>) -> AppResult<MutexGuard<'_, T>> {
    mutex.lock().map_err(|_| AppError::internal())
}

impl Shell {
    /// Opens the shell on a per-user data folder, creating it when missing.
    pub fn new(data_dir: PathBuf) -> AppResult<Self> {
        let library = Library::open(&data_dir)?;
        Ok(Self {
            data_dir,
            library: Mutex::new(library),
            sessions: Mutex::new(HashMap::new()),
            next_session: AtomicU64::new(1),
            dashboards: Default::default(),
            annotate: crate::annotate::Registry::default(),
            decks: crate::slides::new_decks(),
            designs: crate::design::new_designs(),
            docs: crate::docs::DocSessions::default(),
            sheets: crate::sheets::SheetSessions::default(),
            memory: Arc::new(Ledger::new(SESSION_MEMORY_BYTES)),
        })
    }

    /// The per-user folder, for Rust code only.
    pub(crate) fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub(crate) fn library(&self) -> AppResult<MutexGuard<'_, Library>> {
        locked(&self.library)
    }

    /// The folder of a listed project. An id that is not in the list is refused.
    pub(crate) fn root_of(&self, id: &ProjectId) -> AppResult<PathBuf> {
        Ok(self.library()?.project_path(id)?)
    }

    /// Opens a listed project without changing its place in the recent list.
    pub(crate) fn project(&self, id: &ProjectId) -> AppResult<Project> {
        Ok(Project::open_without_repair(&self.root_of(id)?)?)
    }

    /// Takes the editing lock of a folder the person opens, so a second window on it is refused with a
    /// plain message. The lock belongs to the process, not to a shell, and goes when the program stops.
    /// Reading commands and the AI server never call this.
    pub(crate) fn hold_folder(&self, folder: &Path) -> AppResult<()> {
        let key = folder.canonicalize().map_err(|_| AppError::not_found())?;
        let mut held = locked(&HELD_FOLDERS)?;
        if let Entry::Vacant(slot) = held.entry(key) {
            slot.insert(kh_store::lock::lock_folder(folder)?);
        }
        Ok(())
    }

    pub(crate) fn memory(&self) -> Arc<Ledger> {
        Arc::clone(&self.memory)
    }

    /// Adds a session and returns its id.
    pub(crate) fn add_session(&self, session: Session) -> AppResult<String> {
        let mut sessions = locked(&self.sessions)?;
        if sessions.len() >= MAX_SESSIONS {
            return Err(AppError::new(
                "clean-too-many-open",
                "Too many files are open for cleaning. Close one first.",
            ));
        }
        let id = format!("s{}", self.next_session.fetch_add(1, Ordering::Relaxed));
        sessions.insert(id.clone(), Arc::new(Mutex::new(session)));
        Ok(id)
    }

    /// The session behind an id, or not found.
    pub(crate) fn session(&self, id: &str) -> AppResult<SharedSession> {
        locked(&self.sessions)?
            .get(id)
            .cloned()
            .ok_or_else(AppError::not_found)
    }

    /// Drops a session and its table. Closing one that is not open is not an error.
    pub(crate) fn remove_session(&self, id: &str) -> AppResult<()> {
        locked(&self.sessions)?.remove(id);
        Ok(())
    }

    /// How many Clean sessions are open.
    pub fn open_sessions(&self) -> usize {
        self.sessions.lock().map_or(0, |s| s.len())
    }
}

pub(crate) fn lock_session(session: &SharedSession) -> AppResult<MutexGuard<'_, Session>> {
    locked(session)
}
