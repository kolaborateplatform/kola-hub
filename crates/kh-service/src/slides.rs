//! Slides sessions: one open deck each, with undo, a crash journal and saving beside the original.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use kh_slides::{
    Command, Deck, Editor, MAX_DECK_JSON_BYTES, MAX_PICTURE_BYTES, MAX_PICTURE_ID_CHARS,
    MAX_TITLE_CHARS, MAX_TOTAL_PICTURE_BYTES, Picture, PictureKind, PictureRef, Pictures, Slide,
    SlidesError, fit_slide, write_pptx,
};
use kh_store::atomic::write_new;
use kh_store::work_file::{read_here, set_aside, write_here};

use crate::docs_journal::Stamp;
use kh_store::names::{WORK_DIR, clean_single};
use kh_store::{FileId, Project, ProjectId, SavedFile};
use serde::Serialize;

use crate::docs_files::{PictureData, base64};
use crate::error::{AppError, AppResult};
use crate::shell::Shell;

/// Most decks open at once. Each keeps its undo history of whole decks in memory.
pub const MAX_DECKS: usize = 3;
/// Most different pictures one deck may use.
pub const MAX_PICTURES: usize = 50;
/// Most files listed, so a huge folder cannot flood the window.
const MAX_LISTED: usize = 10_000;
/// Longest start of a file name taken from a deck title, in characters.
const MAX_NAME_CHARS: usize = 60;
const MAX_NAME_TRIES: u32 = 1000;
const DECK_EXTENSION: &str = "khslides";
const EXPORT_EXTENSION: &str = "pptx";
const SAVE_LABEL: &str = "saved";
const JOURNAL_DIR: &str = "slides-journal";
const DEFAULT_NAME: &str = "Presentation";
const PICTURE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

type SharedDeck = Arc<Mutex<DeckSession>>;

struct Entry {
    root: PathBuf,
    file: FileId,
    deck: SharedDeck,
}

/// The open decks of the shell.
#[derive(Default)]
pub(crate) struct Decks {
    open: Mutex<HashMap<String, Entry>>,
    next: AtomicU64,
}

fn locked<T>(mutex: &Mutex<T>) -> AppResult<MutexGuard<'_, T>> {
    mutex.lock().map_err(|_| AppError::internal())
}

impl Decks {
    fn room_for(&self, root: &Path, file: &FileId) -> AppResult<()> {
        let open = locked(&self.open)?;
        if open.values().any(|e| e.root == root && e.file == *file) {
            return Err(AppError::new(
                "already-open",
                "This presentation is already open. Close it first.",
            ));
        }
        if open.len() >= MAX_DECKS {
            return Err(AppError::new(
                "too-many-open",
                "Too many presentations are open. Close one first.",
            ));
        }
        Ok(())
    }

    fn add(&self, root: PathBuf, file: FileId, session: DeckSession) -> AppResult<String> {
        self.room_for(&root, &file)?;
        let mut open = locked(&self.open)?;
        let id = format!("d{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        let deck = Arc::new(Mutex::new(session));
        open.insert(id.clone(), Entry { root, file, deck });
        Ok(id)
    }

    fn get(&self, id: &str) -> AppResult<SharedDeck> {
        locked(&self.open)?
            .get(id)
            .map(|e| Arc::clone(&e.deck))
            .ok_or_else(AppError::not_found)
    }

    fn remove(&self, id: &str) -> AppResult<()> {
        locked(&self.open)?.remove(id);
        Ok(())
    }

    /// How many decks are open.
    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.open.lock().map_or(0, |o| o.len())
    }
}

/// A picture the deck uses, as far as the file could be read.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureInfo {
    /// The id slides name it by: the id of the project file it comes from.
    pub id: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `png` or `jpeg`.
    pub kind: &'static str,
}

/// One open deck.
pub struct DeckSession {
    project: Project,
    root: PathBuf,
    file: FileId,
    file_name: String,
    /// The file as it was opened, so a safety copy made for another version is never offered.
    stamp: Stamp,
    editor: Editor,
    pictures: HashMap<String, PictureInfo>,
    /// Picture ids that could not be used, so they are not read again on every change.
    unusable: HashSet<String>,
    dirty: bool,
    journal_failed: bool,
    /// A read-only session never reads, writes, sets aside or removes the safety copy.
    read_only: bool,
}

