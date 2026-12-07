//! Posters sessions: one open design each, with undo, a crash journal and saving beside the original.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use kh_design::{
    Colour, Command, Design, DesignError, Editor, Item, ItemBody, MAX_ALT_CHARS,
    MAX_DESIGN_JSON_BYTES, MAX_PICTURE_ID_CHARS, MAX_SVG_FILE_BYTES, MAX_TITLE_CHARS, Page,
    PageSize, PictureAdjust, PictureFit, SvgSkipped, Template, import_svg,
};
use kh_slides::MAX_PICTURE_BYTES;
use kh_store::{FileId, Project, ProjectId, SavedFile};
use kh_trace::{MAX_SOURCE_PIXELS, MAX_SOURCE_SIDE, VectorizeError, trace_picture};
use serde::{Deserialize, Serialize};

use crate::docs_files::{PictureData, base64};
use crate::docs_journal::Stamp;
use crate::error::{AppError, AppResult};
use crate::shell::Shell;
use crate::tool_files::{
    self, AdmitRules, Open, PictureBook, bad_picture, decode_base64, has_extension, list_files,
    locked, mime_of, name_stem, picture_rows, project_root, read_picture_bytes, write_new_file,
};
pub use crate::tool_files::{PictureInfo, PictureRow};

mod pdf;
pub use kh_design::MAX_PDF_PAGE_SVG_BYTES;
pub use pdf::{design_pdf_begin, design_pdf_cancel, design_pdf_finish, design_pdf_page};

/// Most designs open at once. Each keeps its undo history of whole designs in memory.
pub const MAX_DESIGNS: usize = 3;
/// Most characters of picture text `design_save_picture` accepts: about 48 MiB of picture.
pub const MAX_PICTURE_BASE64_CHARS: usize = 64 << 20;
/// Most bytes of SVG text `design_save_svg` accepts: 64 MiB (fonts plus embedded pictures).
pub const MAX_SVG_BYTES: usize = 64 << 20;
/// Most columns and rows `design_table` returns, and the longest cell.
pub const MAX_TABLE_COLUMNS: usize = 50;
/// Most rows `design_table` returns.
pub const MAX_TABLE_ROWS: usize = 500;
/// Longest cell, in characters, `design_table` returns.
pub const MAX_TABLE_CELL_CHARS: usize = 300;
const DESIGN_EXTENSION: &str = "khdesign";
const DRAWING_EXTENSION: &str = "svg";
const DRAWING_NAME: &str = "Drawing";
const TOO_DETAILED: &str = "This picture has too much detail to turn into shapes. Try a simpler picture or the other tracing mode.";
const TRACED_NAME: &str = "Traced shapes";
/// Largest picture file `design_trace_picture` reads, in bytes.
const MAX_TRACE_FILE_BYTES: usize = MAX_PICTURE_BYTES;
const MAX_TRACE_FILE_MB: usize = MAX_TRACE_FILE_BYTES / (1024 * 1024);
const SAVE_LABEL: &str = "saved";
const JOURNAL_DIR: &str = "design-journal";
const DEFAULT_NAME: &str = "Design";
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
/// A new picture fills at most this share of the page, in percent.
const NEW_PICTURE_SHARE: i64 = 60;
const ADMIT_RULES: AdmitRules = AdmitRules {
    noun: "design",
    remedy: "take one off the page",
    too_much_code: "too-big",
};

/// The open designs of the shell.
pub(crate) type Designs = Open<DesignSession>;

pub(crate) fn new_designs() -> Designs {
    Open::new("g", MAX_DESIGNS, "design")
}

/// One open design.
pub struct DesignSession {
    project: Project,
    root: PathBuf,
    file: FileId,
    file_name: String,
    /// The file as it was opened, so a safety copy made for another version is never offered.
    stamp: Stamp,
    editor: Editor,
    /// The page the screen shows. Not part of the file and not an undo step.
    current: u32,
    pictures: PictureBook,
    dirty: bool,
    journal_failed: bool,
    /// A read-only session never reads, writes, sets aside or removes the safety copy.
    read_only: bool,
    /// The PDF being made, if any. Dropping it removes its working file.
    pdf: Option<pdf::PdfJob>,
}

