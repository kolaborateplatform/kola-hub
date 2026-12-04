//! Slides sessions: one open deck each, with undo, a crash journal and saving beside the original.

use std::io::Write;
use std::path::{Path, PathBuf};

use kh_slides::{
    Command, Deck, Editor, MAX_DECK_JSON_BYTES, MAX_PICTURE_ID_CHARS, MAX_TITLE_CHARS,
    MAX_TOTAL_PICTURE_BYTES, PictureRef, Pictures, Slide, SlidesError, fit_slide, write_pptx,
};
#[cfg(test)]
use kh_store::names::WORK_DIR;
use kh_store::{FileId, Project, ProjectId, SavedFile};
use serde::Serialize;

use crate::docs_files::{PictureData, base64};
use crate::docs_journal::Stamp;
use crate::error::{AppError, AppResult};
use crate::shell::Shell;
use crate::tool_files::{
    self, AdmitRules, Open, PictureBook, bad_picture, has_extension, list_files, load_picture,
    locked, mime_of, name_stem, picture_rows, project_root, read_picture_bytes, write_new_file,
};
pub use crate::tool_files::{MAX_PICTURES, PictureInfo, PictureRow};

/// Most decks open at once. Each keeps its undo history of whole decks in memory.
pub const MAX_DECKS: usize = 3;
const DECK_EXTENSION: &str = "khslides";
const EXPORT_EXTENSION: &str = "pptx";
const SAVE_LABEL: &str = "saved";
const JOURNAL_DIR: &str = "slides-journal";
const DEFAULT_NAME: &str = "Presentation";
const ADMIT_RULES: AdmitRules = AdmitRules {
    noun: "presentation",
    remedy: "take one off a slide",
    too_much_code: "too-much-picture-data",
};

/// The open decks of the shell.
pub(crate) type Decks = Open<DeckSession>;

pub(crate) fn new_decks() -> Decks {
    Open::new("d", MAX_DECKS, "presentation")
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
    pictures: PictureBook,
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
        SlidesError::BadPicture(why) => return bad_picture(why),
        SlidesError::BadPptx(why) => (
            "pptx-unreadable",
            format!("This PowerPoint file cannot be opened: {why}."),
        ),
        SlidesError::Write(_) => ("io", "The file could not be written.".to_owned()),
    };
    AppError::new(code, message)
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

#[cfg(test)]
fn journal_path(root: &Path, file: &FileId) -> PathBuf {
    tool_files::journal_path(root, JOURNAL_DIR, file)
}

/// The safety copy made for this very version of the file, see `tool_files::read_journal`.
fn read_journal(root: &Path, file: &FileId, stamp: Stamp) -> (Option<Deck>, bool) {
    tool_files::read_journal(
        root,
        JOURNAL_DIR,
        file,
        stamp,
        MAX_DECK_JSON_BYTES,
        |bytes| Deck::from_json(bytes).ok(),
    )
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
        let ids = picture_ids(self.editor.deck());
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        self.pictures.refresh(&self.project, &ids);
    }

    fn state(&self) -> DeckState {
        let deck = self.editor.deck();
        let used = picture_ids(deck);
        let pictures = self
            .pictures
            .listed(&used.iter().map(String::as_str).collect::<Vec<_>>());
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
                            .is_some_and(|p| !self.pictures.has(&p.id)),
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
            tool_files::write_journal(&self.root, JOURNAL_DIR, &self.file, &self.stamp, &bytes)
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
        self.journal_failed = !tool_files::forget_journal(&self.root, JOURNAL_DIR, &self.file);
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
    picture_rows(shell, project)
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
        &name_stem(title, DEFAULT_NAME),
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
        pictures: PictureBook::default(),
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
    let Some(decks) = shell.decks.all() else {
        return vec!["an open presentation".to_owned()];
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
        let mime = mime_of(info);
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
        let used = picture_ids(s.editor.deck());
        let used: Vec<&str> = used.iter().map(String::as_str).collect();
        let picture = s.pictures.admit(&s.project, &used, &id, &ADMIT_RULES)?;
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
        s.pictures.remember(&id, &picture);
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

mod import;
pub use import::{PptxImportView, slides_import_pptx, slides_list_powerpoint};

mod chart;
pub use chart::{ChartAdded, ChartChoice, slides_add_chart, slides_dashboard_charts};

#[cfg(test)]
mod chart_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
pub(crate) mod tests;