/// How a slide's text fits.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FitView {
    /// Title size in points.
    pub title_pt: u32,
    /// Body, subtitle or table size in points, 0 when the layout has none.
    pub body_pt: u32,
    /// True when the text is too long even at the smallest size.
    pub overflow: bool,
}

/// A slide with what the screens need to draw it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlideView {
    /// The slide's content.
    pub slide: Slide,
    /// Text sizes and overflow.
    pub fit: FitView,
    /// True when a picture is named but its file cannot be used now.
    pub picture_missing: bool,
}

/// Everything the interface needs to draw the deck.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckState {
    /// The deck title.
    pub title: String,
    /// The slides in order.
    pub slides: Vec<SlideView>,
    /// True when a change can be taken back.
    pub can_undo: bool,
    /// True when a taken back change can be put back.
    pub can_redo: bool,
    /// True when there are changes that are not saved to a file yet.
    pub unsaved: bool,
    /// True when the safety copy could not be written. The interface should say so.
    pub journal_failed: bool,
    /// The pictures in use that could be read.
    pub pictures: Vec<PictureInfo>,
}

/// A newly opened deck.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckOpened {
    /// Id for every later call.
    pub session_id: String,
    /// The file's name.
    pub file_name: String,
    /// True when unsaved changes from an earlier crash were brought back.
    pub recovered: bool,
    /// True when a safety copy that did not match this file was kept aside, not deleted.
    pub recovery_kept_aside: bool,
    /// The deck.
    pub state: DeckState,
}

/// A deck file in a project.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckRow {
    /// Id to open it by.
    pub id: FileId,
    /// The file's name.
    pub name: String,
    /// Size in bytes.
    pub size_bytes: u64,
}

/// A picture file in a project.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureRow {
    /// Id to add it by.
    pub id: FileId,
    /// The file's name.
    pub name: String,
    /// Size in bytes.
    pub size_bytes: u64,
}

/// What an export wrote.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportView {
    /// The new PowerPoint file.
    pub file: SavedFile,
    /// Slides in it.
    pub slides: usize,
    /// Picture slides that got their picture.
    pub pictures_placed: usize,
    /// Picture slides left empty because the picture could not be used.
    pub pictures_missing: usize,
    /// Slide numbers, from 0, whose text is too long even at the smallest size.
    pub overflowing: Vec<usize>,
}

fn deck_failure(error: SlidesError) -> AppError {
    let (code, message) = match &error {
        SlidesError::OverLimit { .. } => ("too-big", format!("That is too much: {error}.")),
        SlidesError::NoSlides => (
            "last-slide",
            "A presentation needs at least one slide.".to_owned(),
        ),
        SlidesError::NoSuchSlide(_) => ("no-such-slide", "That slide does not exist.".to_owned()),
        SlidesError::DuplicateId => (
            "deck-damaged",
            "This presentation file is damaged.".to_owned(),
        ),
        SlidesError::NewerVersion(_) => (
            "newer-version",
            "This presentation was made by a newer version of Kola Hub.".to_owned(),
        ),
        SlidesError::Unreadable(_) => (
            "deck-unreadable",
            "This file cannot be opened as a presentation.".to_owned(),
        ),
        SlidesError::BadPicture(why) => (
            "bad-picture",
            format!("This picture cannot be used: {why}."),
        ),
        SlidesError::Write(_) => ("io", "The file could not be written.".to_owned()),
    };
    AppError::new(code, message)
}

fn has_extension(name: &str, wanted: &[&str]) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| wanted.iter().any(|w| e.eq_ignore_ascii_case(w)))
}

fn deck_json(deck: &Deck) -> AppResult<Vec<u8>> {
    let mut bytes = Vec::new();
    deck.to_json(&mut bytes).map_err(deck_failure)?;
    if bytes.len() > MAX_DECK_JSON_BYTES {
        return Err(deck_failure(SlidesError::OverLimit {
            what: "the saved deck size in bytes",
            limit: MAX_DECK_JSON_BYTES,
        }));
    }
    Ok(bytes)
}