/// An item with what the screens need to draw it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    /// The item.
    pub item: Item,
    /// True when a picture in the item, or in a group it holds, cannot be used now.
    pub picture_missing: bool,
}

/// Everything the interface needs to draw the design.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignState {
    /// The design title.
    pub title: String,
    /// The pages in order, for a page list.
    pub pages: Vec<PageView>,
    /// The id of the page shown, and the one `size`, `items` and the rest describe.
    pub page: u32,
    /// Ids of the items and pages the last change made, in the order made.
    pub created: Vec<u32>,
    /// The page size.
    pub size: kh_design::PageSize,
    /// True when the page is on its side.
    pub landscape: bool,
    /// The page colour.
    pub background: kh_design::Colour,
    /// Page width in tenths of a millimetre.
    pub width: i32,
    /// Page height in tenths of a millimetre.
    pub height: i32,
    /// The items, back to front.
    pub items: Vec<ItemView>,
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

/// One page in the page list.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageView {
    /// The page id.
    pub id: u32,
    /// The page name, empty when it has none.
    pub name: String,
    /// The page size.
    pub size: PageSize,
    /// True when the page is on its side.
    pub landscape: bool,
}

/// A newly opened design.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignOpened {
    /// Id for every later call.
    pub session_id: String,
    /// The file's name.
    pub file_name: String,
    /// True when unsaved changes from an earlier crash were brought back.
    pub recovered: bool,
    /// True when a safety copy that did not match this file was kept aside, not deleted.
    pub recovery_kept_aside: bool,
    /// The design.
    pub state: DesignState,
}

/// A design file in a project.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignRow {
    /// Id to open it by.
    pub id: FileId,
    /// The file's name.
    pub name: String,
    /// Size in bytes.
    pub size_bytes: u64,
}

/// The cells of a table file, for certificates made in bulk.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignTable {
    /// Column names.
    pub columns: Vec<String>,
    /// Up to [`MAX_TABLE_ROWS`] rows of text.
    pub rows: Vec<Vec<String>>,
    /// True when there was more than was returned.
    pub truncated: bool,
    /// Sheet names, empty for a CSV file.
    pub sheets: Vec<String>,
}

fn design_failure(error: DesignError) -> AppError {
    let (code, message) = match &error {
        DesignError::OverLimit { .. } | DesignError::OutOfRange { .. } => {
            ("too-big", format!("That is too much: {error}."))
        }
        DesignError::NoSuchItem(_) => ("no-such-item", "That item does not exist.".to_owned()),
        DesignError::NoSuchPage(_) => ("no-such-page", "That page does not exist.".to_owned()),
        DesignError::Locked(_) => (
            "locked",
            "That item is locked. Unlock it to change it.".to_owned(),
        ),
        DesignError::Invalid(_) => ("bad-command", "That change cannot be made.".to_owned()),
        DesignError::DuplicateId => ("design-damaged", "This design file is damaged.".to_owned()),
        DesignError::TooManyPictures(_) => (
            "too-many-pictures",
            "This design already uses as many pictures as it can hold.".to_owned(),
        ),
        DesignError::NewerVersion(_) => (
            "newer-version",
            "This design was made by a newer version of Kola Hub.".to_owned(),
        ),
        DesignError::Unreadable(_) => (
            "design-unreadable",
            "This file cannot be opened as a design.".to_owned(),
        ),
        DesignError::BadPage(_) => (
            "bad-picture",
            "A page of the PDF could not be used. Try again.".to_owned(),
        ),
        DesignError::UnsupportedText(chars) => (
            "unsupported-text",
            format!(
                "The PDF could not be saved because the text uses characters this font does not have: {chars}. Change or remove them, then try again."
            ),
        ),
        DesignError::BadSvg(why) => (
            "bad-drawing",
            format!("This drawing cannot be used: {why}."),
        ),
        DesignError::Write(_) => ("io", "The file could not be written.".to_owned()),
    };
    AppError::new(code, message)
}

