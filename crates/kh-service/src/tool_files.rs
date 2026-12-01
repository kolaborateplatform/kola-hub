//! What Slides and Posters share: the list of open files, listing and writing project files, the safety copy and
//! pictures. Nothing here holds a file path in a result.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use kh_slides::{MAX_PICTURE_BYTES, MAX_TOTAL_PICTURE_BYTES, Picture, PictureKind};
use kh_store::atomic::write_new;
use kh_store::names::{WORK_DIR, clean_single};
use kh_store::work_file::{read_here, set_aside, write_here};
use kh_store::{FileId, Project, ProjectId, SavedFile};
use serde::Serialize;

use crate::docs_journal::Stamp;
use crate::error::{AppError, AppResult};
use crate::shell::Shell;

/// Most different pictures one file may use.
pub const MAX_PICTURES: usize = 50;
/// Most files listed, so a huge folder cannot flood the window.
const MAX_LISTED: usize = 10_000;
/// Longest start of a file name taken from a title, in characters.
const MAX_NAME_CHARS: usize = 60;
const MAX_NAME_TRIES: u32 = 1000;
/// Slack over the saved file for the stamp line in front of a safety copy.
const JOURNAL_SLACK_BYTES: u64 = 1024;
/// Picture files a project can offer.
pub(crate) const PICTURE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

pub(crate) fn locked<T>(mutex: &Mutex<T>) -> AppResult<MutexGuard<'_, T>> {
    mutex.lock().map_err(|_| AppError::internal())
}

struct Entry<S> {
    root: PathBuf,
    file: FileId,
    session: Arc<Mutex<S>>,
}

/// The open files of one tool, each with its own session behind a lock.
pub(crate) struct Open<S> {
    open: Mutex<HashMap<String, Entry<S>>>,
    next: AtomicU64,
    prefix: &'static str,
    max: usize,
    noun: &'static str,
}

impl<S> Open<S> {
    /// Ids look like `prefix` and a number; at most `max` files are open, called `noun` in messages.
    pub(crate) fn new(prefix: &'static str, max: usize, noun: &'static str) -> Self {
        Self {
            open: Mutex::new(HashMap::new()),
            next: AtomicU64::new(0),
            prefix,
            max,
            noun,
        }
    }

    pub(crate) fn room_for(&self, root: &Path, file: &FileId) -> AppResult<()> {
        let open = locked(&self.open)?;
        if open.values().any(|e| e.root == root && e.file == *file) {
            return Err(AppError::new(
                "already-open",
                format!("This {} is already open. Close it first.", self.noun),
            ));
        }
        if open.len() >= self.max {
            return Err(AppError::new(
                "too-many-open",
                format!("Too many {}s are open. Close one first.", self.noun),
            ));
        }
        Ok(())
    }

    pub(crate) fn add(&self, root: PathBuf, file: FileId, session: S) -> AppResult<String> {
        self.room_for(&root, &file)?;
        let mut open = locked(&self.open)?;
        let id = format!(
            "{}{}",
            self.prefix,
            self.next.fetch_add(1, Ordering::Relaxed) + 1
        );
        let session = Arc::new(Mutex::new(session));
        open.insert(
            id.clone(),
            Entry {
                root,
                file,
                session,
            },
        );
        Ok(id)
    }

    pub(crate) fn get(&self, id: &str) -> AppResult<Arc<Mutex<S>>> {
        locked(&self.open)?
            .get(id)
            .map(|e| Arc::clone(&e.session))
            .ok_or_else(AppError::not_found)
    }

    pub(crate) fn remove(&self, id: &str) -> AppResult<()> {
        locked(&self.open)?.remove(id);
        Ok(())
    }

    /// Every open session, for closing the window.
    pub(crate) fn all(&self) -> Option<Vec<Arc<Mutex<S>>>> {
        let open = self.open.lock().ok()?;
        Some(open.values().map(|e| Arc::clone(&e.session)).collect())
    }

    /// How many files are open.
    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.open.lock().map_or(0, |o| o.len())
    }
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

/// A picture a file uses, as far as the file could be read.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureInfo {
    /// The id the file names it by: the id of the project file it comes from.
    pub id: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `png` or `jpeg`.
    pub kind: &'static str,
}

pub(crate) fn has_extension(name: &str, wanted: &[&str]) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| wanted.iter().any(|w| e.eq_ignore_ascii_case(w)))
}

pub(crate) fn file_id_of(text: &str) -> AppResult<FileId> {
    serde_json::from_value(serde_json::Value::String(text.to_owned()))
        .map_err(|_| AppError::not_found())
}