fn journal_path(root: &Path, file: &FileId) -> PathBuf {
    root.join(WORK_DIR)
        .join(JOURNAL_DIR)
        .join(format!("{}.json", file.as_str()))
}

/// The journal folder, made when missing. A link in its place is refused.
fn journal_dir(root: &Path) -> io::Result<PathBuf> {
    let dir = root.join(WORK_DIR).join(JOURNAL_DIR);
    match fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => Ok(dir),
        Ok(_) => Err(io::Error::other("the safety folder is not a folder")),
        Err(_) => fs::create_dir(&dir).map(|()| dir),
    }
}

/// The safety copy made for this very version of the file. One that does not fit, or is in the older
/// format without a stamp, is put aside under a `.old` name and the second value says so.
fn read_journal(root: &Path, file: &FileId, stamp: Stamp) -> (Option<Deck>, bool) {
    let path = journal_path(root, file);
    if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
        return (None, false);
    }
    let deck = read_here(&path, MAX_DECK_JSON_BYTES as u64 + 1024)
        .ok()
        .and_then(|bytes| {
            let split = bytes.iter().position(|b| *b == b'\n')?;
            let made_for: Stamp = serde_json::from_slice(&bytes[..split]).ok()?;
            (made_for == stamp).then_some(())?;
            Deck::from_json(&bytes[split + 1..]).ok()
        });
    if deck.is_some() {
        return (deck, false);
    }
    (None, set_aside(&path).is_ok())
}

fn file_id_of(text: &str) -> AppResult<FileId> {
    serde_json::from_value(serde_json::Value::String(text.to_owned()))
        .map_err(|_| AppError::not_found())
}

/// The bytes of a project picture file, read up to the size limit plus one so the engine can refuse a big one.
fn read_picture_bytes(project: &Project, id: &str) -> AppResult<(Vec<u8>, usize)> {
    let file = file_id_of(id)?;
    let mut bytes = Vec::new();
    project
        .open_file(&file)?
        .take(MAX_PICTURE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    let len = bytes.len();
    Ok((bytes, len))
}

/// The checked picture and its size in bytes.
fn load_picture(project: &Project, id: &str) -> AppResult<(Picture, usize)> {
    let (bytes, len) = read_picture_bytes(project, id)?;
    Ok((Picture::new(bytes).map_err(deck_failure)?, len))
}

/// Bytes of the pictures the deck uses now, leaving out `except`. A picture that cannot be read counts as zero,
/// as it does at export.
fn deck_picture_bytes(s: &DeckSession, except: &str) -> usize {
    picture_ids(s.editor.deck())
        .iter()
        .filter(|id| id.as_str() != except)
        .filter_map(|id| {
            let file = file_id_of(id).ok()?;
            let len = s.project.open_file(&file).ok()?.metadata().ok()?.len();
            Some(usize::try_from(len).unwrap_or(usize::MAX))
        })
        .fold(0usize, usize::saturating_add)
}

fn picture_info(id: &str, picture: &Picture) -> PictureInfo {
    PictureInfo {
        id: id.to_owned(),
        width: picture.width(),
        height: picture.height(),
        kind: match picture.kind() {
            PictureKind::Png => "png",
            PictureKind::Jpeg => "jpeg",
        },
    }
}

fn picture_ids(deck: &Deck) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for slide in &deck.slides {
        if let Some(p) = &slide.picture
            && !p.id.is_empty()
            && !ids.contains(&p.id)
        {
            ids.push(p.id.clone());
        }
    }
    ids
}

impl DeckSession {
    /// Reads every picture the deck names that has not been looked at yet.
    fn refresh_pictures(&mut self) {
        for id in picture_ids(self.editor.deck()) {
            let known = self.pictures.contains_key(&id) || self.unusable.contains(&id);
            if known {
                continue;
            }
            let loaded = (self.pictures.len() < MAX_PICTURES)
                .then(|| load_picture(&self.project, &id).ok())
                .flatten()
                .map(|(picture, _)| picture);
            match loaded {
                Some(picture) => {
                    let info = picture_info(&id, &picture);
                    self.pictures.insert(id, info);
                }
                None => {
                    self.unusable.insert(id);
                }
            }
        }
    }

