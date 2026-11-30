//! Files around a document: listing, creating, pictures, Word import and Word export. Every new
//! file gets a free name beside the others and is written atomically. Nothing is ever replaced.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use kh_docs::{
    Block, DocsError, LeftOut, MAX_PICTURE_BYTES, TemplateKind, is_valid_picture_name,
    template_document,
};
use kh_store::atomic::{write_new, write_new_with};
use kh_store::names::{WORK_DIR, clean_single, resolve_new};
use kh_store::{FileId, Project, ProjectId, SavedFile};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::projects;
use crate::shell::Shell;

const MAX_NAME_TRIES: u32 = 1000;
const MAX_STEM_CHARS: usize = 100;
const DEFAULT_STEM: &str = "Untitled";
/// Largest picture sent to the interface for drawing.
pub const MAX_PREVIEW_BYTES: usize = 10 * 1024 * 1024;
/// Deepest subfolder walked when looking for project pictures (including saved charts).
const MAX_PICTURE_WALK_DEPTH: usize = 4;
/// Most pictures listed for the picker.
const MAX_PICTURE_FILES: usize = 2_000;
/// Most directory entries examined while looking for pictures, so a huge tree cannot stall the screen.
const MAX_PICTURE_WALK_ENTRIES: usize = 10_000;
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// What a listed file is for Docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DocKind {
    /// A Markdown document, which Docs opens and edits.
    Markdown,
    /// A Word file, which Docs imports as a new Markdown document.
    Word,
}

/// One document or Word file at the top of a project.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocRow {
    /// Id to open it by.
    pub id: FileId,
    /// The file's name.
    pub name: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// Markdown or Word.
    pub kind: DocKind,
    /// True when unsaved edits from an earlier session can be offered back.
    pub has_recovery: bool,
}

/// A picture file that can go into a document.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureRow {
    /// Id to insert it by.
    pub id: FileId,
    /// The file's name.
    pub name: String,
    /// Size in bytes.
    pub size_bytes: u64,
}

/// A picture ready to draw.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureData {
    /// `image/png`, `image/jpeg` or `image/gif`.
    pub mime: &'static str,
    /// The picture, base64 encoded.
    pub base64: String,
}

/// What a Word import made.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    /// The new Markdown document. The Word file is untouched.
    pub file: SavedFile,
    /// How many pictures were saved into the project.
    pub pictures: usize,
    /// What the Word file had that Docs does not keep.
    pub left_out: Vec<LeftOut>,
}

/// What a Word export made.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    /// The new Word file, beside the document.
    pub file: SavedFile,
    /// Picture names that could not go in. Their description is written instead.
    pub skipped_pictures: Vec<String>,
}

pub(crate) fn docs_failure(error: &DocsError) -> AppError {
    match error {
        DocsError::Io(_) => AppError::from(io::Error::other("read")),
        other => AppError::new(&format!("docs-{}", other.code()), other.to_string()),
    }
}

fn extension_of(name: &str) -> String {
    Path::new(name)
        .extension()
        .map_or_else(String::new, |e| e.to_string_lossy().to_ascii_lowercase())
}

pub(crate) fn stem_of(name: &str) -> String {
    Path::new(name).file_stem().map_or_else(
        || DEFAULT_STEM.to_owned(),
        |s| s.to_string_lossy().into_owned(),
    )
}

fn is_markdown(name: &str) -> bool {
    matches!(extension_of(name).as_str(), "md" | "markdown")
}

/// Opens a regular file of the project for reading. A pipe or device would block, so it is refused.
pub(crate) fn open_regular(project: &Project, id: &FileId) -> AppResult<(File, u64)> {
    let file = project.open_file(id)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(AppError::not_found());
    }
    Ok((file, meta.len()))
}