/// A drawing (SVG file) that cannot be opened. A file over a limit is "too big or too detailed", not a
/// design over its limit.
fn svg_failure(error: DesignError) -> AppError {
    match error {
        DesignError::OverLimit { .. } | DesignError::OutOfRange { .. } => AppError::new(
            "bad-drawing",
            "This drawing is too big or too detailed to open. Try a simpler file.",
        ),
        other => design_failure(other),
    }
}

/// A picture that could not be traced, in plain words for non technical users.
fn trace_failure(error: VectorizeError) -> AppError {
    match error {
        VectorizeError::NotPngOrJpeg => AppError::new(
            "bad-trace",
            "Only PNG and JPEG pictures can be traced into shapes.",
        ),
        VectorizeError::ImageTooLarge { .. } => AppError::new(
            "bad-trace",
            format!(
                "This picture is too large to trace. Use a picture up to {MAX_SOURCE_SIDE} pixels on a side ({} million pixels).",
                MAX_SOURCE_PIXELS / 1_000_000
            ),
        ),
        VectorizeError::EmptyImage => AppError::new(
            "bad-trace",
            "Nothing was found to trace in this picture. Try a picture with clearer shapes or the other tracing mode.",
        ),
        VectorizeError::ImageDecode(_) => AppError::new(
            "bad-trace",
            "This picture could not be read. Use a valid PNG or JPEG file.",
        ),
        VectorizeError::TooDetailed => AppError::new("bad-trace", TOO_DETAILED),
        VectorizeError::NoThreads => AppError::internal(),
    }
}

/// A traced picture that produced too many shapes or none at all. Never blames an "SVG file".
fn trace_import_failure(error: DesignError) -> AppError {
    match error {
        DesignError::OverLimit { .. } | DesignError::OutOfRange { .. } => {
            AppError::new("bad-trace", TOO_DETAILED)
        }
        DesignError::BadSvg(why) if why.contains("nothing") => AppError::new(
            "bad-trace",
            "Nothing was found to trace in this picture. Try a picture with clearer shapes or the other tracing mode.",
        ),
        _ => AppError::new(
            "bad-trace",
            "This picture could not be turned into shapes. Try a simpler picture.",
        ),
    }
}

/// A file that parses but holds a value that is not allowed is a bad design, not a bad command.
fn load_failure(error: DesignError) -> AppError {
    match error {
        DesignError::Invalid(_) => AppError::new("bad-design", "This design file is not valid."),
        other => design_failure(other),
    }
}

fn design_json(design: &Design) -> AppResult<Vec<u8>> {
    let mut bytes = Vec::new();
    design.to_json(&mut bytes).map_err(design_failure)?;
    if bytes.len() > MAX_DESIGN_JSON_BYTES {
        return Err(design_failure(DesignError::OverLimit {
            what: "the saved design size in bytes",
            limit: MAX_DESIGN_JSON_BYTES,
        }));
    }
    Ok(bytes)
}

fn read_journal(root: &Path, file: &FileId, stamp: Stamp) -> (Option<Design>, bool) {
    tool_files::read_journal(
        root,
        JOURNAL_DIR,
        file,
        stamp,
        MAX_DESIGN_JSON_BYTES,
        |bytes| Design::from_json(bytes).ok(),
    )
}