    fn state(&self) -> DeckState {
        let deck = self.editor.deck();
        let used = picture_ids(deck);
        let mut pictures: Vec<PictureInfo> = used
            .iter()
            .filter_map(|id| self.pictures.get(id).cloned())
            .collect();
        pictures.sort_by(|a, b| a.id.cmp(&b.id));
        DeckState {
            title: deck.title.clone(),
            slides: deck
                .slides
                .iter()
                .map(|slide| {
                    let fit = fit_slide(slide);
                    SlideView {
                        picture_missing: slide
                            .picture
                            .as_ref()
                            .is_some_and(|p| !self.pictures.contains_key(&p.id)),
                        fit: FitView {
                            title_pt: fit.title_pt,
                            body_pt: fit.body_pt,
                            overflow: fit.overflow,
                        },
                        slide: slide.clone(),
                    }
                })
                .collect(),
            can_undo: self.editor.can_undo(),
            can_redo: self.editor.can_redo(),
            unsaved: self.dirty,
            journal_failed: self.journal_failed,
            pictures,
        }
    }

    /// Writes the safety copy. A failure is shown to the person, not hidden, but does not undo the edit.
    fn write_journal(&mut self) {
        if self.read_only {
            return;
        }
        let result = deck_json(self.editor.deck()).and_then(|bytes| {
            let dir = journal_dir(&self.root)?;
            let mut text = serde_json::to_vec(&self.stamp).map_err(|_| AppError::internal())?;
            text.push(b'\n');
            text.extend_from_slice(&bytes);
            write_here(&dir.join(format!("{}.json", self.file.as_str())), &text)?;
            Ok(())
        });
        self.journal_failed = result.is_err();
    }

    fn changed(&mut self) -> DeckState {
        self.dirty = true;
        self.refresh_pictures();
        self.write_journal();
        self.state()
    }

    fn forget_journal(&mut self) {
        if self.read_only {
            return;
        }
        // A journal that cannot be removed would offer old changes next time, so say so.
        let gone = match fs::remove_file(journal_path(&self.root, &self.file)) {
            Ok(()) => true,
            Err(e) => e.kind() == io::ErrorKind::NotFound,
        };
        self.journal_failed = !gone;
    }
}

fn with_deck<T>(
    shell: &Shell,
    id: &str,
    run: impl FnOnce(&mut DeckSession) -> AppResult<T>,
) -> AppResult<T> {
    let shared = shell.decks.get(id)?;
    let mut session = locked(&shared)?;
    run(&mut session)
}

/// Decks at the top of the project folder.
pub fn slides_list(shell: &Shell, project: &ProjectId) -> AppResult<Vec<DeckRow>> {
    let mut rows: Vec<DeckRow> = list_files(shell, project, &[DECK_EXTENSION])?
        .into_iter()
        .map(|(id, name, size_bytes)| DeckRow {
            id,
            name,
            size_bytes,
        })
        .collect();
    rows.sort_by_key(|r| r.name.to_lowercase());
    Ok(rows)
}

/// Picture files (PNG and JPEG) at the top of the project folder.
pub fn slides_list_pictures(shell: &Shell, project: &ProjectId) -> AppResult<Vec<PictureRow>> {
    let mut rows: Vec<PictureRow> = list_files(shell, project, &PICTURE_EXTENSIONS)?
        .into_iter()
        .map(|(id, name, size_bytes)| PictureRow {
            id,
            name,
            size_bytes,
        })
        .collect();
    rows.sort_by_key(|r| r.name.to_lowercase());
    Ok(rows)
}