/// The Markdown documents and Word files at the top of a project.
pub fn docs_list(shell: &Shell, project: &ProjectId) -> AppResult<Vec<DocRow>> {
    let root = shell.root_of(project)?;
    let mut rows = Vec::new();
    for row in projects::files_list(shell, project)? {
        let kind = if is_markdown(&row.name) {
            DocKind::Markdown
        } else if extension_of(&row.name) == "docx" {
            DocKind::Word
        } else {
            continue;
        };
        rows.push(DocRow {
            has_recovery: kind == DocKind::Markdown && crate::docs_journal::exists(&root, &row.id),
            id: row.id,
            name: row.name,
            size_bytes: row.size_bytes,
            kind,
        });
    }
    Ok(rows)
}

fn is_picture_ext(name: &str) -> bool {
    matches!(extension_of(name).as_str(), "png" | "jpg" | "jpeg" | "gif")
}

fn relative_slash_name(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for component in rel.components() {
        let Component::Normal(part) = component else {
            return None;
        };
        parts.push(part.to_str()?);
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn push_picture_entry(
    entry: &fs::DirEntry,
    prefix: &str,
    depth: usize,
    dirs: &mut Vec<(PathBuf, String, usize)>,
    rows: &mut Vec<(String, u64)>,
) {
    let Ok(ft) = entry.file_type() else {
        return;
    };
    if ft.is_symlink() {
        return;
    }
    let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
        return;
    };
    if name == WORK_DIR || name.starts_with('.') {
        return;
    }
    let rel = if prefix.is_empty() {
        name
    } else {
        format!("{prefix}/{name}")
    };
    if ft.is_dir() && depth < MAX_PICTURE_WALK_DEPTH {
        dirs.push((entry.path(), rel, depth + 1));
        return;
    }
    if !ft.is_file() || !is_picture_ext(&rel) || !is_valid_picture_name(&rel) {
        return;
    }
    let Ok(meta) = entry.metadata() else {
        return;
    };
    rows.push((rel, meta.len()));
}

/// The picture files in a project (at the top and in subfolders) that a document can use.
pub fn docs_picture_files(shell: &Shell, project: &ProjectId) -> AppResult<Vec<PictureRow>> {
    let root = shell.root_of(project)?;
    let project = shell.project(project)?;
    let mut dirs = vec![(root, String::new(), 0usize)];
    let mut found = Vec::new();
    let mut examined = 0usize;

    while let Some((dir, prefix, depth)) = dirs.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            examined += 1;
            if examined > MAX_PICTURE_WALK_ENTRIES || found.len() >= MAX_PICTURE_FILES {
                dirs.clear();
                break;
            }
            push_picture_entry(&entry, &prefix, depth, &mut dirs, &mut found);
        }
    }
    let names: Vec<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
    let ids = project.register_files(&names)?;
    let mut rows: Vec<PictureRow> = found
        .into_iter()
        .zip(ids)
        .filter_map(|((name, size_bytes), id)| {
            Some(PictureRow {
                id: id?,
                name,
                size_bytes,
            })
        })
        .collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(rows)
}