impl DesignSession {
    fn used_pictures(&self) -> Vec<String> {
        self.editor
            .design()
            .picture_ids()
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn refresh_pictures(&mut self) {
        let ids = self.used_pictures();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        self.pictures.refresh(&self.project, &ids);
    }

    /// The page shown, or the first if it is gone.
    fn page(&self) -> Page {
        let design = self.editor.design();
        design
            .pages
            .iter()
            .find(|p| p.id == self.current)
            .or_else(|| design.pages.first())
            .cloned()
            .unwrap_or_else(|| Page::new(1, PageSize::A4, false, Colour::White))
    }

    /// Keeps the shown page valid and moves to a page the last change made.
    fn follow(&mut self, moved_to: Option<u32>) {
        let pages = &self.editor.design().pages;
        if let Some(id) = moved_to.filter(|id| pages.iter().any(|p| p.id == *id)) {
            self.current = id;
        } else if !pages.iter().any(|p| p.id == self.current) {
            self.current = pages.first().map_or(1, |p| p.id);
        }
    }

    fn state(&self) -> DesignState {
        self.state_with(Vec::new())
    }

    fn state_with(&self, created: Vec<u32>) -> DesignState {
        let design = self.editor.design();
        let used = self.used_pictures();
        let used: Vec<&str> = used.iter().map(String::as_str).collect();
        let page = self.page();
        let (width, height) = page.dimensions();
        DesignState {
            title: design.title.clone(),
            pages: design
                .pages
                .iter()
                .map(|p| PageView {
                    id: p.id,
                    name: p.name.clone(),
                    size: p.size,
                    landscape: p.landscape,
                })
                .collect(),
            page: page.id,
            created,
            size: page.size,
            landscape: page.landscape,
            background: page.background,
            width,
            height,
            items: page
                .items
                .iter()
                .map(|item| ItemView {
                    picture_missing: item.any_picture(&|p| !self.pictures.has(p)),
                    item: item.clone(),
                })
                .collect(),
            can_undo: self.editor.can_undo(),
            can_redo: self.editor.can_redo(),
            unsaved: self.dirty,
            journal_failed: self.journal_failed,
            pictures: self.pictures.listed(&used),
        }
    }

    /// Writes the safety copy. A failure is shown to the person, not hidden, but does not undo the edit.
    fn write_journal(&mut self) {
        if self.read_only {
            return;
        }
        let result = design_json(self.editor.design()).and_then(|bytes| {
            tool_files::write_journal(&self.root, JOURNAL_DIR, &self.file, &self.stamp, &bytes)
        });
        self.journal_failed = result.is_err();
    }

    fn changed(&mut self) -> DesignState {
        self.dirty = true;
        self.refresh_pictures();
        self.write_journal();
        self.state()
    }

    fn changed_with(&mut self, created: Vec<u32>) -> AppResult<DesignState> {
        self.dirty = true;
        self.refresh_pictures();
        self.write_journal();
        Ok(self.state_with(created))
    }

    /// The folder of the opened design and the name its exports start from.
    fn beside(&self) -> AppResult<(PathBuf, String)> {
        let path = self.project.file_path(&self.file)?;
        let dir = path.parent().ok_or_else(AppError::internal)?.to_path_buf();
        let stem = Path::new(&self.file_name).file_stem().map_or_else(
            || DEFAULT_NAME.to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        Ok((dir, stem))
    }

    fn forget_journal(&mut self) {
        if self.read_only {
            return;
        }
        // A journal that cannot be removed would offer old changes next time, so say so.
        self.journal_failed = !tool_files::forget_journal(&self.root, JOURNAL_DIR, &self.file);
    }
}

fn with_design<T>(
    shell: &Shell,
    id: &str,
    run: impl FnOnce(&mut DesignSession) -> AppResult<T>,
) -> AppResult<T> {
    let shared = shell.designs.get(id)?;
    let mut session = locked(&shared)?;
    run(&mut session)
}

/// Designs at the top of the project folder.
pub fn design_list(shell: &Shell, project: &ProjectId) -> AppResult<Vec<DesignRow>> {
    let mut rows: Vec<DesignRow> = list_files(shell, project, &[DESIGN_EXTENSION])?
        .into_iter()
        .map(|(id, name, size_bytes)| DesignRow {
            id,
            name,
            size_bytes,
        })
        .collect();
    rows.sort_by_key(|r| r.name.to_lowercase());
    Ok(rows)
}

/// Picture files (PNG and JPEG) at the top of the project folder.
pub fn design_list_pictures(shell: &Shell, project: &ProjectId) -> AppResult<Vec<PictureRow>> {
    picture_rows(shell, project)
}

/// SVG files (logos and icons) at the top of the project folder.
pub fn design_list_drawings(shell: &Shell, project: &ProjectId) -> AppResult<Vec<PictureRow>> {
    let mut rows: Vec<PictureRow> = list_files(shell, project, &[DRAWING_EXTENSION])?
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

/// Makes a new design file in the project folder, named after the title. Nothing is overwritten.
pub fn design_create(
    shell: &Shell,
    project: &ProjectId,
    title: &str,
    template: Template,
) -> AppResult<SavedFile> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::new(
            "bad-title",
            "Give the design a title of up to 120 letters.",
        ));
    }
    let root = project_root(shell, project)?;
    let opened = shell.project(project)?;
    let bytes = design_json(&Design::from_template(template, title))?;
    write_new_file(
        &opened,
        &root,
        &root,
        &name_stem(title, DEFAULT_NAME),
        DESIGN_EXTENSION,
        &bytes,
    )
}

