//! Docs sessions: one document model per open Markdown file, with undo, a crash journal, find and
//! replace, pictures and Word export. The screen edits the model; Markdown is only the file format.

use std::collections::HashMap;
use std::io::{self, BufWriter};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub use kh_docs::{
    Block, Document, FindMatch, FindOptions, LeftOut, MarkdownDropped, MarkdownDroppedKind,
    OutlineEntry, TemplateKind,
};
use kh_docs::{MAX_BLOCKS, MAX_MARKDOWN_BYTES, MAX_QUERY_CHARS};
use kh_store::{FileId, Project, ProjectId, SavedFile};
use serde::Serialize;

use crate::docs_files::{self as files, docs_failure, open_regular, stem_of};
use crate::docs_journal::{self as journal, Stamp};
use crate::error::{AppError, AppResult};
use crate::shell::Shell;

#[path = "docs_table.rs"]
pub(crate) mod docs_table;

pub use crate::docs_files::{
    DocKind, DocRow, ExportReport, ImportReport, PictureData, PictureRow, docs_create,
    docs_create_with_template, docs_import_word, docs_list, docs_picture_files,
};
pub use docs_table::{
    MAX_TABLE_INSERT_COLUMNS, MAX_TABLE_INSERT_ROWS, TableFileKind, TableFileRow, TableInsertBlock,
    TableSourceInfo, docs_table_files, docs_table_info,
};

/// Most documents open at once. Each holds its model and its undo copies in memory.
pub const MAX_DOC_SESSIONS: usize = 3;
/// Most undo steps kept per document.
pub const MAX_UNDO_STEPS: usize = 50;
/// Most memory the undo copies of one document may use, estimated from their text.
pub const MAX_UNDO_BYTES: usize = 64 * 1024 * 1024;
/// The journal is written at most this often while typing. `docs_checkpoint` writes it at once.
const JOURNAL_GAP: Duration = Duration::from_secs(2);
const SAVE_LABEL: &str = "edited";

type Shared = Arc<Mutex<DocSession>>;

/// The open documents. Held by the shell.
#[derive(Default)]
pub struct DocSessions {
    open: Mutex<HashMap<String, Shared>>,
    next: AtomicU64,
}

fn locked<T>(mutex: &Mutex<T>) -> AppResult<MutexGuard<'_, T>> {
    mutex.lock().map_err(|_| AppError::internal())
}

struct DocSession {
    project: Project,
    root: PathBuf,
    file: FileId,
    file_name: String,
    stamp: Stamp,
    doc: Document,
    undo: Vec<(Document, usize)>,
    redo: Vec<(Document, usize)>,
    dirty: bool,
    recovered: bool,
    journal_at: Option<Instant>,
    journal_stale: bool,
    /// A read-only session never reads, writes, sets aside or removes the recovery journal.
    read_only: bool,
    /// Markdown marks from the opened file that Docs cannot keep if a copy is saved.
    dropped_marks: Vec<MarkdownDropped>,
}

/// What the screen shows next to the page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocState {
    /// True when a change can be taken back.
    pub can_undo: bool,
    /// True when a taken back change can be put back.
    pub can_redo: bool,
    /// True when there are edits that are not saved in a file.
    pub dirty: bool,
    /// True when the text came from a crash journal and not from the file.
    pub recovered: bool,
    /// True when a recovery write was skipped and is still due. The screen asks for a checkpoint soon.
    pub journal_behind: bool,
    /// Words in the document.
    pub word_count: usize,
    /// The headings.
    pub outline: Vec<OutlineEntry>,
}

/// A newly opened document.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocSessionView {
    /// Id for every later call.
    pub session_id: String,
    /// The file's name.
    pub file_name: String,
    /// The text and structure.
    pub document: Document,
    /// Counts and undo state.
    pub state: DocState,
    /// True when a recovery file that did not match this file was kept aside, not deleted.
    pub recovery_kept_aside: bool,
    /// Markdown marks in the opened file that Docs cannot keep if a copy is saved.
    pub dropped_marks: Vec<MarkdownDropped>,
}