fn list_files(
    shell: &Shell,
    id: &ProjectId,
    extensions: &[&str],
) -> AppResult<Vec<(FileId, String, u64)>> {
    let root = shell.root_of(id)?;
    let project = Project::open_without_repair(&root)?;
    let mut found = Vec::new();
    for entry in fs::read_dir(&root)?.flatten() {
        if found.len() >= MAX_LISTED {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_file = entry.file_type().is_ok_and(|t| t.is_file());
        if !is_file || name.starts_with('.') || !has_extension(&name, extensions) {
            continue;
        }
        found.push((name, entry.metadata().map_or(0, |m| m.len())));
    }
    let names: Vec<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
    let ids = project.register_files(&names)?;
    let rows = found
        .into_iter()
        .zip(ids)
        .filter_map(|((name, size), file)| file.map(|file| (file, name, size)))
        .collect();
    Ok(rows)
}

/// A file name start from a title: letters, digits, spaces, dashes and underscores only.
fn name_stem(title: &str) -> String {
    let kept: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    let stem: String = words.join(" ").chars().take(MAX_NAME_CHARS).collect();
    let stem = stem.trim().to_owned();
    if stem.is_empty() {
        DEFAULT_NAME.to_owned()
    } else {
        stem
    }
}

/// The name of `path` under `root`, with `/` between folders, for registering it.
fn rel_name(root: &Path, path: &Path) -> AppResult<String> {
    let rel = path.strip_prefix(root).map_err(|_| AppError::internal())?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    Ok(parts.join("/"))
}

/// Writes a new file `stem.ext`, or `stem 2.ext` and so on, never over another file.
fn write_new_file(
    project: &Project,
    root: &Path,
    dir: &Path,
    stem: &str,
    extension: &str,
    bytes: &[u8],
) -> AppResult<SavedFile> {
    for n in 1..=MAX_NAME_TRIES {
        let name = if n == 1 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem} {n}.{extension}")
        };
        clean_single(&name)?;
        let path = dir.join(&name);
        if fs::symlink_metadata(&path).is_ok() {
            continue;
        }
        match write_new(&path, bytes) {
            Ok(()) => {
                let id = project.register_file(&rel_name(root, &path)?)?;
                return Ok(SavedFile { id, name });
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(AppError::new(
        "too-many-copies",
        "Too many files share that name. Move some away and try again.",
    ))
}

/// The folder as the store sees it, so names inside it can be registered.
fn project_root(shell: &Shell, project: &ProjectId) -> AppResult<PathBuf> {
    shell
        .root_of(project)?
        .canonicalize()
        .map_err(|_| AppError::not_found())
}

/// Makes a new deck file in the project folder, named after the title. Nothing is overwritten.
pub fn slides_create(shell: &Shell, project: &ProjectId, title: &str) -> AppResult<SavedFile> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::new(
            "bad-title",
            "Give the presentation a title of up to 120 letters.",
        ));
    }
    let root = project_root(shell, project)?;
    let opened = shell.project(project)?;
    let bytes = deck_json(&Deck::new(title))?;
    write_new_file(
        &opened,
        &root,
        &root,
        &name_stem(title),
        DECK_EXTENSION,
        &bytes,
    )
}

/// Opens a deck. Changes that were not saved before a crash are brought back.
pub fn slides_open(shell: &Shell, project: &ProjectId, file: &FileId) -> AppResult<DeckOpened> {
    open_deck(shell, project, file, false)
}

/// Opens a deck as it is on disk, for the AI server. A safety copy the window left is not read, set aside,
/// written or removed.
pub fn slides_open_read_only(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
) -> AppResult<DeckOpened> {
    open_deck(shell, project, file, true)
}