/// Opens a design. Changes that were not saved before a crash are brought back.
pub fn design_open(shell: &Shell, project: &ProjectId, file: &FileId) -> AppResult<DesignOpened> {
    open_design(shell, project, file, false)
}

/// Opens a design as it is on disk. A safety copy the window left is not read, set aside, written or removed.
pub fn design_open_read_only(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
) -> AppResult<DesignOpened> {
    open_design(shell, project, file, true)
}

fn open_design(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
    read_only: bool,
) -> AppResult<DesignOpened> {
    let opened = shell.project(project)?;
    let root = project_root(shell, project)?;
    let file_name = opened.display_name(file)?;
    if !has_extension(&file_name, &[DESIGN_EXTENSION]) {
        return Err(AppError::new(
            "not-a-design",
            "This is not a Kola Hub design.",
        ));
    }
    shell.designs.room_for(&root, file)?;
    pdf::remove_leftovers(&root);
    let saved = Design::from_json(opened.open_file(file)?).map_err(load_failure)?;
    let stamp = Stamp::of(&opened.file_path(file)?)?;
    let (kept, set_aside) = if read_only {
        (None, false)
    } else {
        read_journal(&root, file, stamp)
    };
    let (design, recovered) = match kept {
        Some(kept) if kept != saved => (kept, true),
        _ => (saved, false),
    };
    let current = design.pages.first().map_or(1, |p| p.id);
    let mut session = DesignSession {
        project: opened,
        root: root.clone(),
        file: file.clone(),
        file_name: file_name.clone(),
        stamp,
        editor: Editor::new(design).map_err(load_failure)?,
        current,
        pictures: PictureBook::default(),
        dirty: recovered,
        journal_failed: false,
        read_only,
        pdf: None,
    };
    session.refresh_pictures();
    let state = session.state();
    let session_id = shell.designs.add(root, file.clone(), session)?;
    Ok(DesignOpened {
        session_id,
        file_name,
        recovered,
        recovery_kept_aside: set_aside,
        state,
    })
}

/// Closes a design. Unsaved changes stay in the safety copy and come back the next time it is opened.
/// When the safety copy cannot be written and the design has unsaved changes, it stays open and the error is
/// returned, so the changes are not dropped without the person knowing.
pub fn design_close(shell: &Shell, session: &str) -> AppResult<()> {
    let Ok(design) = shell.designs.get(session) else {
        return Ok(());
    };
    if !kept_for_recovery(&mut *locked(&design)?) {
        return Err(AppError::new(
            "journal-failed",
            "Your latest changes could not be kept for recovery, so the design was left open. Save it, or free some space and try again.",
        ));
    }
    shell.designs.remove(session)
}