/// The document after a change. It is in the engine's canonical shape, which may differ a little
/// from what was sent: empty blocks go and neighbouring text with one style joins.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocChange {
    /// The text and structure.
    pub document: Document,
    /// Counts and undo state.
    pub state: DocState,
}

/// The answer to a replace.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceResult {
    /// How many matches were replaced.
    pub replaced: usize,
    /// The document afterwards.
    pub change: DocChange,
}

/// The answer to a save.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocSaved {
    /// The new version, beside the original.
    pub file: SavedFile,
    /// Counts and undo state.
    pub state: DocState,
}

fn text_bytes(spans: &[kh_docs::Span]) -> usize {
    spans
        .iter()
        .map(|s| s.text.len() + s.link.as_ref().map_or(0, String::len))
        .sum()
}

fn block_bytes(block: &Block) -> usize {
    const BLOCK_COST: usize = 32;
    BLOCK_COST
        + match block {
            Block::Heading { spans, .. } | Block::Paragraph { spans } => text_bytes(spans),
            Block::List { items, .. } => items
                .iter()
                .map(|i| {
                    BLOCK_COST
                        + text_bytes(&i.spans)
                        + i.children.iter().map(block_bytes).sum::<usize>()
                })
                .sum(),
            Block::Table { header, rows } => header
                .iter()
                .chain(rows.iter().flatten())
                .map(|c| BLOCK_COST + text_bytes(c))
                .sum(),
            Block::Picture { name, alt } => name.len() + alt.len(),
            Block::PageBreak => 0,
        }
}

fn approx_bytes(doc: &Document) -> usize {
    doc.blocks.iter().map(block_bytes).sum()
}

fn too_big() -> AppError {
    AppError::new(
        "docs-tooLarge",
        "This document is too big. Remove some of it and try again.",
    )
}

fn state_of(s: &DocSession) -> DocState {
    DocState {
        can_undo: !s.undo.is_empty(),
        can_redo: !s.redo.is_empty(),
        dirty: s.dirty,
        recovered: s.recovered,
        journal_behind: s.dirty && s.journal_stale && !s.read_only,
        word_count: kh_docs::word_count(&s.doc),
        outline: kh_docs::outline(&s.doc),
    }
}

fn change_of(s: &DocSession) -> DocChange {
    DocChange {
        document: s.doc.clone(),
        state: state_of(s),
    }
}

impl DocSession {
    fn journal_now(&mut self) -> AppResult<()> {
        if self.read_only {
            return Ok(());
        }
        journal::write(&self.root, &self.file, self.stamp, &self.doc)?;
        self.journal_at = Some(Instant::now());
        self.journal_stale = false;
        Ok(())
    }

    /// Writes the journal unless it was written a moment ago. A failure here must not lose the edit
    /// that was just made, so it only leaves the journal marked as behind.
    fn journal_soon(&mut self) {
        let due = self.journal_at.is_none_or(|t| t.elapsed() >= JOURNAL_GAP);
        if !due || self.journal_now().is_err() {
            self.journal_stale = true;
        }
    }

    fn trim_undo(&mut self) {
        let mut total: usize = self.undo.iter().map(|(_, n)| n).sum();
        while self.undo.len() > MAX_UNDO_STEPS || (total > MAX_UNDO_BYTES && !self.undo.is_empty())
        {
            total -= self.undo.remove(0).1;
        }
    }

    /// Makes `next` the document and keeps the old one for undo.
    fn commit(&mut self, next: Document) -> AppResult<()> {
        let next = next.normalized();
        let size = approx_bytes(&next);
        if next.blocks.len() > MAX_BLOCKS || size > MAX_MARKDOWN_BYTES {
            return Err(too_big());
        }
        if next == self.doc {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.doc, next);
        let before_size = approx_bytes(&before);
        self.undo.push((before, before_size));
        self.redo.clear();
        self.trim_undo();
        self.dirty = true;
        self.journal_soon();
        Ok(())
    }
}