fn open_deck(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
    read_only: bool,
) -> AppResult<DeckOpened> {
    let opened = shell.project(project)?;
    let root = project_root(shell, project)?;
    let file_name = opened.display_name(file)?;
    if !has_extension(&file_name, &[DECK_EXTENSION]) {
        return Err(AppError::new(
            "not-a-deck",
            "This is not a Kola Hub presentation.",
        ));
    }
    shell.decks.room_for(&root, file)?;
    let saved = Deck::from_json(opened.open_file(file)?).map_err(deck_failure)?;
    let stamp = Stamp::of(&opened.file_path(file)?)?;
    let (kept, set_aside) = if read_only {
        (None, false)
    } else {
        read_journal(&root, file, stamp)
    };
    let (deck, recovered) = match kept {
        Some(kept) if kept != saved => (kept, true),
        _ => (saved, false),
    };
    let mut session = DeckSession {
        project: opened,
        root: root.clone(),
        file: file.clone(),
        file_name: file_name.clone(),
        stamp,
        editor: Editor::new(deck).map_err(deck_failure)?,
        pictures: HashMap::new(),
        unusable: HashSet::new(),
        dirty: recovered,
        journal_failed: false,
        read_only,
    };
    session.refresh_pictures();
    let state = session.state();
    let session_id = shell.decks.add(root, file.clone(), session)?;
    Ok(DeckOpened {
        session_id,
        file_name,
        recovered,
        recovery_kept_aside: set_aside,
        state,
    })
}

/// Closes a deck. Unsaved changes stay in the safety copy and come back the next time it is opened.
/// When the safety copy cannot be written and the deck has unsaved changes, the deck stays open and the error is
/// returned, so the changes are not dropped without the person knowing.
pub fn slides_close(shell: &Shell, session: &str) -> AppResult<()> {
    let Ok(deck) = shell.decks.get(session) else {
        return Ok(());
    };
    if !kept_for_recovery(&mut *locked(&deck)?) {
        return Err(AppError::new(
            "journal-failed",
            "Your latest changes could not be kept for recovery, so the presentation was left open. Save it, or free some space and try again.",
        ));
    }
    shell.decks.remove(session)
}

/// True when closing now loses nothing. A failed safety copy gets one more try first.
fn kept_for_recovery(s: &mut DeckSession) -> bool {
    if s.dirty && s.journal_failed {
        s.write_journal();
    }
    !(s.dirty && s.journal_failed)
}

/// For when the window is closing: the names of open decks whose changes cannot be kept.
pub fn slides_flush_all(shell: &Shell) -> Vec<String> {
    let decks: Vec<SharedDeck> = match locked(&shell.decks.open) {
        Ok(map) => map.values().map(|e| Arc::clone(&e.deck)).collect(),
        Err(_) => return vec!["an open presentation".to_owned()],
    };
    let mut failed = Vec::new();
    for deck in decks {
        match locked(&deck) {
            Ok(mut s) => {
                if !kept_for_recovery(&mut s) {
                    failed.push(s.file_name.clone());
                }
            }
            Err(_) => failed.push("an open presentation".to_owned()),
        }
    }
    failed
}

/// The deck as it is now.
pub fn slides_state(shell: &Shell, session: &str) -> AppResult<DeckState> {
    with_deck(shell, session, |s| Ok(s.state()))
}

/// The bytes of a picture the deck uses, so the screen can draw it. Only pictures the deck names can be asked
/// for, so this cannot be used to read other project files.
pub fn slides_picture_data(
    shell: &Shell,
    session: &str,
    picture: &FileId,
) -> AppResult<PictureData> {
    with_deck(shell, session, |s| {
        let picture = picture.as_str();
        let info = s.pictures.get(picture).ok_or_else(AppError::not_found)?;
        if !picture_ids(s.editor.deck()).iter().any(|id| id == picture) {
            return Err(AppError::not_found());
        }
        let mime = if info.kind == "jpeg" {
            "image/jpeg"
        } else {
            "image/png"
        };
        let (bytes, _) = read_picture_bytes(&s.project, picture)?;
        Ok(PictureData {
            mime,
            base64: base64(&bytes),
        })
    })
}

/// Makes one change. A refused change leaves the deck as it was.
pub fn slides_apply(shell: &Shell, session: &str, command: Command) -> AppResult<DeckState> {
    with_deck(shell, session, |s| {
        s.editor.apply(command).map_err(deck_failure)?;
        Ok(s.changed())
    })
}

/// Takes the last change back. Nothing to take back is not an error.
pub fn slides_undo(shell: &Shell, session: &str) -> AppResult<DeckState> {
    with_deck(shell, session, |s| {
        if !s.editor.undo() {
            return Ok(s.state());
        }
        Ok(s.changed())
    })
}