/// Files at the top of the project folder with one of the extensions, as (id, name, size).
pub(crate) fn list_files(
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

/// The picture files at the top of the project folder, by name.
pub(crate) fn picture_rows(shell: &Shell, project: &ProjectId) -> AppResult<Vec<PictureRow>> {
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

/// A file name start from a title: letters, digits, spaces, dashes and underscores only.
pub(crate) fn name_stem(title: &str, fallback: &str) -> String {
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
        fallback.to_owned()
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
pub(crate) fn write_new_file(
    project: &Project,
    root: &Path,
    dir: &Path,
    stem: &str,
    extension: &str,
    bytes: &[u8],
) -> AppResult<SavedFile> {
    write_new_file_with(project, root, dir, stem, extension, |path| {
        write_new(path, bytes)
    })
}

/// Like [`write_new_file`], with `create` making the file at the chosen path. It must fail with
/// `AlreadyExists` rather than replace a file.
pub(crate) fn write_new_file_with(
    project: &Project,
    root: &Path,
    dir: &Path,
    stem: &str,
    extension: &str,
    mut create: impl FnMut(&Path) -> io::Result<()>,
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
        match create(&path) {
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
pub(crate) fn project_root(shell: &Shell, project: &ProjectId) -> AppResult<PathBuf> {
    shell
        .root_of(project)?
        .canonicalize()
        .map_err(|_| AppError::not_found())
}

/// The error for a picture that cannot be used.
pub(crate) fn bad_picture(why: &str) -> AppError {
    AppError::new(
        "bad-picture",
        format!("This picture cannot be used: {why}."),
    )
}

/// The bytes of a project picture file, read up to the size limit plus one so the engine can refuse a big one.
pub(crate) fn read_picture_bytes(project: &Project, id: &str) -> AppResult<(Vec<u8>, usize)> {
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
pub(crate) fn load_picture(project: &Project, id: &str) -> AppResult<(Picture, usize)> {
    let (bytes, len) = read_picture_bytes(project, id)?;
    let picture = Picture::new(bytes).map_err(|e| match e {
        kh_slides::SlidesError::BadPicture(why) => bad_picture(why),
        _ => AppError::internal(),
    })?;
    Ok((picture, len))
}

pub(crate) fn picture_info(id: &str, picture: &Picture) -> PictureInfo {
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

/// The pictures an open file uses, as far as their files could be read.
#[derive(Default)]
pub(crate) struct PictureBook {
    known: HashMap<String, PictureInfo>,
    /// Ids that could not be used, so they are not read again on every change.
    unusable: HashSet<String>,
}

/// Bytes of the pictures in `used` now, leaving out `except`. A picture that cannot be read counts as zero.
fn used_bytes(project: &Project, used: &[&str], except: &str) -> usize {
    used.iter()
        .filter(|id| **id != except)
        .filter_map(|id| {
            let file = file_id_of(id).ok()?;
            let len = project.open_file(&file).ok()?.metadata().ok()?.len();
            Some(usize::try_from(len).unwrap_or(usize::MAX))
        })
        .fold(0usize, usize::saturating_add)
}

impl PictureBook {
    /// Reads every picture in `ids` that has not been looked at yet.
    pub(crate) fn refresh(&mut self, project: &Project, ids: &[&str]) {
        for id in ids {
            if self.known.contains_key(*id) || self.unusable.contains(*id) {
                continue;
            }
            let loaded = (self.known.len() < MAX_PICTURES)
                .then(|| load_picture(project, id).ok())
                .flatten();
            match loaded {
                Some((picture, _)) => {
                    self.known
                        .insert((*id).to_owned(), picture_info(id, &picture));
                }
                None => {
                    self.unusable.insert((*id).to_owned());
                }
            }
        }
    }

    pub(crate) fn get(&self, id: &str) -> Option<&PictureInfo> {
        self.known.contains_key(id).then(|| &self.known[id])
    }

    pub(crate) fn has(&self, id: &str) -> bool {
        self.known.contains_key(id)
    }

    /// The pictures of `ids` that could be read, by id.
    pub(crate) fn listed(&self, ids: &[&str]) -> Vec<PictureInfo> {
        let mut found: Vec<PictureInfo> = ids
            .iter()
            .filter_map(|id| self.known.get(*id).cloned())
            .collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found
    }

    /// Checks a picture file before it is put on the page, with the rules every tool shares: at most
    /// [`MAX_PICTURES`] different ones, and [`MAX_TOTAL_PICTURE_BYTES`] between them. `used` are the pictures the
    /// file uses now. Once the change that uses it has worked, [`PictureBook::remember`] keeps it.
    pub(crate) fn admit(
        &mut self,
        project: &Project,
        used: &[&str],
        id: &str,
        rules: &AdmitRules,
    ) -> AppResult<Picture> {
        let (picture, len) = load_picture(project, id)?;
        let is_new = !self.known.contains_key(id);
        if is_new && self.known.len() >= MAX_PICTURES {
            return Err(AppError::new(
                "too-many-pictures",
                format!(
                    "This {} already uses as many pictures as it can hold.",
                    rules.noun
                ),
            ));
        }
        if is_new && used_bytes(project, used, id).saturating_add(len) > MAX_TOTAL_PICTURE_BYTES {
            return Err(AppError::new(
                rules.too_much_code,
                format!(
                    "That is too much: the pictures in one {}, in bytes. Use smaller pictures or {}.",
                    rules.noun, rules.remedy
                ),
            ));
        }
        Ok(picture)
    }

    /// Keeps a picture that [`PictureBook::admit`] let in, so the next read of the file shows it.
    pub(crate) fn remember(&mut self, id: &str, picture: &Picture) {
        self.unusable.remove(id);
        self.known.insert(id.to_owned(), picture_info(id, picture));
    }
}

/// How a tool words and codes the refusals of [`PictureBook::admit`].
pub(crate) struct AdmitRules {
    /// What the file is called, such as `presentation`.
    pub noun: &'static str,
    /// What the person can do to use fewer picture bytes, such as `take one off a slide`.
    pub remedy: &'static str,
    /// The error code when the pictures together are too big.
    pub too_much_code: &'static str,
}

/// The mime type of a picture, for drawing it.
pub(crate) fn mime_of(info: &PictureInfo) -> &'static str {
    if info.kind == "jpeg" {
        "image/jpeg"
    } else {
        "image/png"
    }
}

pub(crate) fn journal_path(root: &Path, dir: &str, file: &FileId) -> PathBuf {
    root.join(WORK_DIR)
        .join(dir)
        .join(format!("{}.json", file.as_str()))
}

/// The safety folder, made when missing. A link in its place is refused.
fn journal_dir(root: &Path, dir: &str) -> io::Result<PathBuf> {
    let dir = root.join(WORK_DIR).join(dir);
    match fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => Ok(dir),
        Ok(_) => Err(io::Error::other("the safety folder is not a folder")),
        Err(_) => fs::create_dir(&dir).map(|()| dir),
    }
}

/// The safety copy made for this very version of the file, read with `parse`. One that does not fit, or is in the
/// older format without a stamp, is put aside under a `.old` name and the second value says so.
pub(crate) fn read_journal<T>(
    root: &Path,
    dir: &str,
    file: &FileId,
    stamp: Stamp,
    max_bytes: usize,
    parse: impl FnOnce(&[u8]) -> Option<T>,
) -> (Option<T>, bool) {
    let path = journal_path(root, dir, file);
    if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
        return (None, false);
    }
    let kept = read_here(&path, max_bytes as u64 + JOURNAL_SLACK_BYTES)
        .ok()
        .and_then(|bytes| {
            let split = bytes.iter().position(|b| *b == b'\n')?;
            let made_for: Stamp = serde_json::from_slice(&bytes[..split]).ok()?;
            (made_for == stamp).then_some(())?;
            parse(&bytes[split + 1..])
        });
    if kept.is_some() {
        return (kept, false);
    }
    (None, set_aside(&path).is_ok())
}

/// Writes the safety copy: the stamp, a new line, then `bytes`.
pub(crate) fn write_journal(
    root: &Path,
    dir: &str,
    file: &FileId,
    stamp: &Stamp,
    bytes: &[u8],
) -> AppResult<()> {
    let folder = journal_dir(root, dir)?;
    let mut text = serde_json::to_vec(stamp).map_err(|_| AppError::internal())?;
    text.push(b'\n');
    text.extend_from_slice(bytes);
    write_here(&folder.join(format!("{}.json", file.as_str())), &text)?;
    Ok(())
}

/// Removes the safety copy. True when it is gone, or was never there.
pub(crate) fn forget_journal(root: &Path, dir: &str, file: &FileId) -> bool {
    match fs::remove_file(journal_path(root, dir, file)) {
        Ok(()) => true,
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

fn base64_value(c: u8) -> Option<u32> {
    match c {
        b'A'..=b'Z' => Some(u32::from(c - b'A')),
        b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decodes base64 text, or nothing when it holds anything else.
pub(crate) fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut bits = 0u32;
    let mut have = 0u32;
    let trimmed = text.trim_end_matches('=');
    for c in trimmed.bytes() {
        bits = (bits << 6) | base64_value(c)?;
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
            bits &= (1 << have) - 1;
        }
    }
    Some(out)
}