impl DocSessions {
    /// Lists a session, or gives back the one already open on the same file: two would share one
    /// recovery journal and overwrite each other's unsaved work.
    fn add(&self, session: DocSession) -> AppResult<(String, Shared)> {
        let mut open = locked(&self.open)?;
        for (id, shared) in open.iter() {
            let other = locked(shared)?;
            if other.root == session.root && other.file == session.file {
                return Ok((id.clone(), Arc::clone(shared)));
            }
        }
        if open.len() >= MAX_DOC_SESSIONS {
            return Err(AppError::new(
                "too-many-open-docs",
                "Too many documents are open. Close one first.",
            ));
        }
        let id = format!("d{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        let shared = Arc::new(Mutex::new(session));
        open.insert(id.clone(), Arc::clone(&shared));
        Ok((id, shared))
    }

    fn get(&self, id: &str) -> AppResult<Shared> {
        locked(&self.open)?
            .get(id)
            .cloned()
            .ok_or_else(AppError::not_found)
    }

    /// How many documents are open.
    pub fn count(&self) -> usize {
        self.open.lock().map_or(0, |o| o.len())
    }
}

fn with_session<T>(
    shell: &Shell,
    id: &str,
    work: impl FnOnce(&mut DocSession) -> AppResult<T>,
) -> AppResult<T> {
    let shared = shell.docs.get(id)?;
    let mut session = locked(&shared)?;
    work(&mut session)
}

fn read_document(
    project: &Project,
    file: &FileId,
) -> AppResult<(Document, Vec<MarkdownDropped>, Stamp)> {
    let (reader, _) = open_regular(project, file)?;
    let read = kh_docs::read_markdown_report(reader).map_err(|e| docs_failure(&e))?;
    Ok((
        read.document,
        read.dropped,
        Stamp::of(&project.file_path(file)?)?,
    ))
}

/// Opens a Markdown document. Edits left by a crash are offered back, and `state.recovered` says so.
pub fn docs_open(shell: &Shell, project: &ProjectId, file: &FileId) -> AppResult<DocSessionView> {
    open_session(shell, project, file, false)
}

/// Opens a Markdown document as it is on disk, for the AI server. Any recovery journal the window left is
/// not read, set aside, written or removed, and the session never writes one.
pub fn docs_open_read_only(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
) -> AppResult<DocSessionView> {
    open_session(shell, project, file, true)
}

fn open_session(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
    read_only: bool,
) -> AppResult<DocSessionView> {
    let root = shell.root_of(project)?.canonicalize()?;
    let project = shell.project(project)?;
    let file_name = project.display_name(file)?;
    let is_md = std::path::Path::new(&file_name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"));
    if !is_md {
        return Err(AppError::new(
            "not-a-document",
            "Docs opens Markdown files. For a Word file, import it first.",
        ));
    }
    let (doc, dropped_marks, stamp) = read_document(&project, file)?;
    let (kept, set_aside) = if read_only {
        (None, false)
    } else {
        journal::recover(&root, file, stamp)
    };
    let (doc, recovered) = match kept {
        Some(saved) => (saved, true),
        None => (doc, false),
    };
    let session = DocSession {
        project,
        root,
        file: file.clone(),
        file_name: file_name.clone(),
        stamp,
        doc,
        undo: Vec::new(),
        redo: Vec::new(),
        dirty: recovered,
        recovered,
        journal_at: None,
        journal_stale: false,
        read_only,
        dropped_marks,
    };
    let (session_id, shared) = shell.docs.add(session)?;
    let session = locked(&shared)?;
    Ok(DocSessionView {
        session_id,
        file_name: session.file_name.clone(),
        document: session.doc.clone(),
        state: state_of(&session),
        recovery_kept_aside: set_aside,
        dropped_marks: session.dropped_marks.clone(),
    })
}

/// Closes a document. Unsaved edits stay in the journal so the next open can offer them back.
/// When that last journal write fails the document stays open and the error is returned, so the
/// edits are not dropped without the person knowing.
pub fn docs_close(shell: &Shell, id: &str) -> AppResult<()> {
    let shared = locked(&shell.docs.open)?.get(id).cloned();
    let Some(shared) = shared else {
        return Ok(());
    };
    {
        let mut s = locked(&shared)?;
        if s.dirty && s.journal_stale {
            s.journal_now().map_err(|_| journal_failed())?;
        }
        if !s.dirty && !s.read_only {
            journal::remove(&s.root, &s.file);
        }
    }
    locked(&shell.docs.open)?.remove(id);
    Ok(())
}

fn journal_failed() -> AppError {
    AppError::new(
        "journal-failed",
        "Your latest changes could not be kept for recovery, so the document was left open. Save it, or free some space and try again.",
    )
}

/// Writes the journal of every open document that is behind, for when the window is closing.
/// Returns the names of documents whose changes could not be kept.
pub fn docs_flush_all(shell: &Shell) -> Vec<String> {
    // A document that cannot even be looked at counts as not kept, so the window stays open.
    let unreachable = || "an open document".to_owned();
    let sessions: Vec<Shared> = match locked(&shell.docs.open) {
        Ok(map) => map.values().cloned().collect(),
        Err(_) => return vec![unreachable()],
    };
    let mut failed = Vec::new();
    for shared in sessions {
        let Ok(mut s) = locked(&shared) else {
            failed.push(unreachable());
            continue;
        };
        if s.dirty && s.journal_stale && s.journal_now().is_err() {
            failed.push(s.file_name.clone());
        }
    }
    failed
}

/// Replaces the document with what the screen has. Returns the document in canonical shape.
pub fn docs_set(shell: &Shell, id: &str, document: Document) -> AppResult<DocChange> {
    with_session(shell, id, |s| {
        s.commit(document)?;
        Ok(change_of(s))
    })
}

/// Writes the journal now, so a crash loses nothing since the last edit.
pub fn docs_checkpoint(shell: &Shell, id: &str) -> AppResult<()> {
    with_session(shell, id, |s| {
        if s.dirty && s.journal_stale {
            s.journal_now()?;
        }
        Ok(())
    })
}

/// Takes back the last change.
pub fn docs_undo(shell: &Shell, id: &str) -> AppResult<DocChange> {
    with_session(shell, id, |s| {
        if let Some((before, _)) = s.undo.pop() {
            let now = std::mem::replace(&mut s.doc, before);
            let size = approx_bytes(&now);
            s.redo.push((now, size));
            s.dirty = true;
            s.journal_soon();
        }
        Ok(change_of(s))
    })
}

/// Puts back a change that was taken back.
pub fn docs_redo(shell: &Shell, id: &str) -> AppResult<DocChange> {
    with_session(shell, id, |s| {
        if let Some((after, _)) = s.redo.pop() {
            let now = std::mem::replace(&mut s.doc, after);
            let size = approx_bytes(&now);
            s.undo.push((now, size));
            s.trim_undo();
            s.dirty = true;
            s.journal_soon();
        }
        Ok(change_of(s))
    })
}

/// Throws away unsaved edits and the journal, and shows the saved file again.
pub fn docs_discard_changes(shell: &Shell, id: &str) -> AppResult<DocChange> {
    with_session(shell, id, |s| {
        let (doc, dropped_marks, stamp) = read_document(&s.project, &s.file)?;
        journal::remove(&s.root, &s.file);
        s.doc = doc;
        s.dropped_marks = dropped_marks;
        s.stamp = stamp;
        s.undo.clear();
        s.redo.clear();
        s.dirty = false;
        s.recovered = false;
        s.journal_stale = false;
        Ok(change_of(s))
    })
}

/// Saves a new version beside the file. The file that was opened is never changed.
pub fn docs_save(shell: &Shell, id: &str) -> AppResult<DocSaved> {
    with_session(shell, id, |s| {
        let doc = s.doc.normalized();
        let file = s.project.save_beside(&s.file, SAVE_LABEL, |f| {
            let mut out = BufWriter::new(f);
            kh_docs::write_markdown(&doc, &mut out).map_err(io::Error::other)?;
            out.into_inner().map_err(io::Error::from)?;
            Ok(())
        })?;
        s.dirty = false;
        s.recovered = false;
        s.journal_stale = false;
        journal::remove(&s.root, &s.file);
        Ok(DocSaved {
            file,
            state: state_of(s),
        })
    })
}

fn check_query(query: &str) -> AppResult<()> {
    if query.chars().count() > MAX_QUERY_CHARS {
        return Err(AppError::new(
            "query-too-long",
            "The text to find is too long.",
        ));
    }
    Ok(())
}

/// Every place the text is found, at most 10,000.
pub fn docs_find(
    shell: &Shell,
    id: &str,
    query: &str,
    options: FindOptions,
) -> AppResult<Vec<FindMatch>> {
    check_query(query)?;
    with_session(shell, id, |s| Ok(kh_docs::find_all(&s.doc, query, options)))
}

fn replace_with(
    shell: &Shell,
    id: &str,
    query: &str,
    with: &str,
    run: impl FnOnce(&mut Document) -> usize,
) -> AppResult<ReplaceResult> {
    check_query(query)?;
    check_query(with)?;
    with_session(shell, id, |s| {
        let mut next = s.doc.clone();
        let replaced = run(&mut next);
        if replaced > 0 {
            s.commit(next)?;
        }
        Ok(ReplaceResult {
            replaced,
            change: change_of(s),
        })
    })
}

/// Replaces every match.
pub fn docs_replace_all(
    shell: &Shell,
    id: &str,
    query: &str,
    with: &str,
    options: FindOptions,
) -> AppResult<ReplaceResult> {
    replace_with(shell, id, query, with, |doc| {
        kh_docs::replace_all(doc, query, with, options)
    })
}

/// Replaces the match with this ordinal, counting from 0 as `docs_find` lists them.
pub fn docs_replace_one(
    shell: &Shell,
    id: &str,
    query: &str,
    with: &str,
    options: FindOptions,
    ordinal: usize,
) -> AppResult<ReplaceResult> {
    replace_with(shell, id, query, with, |doc| {
        usize::from(kh_docs::replace_one(doc, query, with, options, ordinal))
    })
}

/// A Docs table block copied from a CSV or Excel file of the project. Put it in the model with `docs_set`.
pub fn docs_table_from_file(
    shell: &Shell,
    id: &str,
    file: &FileId,
    sheet: Option<&str>,
    columns: &[usize],
) -> AppResult<TableInsertBlock> {
    with_session(shell, id, |s| {
        docs_table::table_block(&s.project, file, sheet, columns)
    })
}

/// A picture block for a picture file of the project. Insert it into the model with `docs_set`.
pub fn docs_picture(shell: &Shell, id: &str, file: &FileId, alt: &str) -> AppResult<Block> {
    with_session(shell, id, |s| {
        files::picture_block(&s.project, &s.root, file, alt)
    })
}

/// A picture of the document, ready to draw, by the name its block holds.
pub fn docs_picture_data(shell: &Shell, id: &str, name: &str) -> AppResult<PictureData> {
    with_session(shell, id, |s| files::picture_data(&s.project, name))
}

/// Writes the document as a new Word file beside it, with its pictures. Nothing is replaced.
pub fn docs_export_word(shell: &Shell, id: &str) -> AppResult<ExportReport> {
    with_session(shell, id, |s| {
        let doc = s.doc.normalized();
        let project = &s.project;
        let source = |name: &str| files::read_picture(project, name, kh_docs::MAX_PICTURE_BYTES);
        let mut skipped = Vec::new();
        let file =
            files::write_new_numbered(project, &s.root, &stem_of(&s.file_name), "docx", |f| {
                let mut out = BufWriter::new(f);
                let report =
                    kh_docs::write_docx(&doc, &source, &mut out).map_err(io::Error::other)?;
                out.into_inner().map_err(io::Error::from)?;
                skipped = report.skipped_pictures;
                Ok(())
            })?;
        Ok(ExportReport {
            file,
            skipped_pictures: skipped,
        })
    })
}