/// A name that is safe as one file name: odd characters become dashes, and it is never empty.
fn tidy_stem(text: &str) -> String {
    let swapped: String = text
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '-'
            } else {
                c
            }
        })
        .take(MAX_STEM_CHARS)
        .collect();
    let trimmed = swapped.trim_matches(|c: char| c == ' ' || c == '.');
    if trimmed.is_empty() {
        DEFAULT_STEM.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Writes a new file named `stem.ext`, or `stem 2.ext` and so on when the name is taken.
pub(crate) fn write_new_numbered(
    project: &Project,
    root: &Path,
    stem: &str,
    ext: &str,
    mut write: impl FnMut(&mut File) -> io::Result<()>,
) -> AppResult<SavedFile> {
    for n in 1..=MAX_NAME_TRIES {
        let name = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} {n}.{ext}")
        };
        clean_single(&name)?;
        let path = resolve_new(root, Path::new(&name))?;
        if fs::symlink_metadata(&path).is_ok() {
            continue;
        }
        match write_new_with(&path, &mut write) {
            Ok(()) => {
                let id = project.register_file(&name)?;
                return Ok(SavedFile { id, name });
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(AppError::new(
        "name-taken",
        "Too many files share that name. Move some away and try again.",
    ))
}

/// Makes a new, empty Markdown document.
pub fn docs_create(shell: &Shell, project: &ProjectId, name: &str) -> AppResult<SavedFile> {
    docs_create_with_template(shell, project, name, TemplateKind::Blank)
}

/// Makes a new Markdown document, optionally filled from a starting page template.
pub fn docs_create_with_template(
    shell: &Shell,
    project: &ProjectId,
    name: &str,
    template: TemplateKind,
) -> AppResult<SavedFile> {
    let root = shell.root_of(project)?;
    let project = shell.project(project)?;
    let typed = name.trim();
    let base = typed
        .strip_suffix(".md")
        .or_else(|| typed.strip_suffix(".markdown"))
        .unwrap_or(typed);
    let doc = template_document(template);
    write_new_numbered(&project, &root, &tidy_stem(base), "md", |f| {
        if doc.blocks.is_empty() {
            Ok(())
        } else {
            kh_docs::write_markdown(&doc, f).map_err(io::Error::other)
        }
    })
}

fn picture_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else {
        None
    }
}

/// The bytes of a picture of the project by its project relative name, or None when it is missing,
/// not a plain file, too big, or not a picture.
pub(crate) fn read_picture(project: &Project, name: &str, limit: usize) -> Option<Vec<u8>> {
    if !is_valid_picture_name(name) {
        return None;
    }
    let id = project.register_file(name).ok()?;
    let (file, len) = open_regular(project, &id).ok()?;
    if len > limit as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= limit && picture_mime(&bytes).is_some() && size_fits(&bytes)).then_some(bytes)
}

/// Most pixels along a side, and in all, of a picture the window is asked to draw. A small file can
/// declare a size that costs gigabytes to decode, so the header is read before the bytes are sent.
const MAX_PICTURE_SIDE: u32 = 8_000;
const MAX_PICTURE_PIXELS: u64 = 40_000_000;

