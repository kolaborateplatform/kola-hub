//! Saving a design as a PDF. Pages arrive one at a time and go straight into a working file in
//! `.kola-hub/design-tmp/`; only a finished PDF is given a name beside the design.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use kh_design::{MAX_JPEG_BYTES, MAX_PDF_PAGES, PdfWriter};
use kh_store::SavedFile;
use kh_store::atomic::write_new_with;
use kh_store::names::WORK_DIR;

use super::{DesignSession, Shell, design_failure, with_design};
use crate::error::{AppError, AppResult};
use crate::tool_files::{bad_picture, decode_base64, locked, write_new_file_with};

const TMP_DIR: &str = "design-tmp";
const PDF_EXTENSION: &str = "pdf";
/// Base64 text is four letters for every three bytes, plus a little for padding.
pub const MAX_PAGE_BASE64_CHARS: usize = MAX_JPEG_BYTES / 3 * 4 + 16;

/// A PDF being made. Dropping it removes its working file, so a cancelled, failed or abandoned PDF leaves
/// nothing behind.
pub(super) struct PdfJob {
    writer: Option<PdfWriter<BufWriter<File>>>,
    path: PathBuf,
    expected: usize,
}

impl Drop for PdfJob {
    fn drop(&mut self) {
        // The file must be closed before it can be removed on Windows.
        self.writer = None;
        let _ = fs::remove_file(&self.path);
    }
}

fn no_pdf() -> AppError {
    AppError::new("no-pdf", "There is no PDF being made. Start again.")
}

fn too_many_pages() -> AppError {
    AppError::new(
        "too-big",
        format!("A PDF can have 1 to {MAX_PDF_PAGES} pages."),
    )
}

/// The working folder, made when missing. A link or a file at that name is refused.
fn tmp_dir(root: &Path) -> io::Result<PathBuf> {
    let dir = root.join(WORK_DIR).join(TMP_DIR);
    match fs::symlink_metadata(&dir) {
        Ok(meta) if meta.is_dir() => Ok(dir),
        Ok(_) => Err(io::Error::other("the working folder is not a folder")),
        Err(_) => fs::create_dir_all(&dir).map(|()| dir),
    }
}

/// A working file name that no other file of this run, and no earlier run, has.
fn tmp_name() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    format!(
        "pdf-{}-{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// Removes working files an earlier run left behind. Files of this run belong to PDFs that may be in progress.
pub(super) fn remove_leftovers(root: &Path) {
    let dir = root.join(WORK_DIR).join(TMP_DIR);
    if !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
        return;
    }
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let mine = format!("pdf-{}-", std::process::id());
    for entry in entries.flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(&mine);
        if !ours && entry.file_type().is_ok_and(|kind| !kind.is_dir()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn start(root: &Path, width: i32, height: i32, expected: usize) -> AppResult<PdfJob> {
    let path = tmp_dir(root)?.join(tmp_name());
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    let mut job = PdfJob {
        writer: None,
        path,
        expected,
    };
    job.writer = Some(PdfWriter::new(BufWriter::new(file), width, height).map_err(design_failure)?);
    Ok(job)
}

/// Starts a PDF of `pages` pages at the size of this design's page. A PDF already being made is dropped.
pub fn design_pdf_begin(shell: &Shell, session: &str, pages: u32) -> AppResult<()> {
    let pages = usize::try_from(pages).unwrap_or(usize::MAX);
    if !(1..=MAX_PDF_PAGES).contains(&pages) {
        return Err(too_many_pages());
    }
    with_design(shell, session, |s| {
        s.pdf = None;
        let (width, height) = s.editor.design().page();
        s.pdf = Some(start(&s.root, width, height, pages)?);
        Ok(())
    })
}

fn add_page(s: &mut DesignSession, data: &str) -> AppResult<usize> {
    let job = s.pdf.as_mut().ok_or_else(no_pdf)?;
    if data.len() > MAX_PAGE_BASE64_CHARS {
        return Err(AppError::new(
            "too-big",
            "That page is too big. Use a smaller page size.",
        ));
    }
    let bytes = decode_base64(data).ok_or_else(|| bad_picture("the page could not be made"))?;
    let expected = job.expected;
    let writer = job.writer.as_mut().ok_or_else(no_pdf)?;
    if writer.pages() >= expected {
        return Err(AppError::new(
            "too-big",
            "There are more pages than were announced.",
        ));
    }
    writer.add_page(&bytes).map_err(design_failure)?;
    Ok(writer.pages())
}

/// Adds the next page, a JPEG picture of the whole page, and returns how many pages there are. Any refusal
/// drops the PDF, so nothing half made is left.
pub fn design_pdf_page(shell: &Shell, session: &str, data_base64: &str) -> AppResult<usize> {
    with_design(shell, session, |s| {
        let added = add_page(s, data_base64);
        if added.is_err() {
            s.pdf = None;
        }
        added
    })
}

/// Gives the finished file its name without replacing anything: a hard link when the disk allows it, a copy
/// otherwise.
fn link_or_copy(from: &Path, to: &Path) -> io::Result<()> {
    match fs::hard_link(from, to) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => write_new_with(to, |out| io::copy(&mut File::open(from)?, out).map(|_| ())),
        Ok(()) => Ok(()),
    }
}

fn publish(s: &DesignSession, job: &mut PdfJob) -> AppResult<SavedFile> {
    let writer = job.writer.take().ok_or_else(no_pdf)?;
    if writer.pages() != job.expected {
        return Err(AppError::new(
            "pdf-incomplete",
            "Not every page was made, so no PDF was saved.",
        ));
    }
    let file = writer
        .finish()
        .map_err(design_failure)?
        .into_inner()
        .map_err(|e| AppError::from(e.into_error()))?;
    file.sync_all()?;
    drop(file);
    let (dir, stem) = s.beside()?;
    write_new_file_with(&s.project, &s.root, &dir, &stem, PDF_EXTENSION, |target| {
        link_or_copy(&job.path, target)
    })
}

/// Saves the finished PDF as a new `Name.pdf`, or `Name 2.pdf`, beside the design. The PDF is over either way.
pub fn design_pdf_finish(shell: &Shell, session: &str) -> AppResult<SavedFile> {
    with_design(shell, session, |s| {
        let mut job = s.pdf.take().ok_or_else(no_pdf)?;
        publish(s, &mut job)
    })
}

/// Drops the PDF being made. Having none is not an error.
pub fn design_pdf_cancel(shell: &Shell, session: &str) -> AppResult<()> {
    if let Ok(design) = shell.designs.get(session) {
        locked(&design)?.pdf = None;
    }
    Ok(())
}