/// Puts back the change that undo took back.
pub fn slides_redo(shell: &Shell, session: &str) -> AppResult<DeckState> {
    with_deck(shell, session, |s| {
        if !s.editor.redo() {
            return Ok(s.state());
        }
        Ok(s.changed())
    })
}

/// Puts a picture from a project file on a slide and makes the slide a picture slide.
pub fn slides_add_picture(
    shell: &Shell,
    session: &str,
    index: usize,
    file: &FileId,
    alt: &str,
) -> AppResult<DeckState> {
    with_deck(shell, session, |s| {
        let id = file.as_str().to_owned();
        if id.chars().count() > MAX_PICTURE_ID_CHARS {
            return Err(AppError::not_found());
        }
        let (picture, len) = load_picture(&s.project, &id)?;
        let is_new = !s.pictures.contains_key(&id);
        if is_new && s.pictures.len() >= MAX_PICTURES {
            return Err(AppError::new(
                "too-many-pictures",
                "This presentation already uses as many pictures as it can hold.",
            ));
        }
        if is_new && deck_picture_bytes(s, &id) + len > MAX_TOTAL_PICTURE_BYTES {
            return Err(AppError::new(
                "too-much-picture-data",
                "That is too much: the pictures in one presentation, in bytes. Use smaller pictures or take one off a slide.",
            ));
        }
        let mut slide = s
            .editor
            .deck()
            .slides
            .get(index)
            .cloned()
            .ok_or_else(|| deck_failure(SlidesError::NoSuchSlide(index)))?;
        slide.layout = kh_slides::Layout::Picture;
        slide.picture = Some(PictureRef {
            id: id.clone(),
            alt: alt.trim().to_owned(),
        });
        s.editor
            .apply(Command::SetSlide { index, slide })
            .map_err(deck_failure)?;
        s.unusable.remove(&id);
        s.pictures.insert(id.clone(), picture_info(&id, &picture));
        Ok(s.changed())
    })
}

/// Saves the deck as a new version beside the one that was opened. The opened file is not touched.
pub fn slides_save(shell: &Shell, session: &str) -> AppResult<SavedFile> {
    with_deck(shell, session, |s| {
        let bytes = deck_json(s.editor.deck())?;
        let saved = s
            .project
            .save_beside(&s.file, SAVE_LABEL, |f| f.write_all(&bytes))?;
        s.dirty = false;
        s.forget_journal();
        Ok(saved)
    })
}

/// Writes the deck as a new PowerPoint file beside the one that was opened.
pub fn slides_export(shell: &Shell, session: &str) -> AppResult<ExportView> {
    with_deck(shell, session, |s| {
        let mut pictures = Pictures::new();
        let mut total = 0usize;
        for id in picture_ids(s.editor.deck()) {
            let Ok((picture, len)) = load_picture(&s.project, &id) else {
                continue;
            };
            total += len;
            if total > MAX_TOTAL_PICTURE_BYTES {
                return Err(deck_failure(SlidesError::OverLimit {
                    what: "the pictures in one presentation, in bytes",
                    limit: MAX_TOTAL_PICTURE_BYTES,
                }));
            }
            pictures.insert(id, picture);
        }
        let mut bytes = Vec::new();
        let report = write_pptx(s.editor.deck(), &pictures, &mut bytes).map_err(deck_failure)?;
        drop(pictures);
        let path = s.project.file_path(&s.file)?;
        let dir = path.parent().ok_or_else(AppError::internal)?;
        let stem = Path::new(&s.file_name).file_stem().map_or_else(
            || DEFAULT_NAME.to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let file = write_new_file(&s.project, &s.root, dir, &stem, EXPORT_EXTENSION, &bytes)?;
        Ok(ExportView {
            file,
            slides: report.slides,
            pictures_placed: report.pictures_placed,
            pictures_missing: report.pictures_missing,
            overflowing: report.overflowing,
        })
    })
}

mod chart;
pub use chart::{ChartAdded, ChartChoice, slides_add_chart, slides_dashboard_charts};

#[cfg(test)]
mod chart_tests;
#[cfg(test)]
pub(crate) mod tests;