fn be16(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(
        b.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn le16(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(
        b.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Width and height from the header, without decoding.
fn pixel_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some((be32(bytes, 16)?, be32(bytes, 20)?))
    } else if bytes.starts_with(b"GIF8") {
        Some((le16(bytes, 6)?, le16(bytes, 8)?))
    } else {
        jpeg_pixel_size(bytes)
    }
}

fn jpeg_pixel_size(b: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    while at + 4 <= b.len() {
        if b[at] != 0xFF {
            at += 1;
            continue;
        }
        let marker = b[at + 1];
        if marker == 0xFF {
            at += 1;
            continue;
        }
        if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
            return Some((be16(b, at + 7)?, be16(b, at + 5)?));
        }
        at += 2 + (be16(b, at + 2)? as usize).max(2);
    }
    None
}

fn size_fits(bytes: &[u8]) -> bool {
    pixel_size(bytes).is_some_and(|(w, h)| {
        w > 0
            && h > 0
            && w <= MAX_PICTURE_SIDE
            && h <= MAX_PICTURE_SIDE
            && u64::from(w) * u64::from(h) <= MAX_PICTURE_PIXELS
    })
}

/// A picture block for a picture file of the project, including files in subfolders.
pub(crate) fn picture_block(
    project: &Project,
    root: &Path,
    file: &FileId,
    alt: &str,
) -> AppResult<Block> {
    let path = project.file_path(file)?;
    let name = relative_slash_name(root, &path).ok_or_else(AppError::not_found)?;
    if !is_valid_picture_name(&name) || project.register_file(&name)? != *file {
        return Err(AppError::not_found());
    }
    if read_picture(project, &name, MAX_PICTURE_BYTES).is_none() {
        return Err(AppError::new(
            "not-a-picture",
            "That file is not a PNG, JPEG or GIF picture that can go in a document.",
        ));
    }
    let block = Block::Picture {
        name,
        alt: alt.to_owned(),
    };
    let mut doc = kh_docs::Document {
        blocks: vec![block],
    };
    doc.normalize();
    doc.blocks.pop().ok_or_else(AppError::not_found)
}

/// A picture of the project, as text the interface can draw.
pub(crate) fn picture_data(project: &Project, name: &str) -> AppResult<PictureData> {
    let bytes = read_picture(project, name, MAX_PREVIEW_BYTES).ok_or_else(|| {
        AppError::new(
            "picture-unavailable",
            "This picture is missing, too big to show, or not a PNG, JPEG or GIF picture.",
        )
    })?;
    Ok(PictureData {
        mime: picture_mime(&bytes).unwrap_or("image/png"),
        base64: base64(&bytes),
    })
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(char::from(BASE64[((n >> shift) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn folder_stem(stem: &str) -> String {
    let plain: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .take(MAX_STEM_CHARS)
        .collect();
    let plain = plain.trim_matches('-');
    format!(
        "{}-pictures",
        if plain.is_empty() { "imported" } else { plain }
    )
}

/// Makes a new empty folder beside the others, named `base`, `base-2` and so on.
fn make_new_folder(root: &Path, base: &str) -> AppResult<String> {
    for n in 1..=MAX_NAME_TRIES {
        let name = if n == 1 {
            base.to_owned()
        } else {
            format!("{base}-{n}")
        };
        clean_single(&name)?;
        let path = resolve_new(root, Path::new(&name))?;
        match fs::create_dir(&path) {
            Ok(()) => return Ok(name),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(AppError::new(
        "name-taken",
        "Too many folders share that name. Move some away and try again.",
    ))
}

/// Saves the pictures of a Word file in a new folder and points the document at them.
fn save_pictures(
    root: &Path,
    stem: &str,
    import: &mut kh_docs::DocxImport,
) -> AppResult<Option<String>> {
    if import.pictures.is_empty() {
        return Ok(None);
    }
    let folder = make_new_folder(root, &folder_stem(stem))?;
    for picture in &import.pictures {
        let path = resolve_new(root, &Path::new(&folder).join(&picture.name))?;
        write_new(&path, &picture.bytes)?;
    }
    for block in &mut import.document.blocks {
        if let Block::Picture { name, .. } = block {
            *name = format!("{folder}/{name}");
        }
    }
    Ok(Some(folder))
}

fn remove_new_folder(root: &Path, folder: &str, import: &kh_docs::DocxImport) {
    for picture in &import.pictures {
        // These files were made a moment ago by this call. A failure here only leaves them behind.
        let _ = fs::remove_file(root.join(folder).join(&picture.name));
    }
    let _ = fs::remove_dir(root.join(folder));
}

/// Reads a Word file and makes a new Markdown document from it, with its pictures in a new folder.
pub fn docs_import_word(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
) -> AppResult<ImportReport> {
    let root = shell.root_of(project)?;
    let project = shell.project(project)?;
    let name = project.display_name(file)?;
    if extension_of(&name) != "docx" {
        return Err(AppError::new(
            "not-a-word-file",
            "Only Word files with the .docx ending can be imported.",
        ));
    }
    let (reader, _) = open_regular(&project, file)?;
    let mut import = kh_docs::read_docx(reader).map_err(|e| docs_failure(&e))?;
    let stem = stem_of(&name);
    let folder = save_pictures(&root, &stem, &mut import)?;
    let document = &import.document;
    let saved = write_new_numbered(&project, &root, &tidy_stem(&stem), "md", |f| {
        kh_docs::write_markdown(document, f).map_err(io::Error::other)
    });
    match saved {
        Ok(file) => Ok(ImportReport {
            file,
            pictures: import.pictures.len(),
            left_out: import.left_out,
        }),
        Err(e) => {
            if let Some(folder) = &folder {
                remove_new_folder(&root, folder, &import);
            }
            Err(e)
        }
    }
}