/// True when closing now loses nothing. A failed safety copy gets one more try first.
fn kept_for_recovery(s: &mut DesignSession) -> bool {
    if s.dirty && s.journal_failed {
        s.write_journal();
    }
    !(s.dirty && s.journal_failed)
}

/// For when the window is closing: the names of open designs whose changes cannot be kept.
pub fn design_flush_all(shell: &Shell) -> Vec<String> {
    let Some(designs) = shell.designs.all() else {
        return vec!["an open design".to_owned()];
    };
    let mut failed = Vec::new();
    for design in designs {
        match locked(&design) {
            Ok(mut s) => {
                s.pdf = None;
                if !kept_for_recovery(&mut s) {
                    failed.push(s.file_name.clone());
                }
            }
            Err(_) => failed.push("an open design".to_owned()),
        }
    }
    failed
}

/// The design as it is now.
pub fn design_state(shell: &Shell, session: &str) -> AppResult<DesignState> {
    with_design(shell, session, |s| Ok(s.state()))
}

/// The bytes of a picture the design uses, so the screen can draw it. Only pictures the design names can be
/// asked for, so this cannot be used to read other project files.
pub fn design_picture_data(
    shell: &Shell,
    session: &str,
    picture: &FileId,
) -> AppResult<PictureData> {
    with_design(shell, session, |s| {
        let picture = picture.as_str();
        let info = s.pictures.get(picture).ok_or_else(AppError::not_found)?;
        if !s.used_pictures().iter().any(|id| id == picture) {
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

/// Makes one change. A refused change leaves the design as it was, and a change that changes nothing is not
/// kept as a step.
pub fn design_apply(shell: &Shell, session: &str, mut command: Command) -> AppResult<DesignState> {
    with_design(shell, session, |s| {
        let shown = s.current;
        match &mut command {
            Command::AddItem { page, .. } | Command::SetPage { page, .. } => {
                page.get_or_insert(shown);
            }
            _ => {}
        }
        let switches = matches!(
            command,
            Command::AddPage { .. } | Command::DuplicatePage { .. }
        );
        if !s.editor.apply(command).map_err(design_failure)? {
            return Ok(s.state());
        }
        let created = s.editor.created().to_vec();
        s.follow(switches.then(|| created.first().copied()).flatten());
        s.changed_with(created)
    })
}

/// Shows another page. This is not a change: it is not an undo step and is not written to the safety copy.
pub fn design_select_page(shell: &Shell, session: &str, page: u32) -> AppResult<DesignState> {
    with_design(shell, session, |s| {
        if !s.editor.design().pages.iter().any(|p| p.id == page) {
            return Err(design_failure(DesignError::NoSuchPage(page)));
        }
        s.current = page;
        Ok(s.state())
    })
}

/// Takes the last change back. Nothing to take back is not an error.
pub fn design_undo(shell: &Shell, session: &str) -> AppResult<DesignState> {
    with_design(shell, session, |s| {
        if !s.editor.undo() {
            return Ok(s.state());
        }
        s.follow(None);
        Ok(s.changed())
    })
}

/// Puts back the change that undo took back.
pub fn design_redo(shell: &Shell, session: &str) -> AppResult<DesignState> {
    with_design(shell, session, |s| {
        if !s.editor.redo() {
            return Ok(s.state());
        }
        s.follow(None);
        Ok(s.changed())
    })
}

/// A box with the picture's shape that fits inside [`NEW_PICTURE_SHARE`] percent of the page.
fn fitted_box(page: (i32, i32), width: u32, height: u32) -> (i32, i32) {
    let (pw, ph) = (i64::from(page.0), i64::from(page.1));
    let (w, h) = (i64::from(width.max(1)), i64::from(height.max(1)));
    let (max_w, max_h) = (pw * NEW_PICTURE_SHARE / 100, ph * NEW_PICTURE_SHARE / 100);
    // Compare w/h with max_w/max_h without division.
    let (bw, bh) = if w * max_h >= h * max_w {
        (max_w, (max_w * h / w).max(1))
    } else {
        ((max_h * w / h).max(1), max_h)
    };
    (bw.max(1) as i32, bh.max(1) as i32)
}

/// Puts a picture from a project file in the middle of the page, in front.
pub fn design_add_picture(
    shell: &Shell,
    session: &str,
    file: &FileId,
    alt: &str,
) -> AppResult<DesignState> {
    with_design(shell, session, |s| {
        let id = file.as_str().to_owned();
        if id.chars().count() > MAX_PICTURE_ID_CHARS {
            return Err(AppError::not_found());
        }
        let used = s.used_pictures();
        let used: Vec<&str> = used.iter().map(String::as_str).collect();
        let picture = s.pictures.admit(&s.project, &used, &id, &ADMIT_RULES)?;
        let info = tool_files::picture_info(&id, &picture);
        let page = s.page().dimensions();
        let (w, h) = fitted_box(page, info.width, info.height);
        let item = Item::new(
            0,
            [(page.0 - w) / 2, (page.1 - h) / 2, w, h],
            ItemBody::Picture {
                picture_id: id.clone(),
                alt: alt.trim().chars().take(MAX_ALT_CHARS).collect(),
                fit: PictureFit::Contain,
                adjust: PictureAdjust::default(),
            },
        );
        let shown = s.current;
        s.editor
            .apply(Command::AddItem {
                item,
                page: Some(shown),
                parent: None,
            })
            .map_err(design_failure)?;
        s.pictures.remember(&id, &picture);
        Ok(s.changed())
    })
}

/// What `design_add_svg` and `design_trace_picture` return: the design, and what could not be kept.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignSvgAdded {
    /// The design with the new group in front, which is also in `created`.
    pub state: DesignState,
    /// Words, pictures and effects that were left out, counted.
    pub skipped: SvgSkipped,
}

/// What kind of picture is being traced into shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TraceMode {
    /// Flat colours: logos and icons.
    Logo,
    /// Dark lines on a light page.
    LineArt,
}

impl From<TraceMode> for kh_trace::TraceMode {
    fn from(mode: TraceMode) -> Self {
        match mode {
            TraceMode::Logo => Self::Logo,
            TraceMode::LineArt => Self::LineArt,
        }
    }
}

fn add_imported_svg(
    session: &mut DesignSession,
    svg: &[u8],
    name: &str,
    map_error: fn(DesignError) -> AppError,
) -> AppResult<DesignSvgAdded> {
    let page = session.page().dimensions();
    let mut import = import_svg(svg, page).map_err(map_error)?;
    import.item.name = name.to_owned();
    let shown = session.current;
    session
        .editor
        .apply(Command::AddItem {
            item: import.item,
            page: Some(shown),
            parent: None,
        })
        .map_err(design_failure)?;
    let created = session.editor.created().to_vec();
    let state = session.changed_with(created)?;
    Ok(DesignSvgAdded {
        state,
        skipped: import.skipped,
    })
}

/// Opens an SVG file from the project as one group of editable paths, scaled to fit the page and put in the middle,
/// in front. One undo step. The file is read only, never changed, and nothing in it can make the app read
/// another file or decode a picture.
pub fn design_add_svg(shell: &Shell, session: &str, file: &FileId) -> AppResult<DesignSvgAdded> {
    with_design(shell, session, |s| {
        let mut bytes = Vec::new();
        s.project
            .open_file(file)?
            .take(MAX_SVG_FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        add_imported_svg(s, &bytes, DRAWING_NAME, svg_failure)
    })
}

/// Traces a PNG or JPEG picture from the project into one group of editable paths, scaled to fit the page and put
/// in the middle, in front. One undo step. The file is read only and never changed.
pub fn design_trace_picture(
    shell: &Shell,
    session: &str,
    file: &FileId,
    mode: TraceMode,
) -> AppResult<DesignSvgAdded> {
    with_design(shell, session, |s| {
        let mut bytes = Vec::new();
        s.project
            .open_file(file)?
            .take(MAX_TRACE_FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_TRACE_FILE_BYTES {
            return Err(AppError::new(
                "bad-trace",
                format!(
                    "This picture is too large to trace. Use a PNG or JPEG under {MAX_TRACE_FILE_MB} MB."
                ),
            ));
        }
        let svg = trace_picture(&bytes, mode.into()).map_err(trace_failure)?;
        add_imported_svg(s, svg.as_bytes(), TRACED_NAME, trace_import_failure)
    })
}

/// Saves the design as a new version beside the one that was opened. The opened file is not touched.
pub fn design_save(shell: &Shell, session: &str) -> AppResult<SavedFile> {
    with_design(shell, session, |s| {
        let bytes = design_json(s.editor.design())?;
        let saved = s
            .project
            .save_beside(&s.file, SAVE_LABEL, |f| f.write_all(&bytes))?;
        s.dirty = false;
        s.forget_journal();
        Ok(saved)
    })
}

/// Writes a PNG the window drew as a new file beside the design. Nothing is overwritten. The text is checked
/// for length before it is decoded.
pub fn design_save_picture(
    shell: &Shell,
    session: &str,
    data_base64: &str,
) -> AppResult<SavedFile> {
    if data_base64.len() > MAX_PICTURE_BASE64_CHARS {
        return Err(AppError::new(
            "too-big",
            "That picture is too big to save. Use a smaller page size.",
        ));
    }
    let bytes = decode_base64(data_base64)
        .filter(|b| b.starts_with(PNG_SIGNATURE))
        .ok_or_else(|| bad_picture("the picture could not be made"))?;
    with_design(shell, session, |s| {
        let (dir, stem) = s.beside()?;
        write_new_file(&s.project, &s.root, &dir, &stem, "png", &bytes)
    })
}

/// Writes a self-contained SVG the window drew as a new file beside the design. Nothing is overwritten.
pub fn design_save_svg(shell: &Shell, session: &str, svg: &str) -> AppResult<SavedFile> {
    if svg.len() > MAX_SVG_BYTES {
        return Err(AppError::new(
            "too-big",
            "That SVG file is too big to save. Use fewer or smaller pictures.",
        ));
    }
    let trimmed = svg.trim();
    let looks_like_svg = (trimmed.starts_with("<?xml") || trimmed.starts_with("<svg"))
        && trimmed.contains("<svg")
        && trimmed.ends_with("</svg>");
    if !looks_like_svg {
        return Err(bad_picture("the SVG could not be made"));
    }
    with_design(shell, session, |s| {
        let (dir, stem) = s.beside()?;
        write_new_file(&s.project, &s.root, &dir, &stem, "svg", svg.as_bytes())
    })
}

fn bad_table() -> AppError {
    AppError::new("bad-table", "This file cannot be used as a table.")
}

fn cut_cell(text: &str) -> String {
    text.chars().take(MAX_TABLE_CELL_CHARS).collect()
}

/// The names and cells of a CSV or Excel file in the project, cut to what a certificate run needs.
pub fn design_table(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
    sheet: Option<&str>,
) -> AppResult<DesignTable> {
    let opened = shell.project(project)?;
    let (_, table, sheets, _) =
        crate::docs::docs_table::load_table(&opened, file, sheet).map_err(|e| {
            if e.code == "not-found" {
                e
            } else {
                bad_table()
            }
        })?;
    let columns = table.column_count().min(MAX_TABLE_COLUMNS);
    let rows = table.row_count().min(MAX_TABLE_ROWS);
    Ok(DesignTable {
        columns: table
            .column_names()
            .iter()
            .take(columns)
            .map(|n| cut_cell(n))
            .collect(),
        rows: (0..rows)
            .map(|r| {
                (0..columns)
                    .map(|c| cut_cell(table.cell(r, c).unwrap_or_default()))
                    .collect()
            })
            .collect(),
        truncated: table.row_count() > rows || table.column_count() > columns,
        sheets,
    })
}

#[cfg(test)]
mod tests;
