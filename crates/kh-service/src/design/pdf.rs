//! Saving a design as a vector PDF. Pages arrive one SVG at a time and are converted in Rust
//! with shared subset fonts; the finished PDF is written atomically beside the design.

use std::fs;
use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use kh_design::{DesignError, MAX_PDF_PAGE_SVG_BYTES, MAX_PDF_PAGES, PdfWriter};
use kh_store::SavedFile;
use kh_store::names::WORK_DIR;

use super::{DesignSession, Shell, design_failure, with_design};
use crate::error::{AppError, AppResult};
use crate::tool_files::{locked, write_new_file};

const TMP_DIR: &str = "design-tmp";
const PDF_EXTENSION: &str = "pdf";

enum JobCmd {
    AddPage {
        svg: String,
        width: i32,
        height: i32,
        reply: Sender<Result<usize, DesignError>>,
    },
    Finish {
        reply: Sender<Result<Vec<u8>, DesignError>>,
    },
}

/// A PDF being made on a dedicated worker thread (`krilla::Document` is not `Send`).
/// Dropping it closes the channel so the worker exits and releases all memory.
pub(super) struct PdfJob {
    tx: Option<Sender<JobCmd>>,
    handle: Option<JoinHandle<()>>,
    added: usize,
    expected: usize,
}

impl Drop for PdfJob {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn run_worker(rx: mpsc::Receiver<JobCmd>) {
    let mut writer = PdfWriter::new();
    for cmd in rx {
        match cmd {
            JobCmd::AddPage {
                svg,
                width,
                height,
                reply,
            } => {
                let res = writer
                    .add_page(&svg, width, height)
                    .map(|()| writer.pages());
                let _ = reply.send(res);
            }
            JobCmd::Finish { reply } => {
                let _ = reply.send(writer.finish());
                return;
            }
        }
    }
}

fn start_job(expected: usize) -> AppResult<PdfJob> {
    let (tx, rx) = mpsc::channel();
    let handle = thread::Builder::new()
        .name("kh-pdf".to_owned())
        .spawn(move || run_worker(rx))?;
    Ok(PdfJob {
        tx: Some(tx),
        handle: Some(handle),
        added: 0,
        expected,
    })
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

/// Removes working files an earlier version may have left behind in `.kola-hub/design-tmp/`.
pub(super) fn remove_leftovers(root: &Path) {
    let dir = root.join(WORK_DIR).join(TMP_DIR);
    if !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
        return;
    }
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|kind| !kind.is_dir()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Starts a PDF of `pages` pages. A PDF already being made for this session is dropped.
pub fn design_pdf_begin(shell: &Shell, session: &str, pages: u32) -> AppResult<()> {
    let pages = usize::try_from(pages).unwrap_or(usize::MAX);
    if !(1..=MAX_PDF_PAGES).contains(&pages) {
        return Err(too_many_pages());
    }
    with_design(shell, session, |s| {
        s.pdf = None;
        s.pdf = Some(start_job(pages)?);
        Ok(())
    })
}

fn add_page(s: &mut DesignSession, svg: &str, width: i32, height: i32) -> AppResult<usize> {
    let job = s.pdf.as_mut().ok_or_else(no_pdf)?;
    if svg.len() > MAX_PDF_PAGE_SVG_BYTES {
        return Err(AppError::new(
            "too-big",
            "That page is too big. Use fewer or smaller pictures.",
        ));
    }
    if job.added >= job.expected {
        return Err(AppError::new(
            "too-big",
            "There are more pages than were announced.",
        ));
    }
    let tx = job.tx.as_ref().ok_or_else(no_pdf)?;
    let (reply_tx, reply_rx) = mpsc::channel();
    tx.send(JobCmd::AddPage {
        svg: svg.to_owned(),
        width,
        height,
        reply: reply_tx,
    })
    .map_err(|_| no_pdf())?;
    let pages = reply_rx
        .recv()
        .map_err(|_| no_pdf())?
        .map_err(design_failure)?;
    job.added = pages;
    Ok(pages)
}

/// Adds the next SVG page at `width` by `height` tenths of a millimetre, and returns how many
/// pages have been added. Any refusal drops the PDF so nothing half made is kept.
pub fn design_pdf_page(
    shell: &Shell,
    session: &str,
    svg: &str,
    width: i32,
    height: i32,
) -> AppResult<usize> {
    with_design(shell, session, |s| {
        let added = add_page(s, svg, width, height);
        if added.is_err() {
            s.pdf = None;
        }
        added
    })
}

fn publish(s: &DesignSession, job: &mut PdfJob) -> AppResult<SavedFile> {
    if job.added != job.expected {
        return Err(AppError::new(
            "pdf-incomplete",
            "Not every page was made, so no PDF was saved.",
        ));
    }
    let tx = job.tx.take().ok_or_else(no_pdf)?;
    let (reply_tx, reply_rx) = mpsc::channel();
    tx.send(JobCmd::Finish { reply: reply_tx })
        .map_err(|_| no_pdf())?;
    let bytes = reply_rx
        .recv()
        .map_err(|_| no_pdf())?
        .map_err(design_failure)?;
    let (dir, stem) = s.beside()?;
    write_new_file(&s.project, &s.root, &dir, &stem, PDF_EXTENSION, &bytes)
}

/// Saves the finished PDF as a new `Name.pdf`, or `Name 2.pdf`, beside the design.
/// The in-progress PDF is cleared either way.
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
