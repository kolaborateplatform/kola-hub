//! Opening a PowerPoint file: its text, tables and notes become a new Kola Hub deck beside it.
//! The PowerPoint file is only read, never changed, and the person is told what was left out.

use std::path::Path;

use kh_slides::{LeftOut, MAX_TITLE_CHARS, read_pptx};
use kh_store::{FileId, ProjectId, SavedFile};
use serde::Serialize;

use super::{DECK_EXTENSION, DEFAULT_NAME, DeckRow, deck_failure, deck_json};
use crate::docs_files::open_regular;
use crate::error::{AppError, AppResult};
use crate::shell::Shell;
use crate::tool_files::{has_extension, list_files, name_stem, project_root, write_new_file};

const POWERPOINT_EXTENSION: &str = "pptx";

/// What an import made.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PptxImportView {
    /// The new deck, ready to open.
    pub file: SavedFile,
    /// Slides in it.
    pub slides: usize,
    /// What the PowerPoint file had that the deck does not keep.
    pub left_out: Vec<LeftOut>,
}

/// PowerPoint files at the top of the project folder.
pub fn slides_list_powerpoint(shell: &Shell, project: &ProjectId) -> AppResult<Vec<DeckRow>> {
    let mut rows: Vec<DeckRow> = list_files(shell, project, &[POWERPOINT_EXTENSION])?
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

/// Reads a PowerPoint file and saves its text as a new deck beside it. Nothing is overwritten.
pub fn slides_import_pptx(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
) -> AppResult<PptxImportView> {
    let opened = shell.project(project)?;
    let root = project_root(shell, project)?;
    let name = opened.display_name(file)?;
    if !has_extension(&name, &[POWERPOINT_EXTENSION]) {
        return Err(AppError::new(
            "not-a-powerpoint",
            "Only PowerPoint files with the .pptx ending can be opened here.",
        ));
    }
    let (reader, _) = open_regular(&opened, file)?;
    let mut import = read_pptx(reader).map_err(deck_failure)?;
    let stem = Path::new(&name).file_stem().map_or_else(
        || DEFAULT_NAME.to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    if import.deck.title.trim().is_empty() {
        import.deck.title = stem.chars().take(MAX_TITLE_CHARS).collect();
    }
    let bytes = deck_json(&import.deck)?;
    let saved = write_new_file(
        &opened,
        &root,
        &root,
        &name_stem(&stem, DEFAULT_NAME),
        DECK_EXTENSION,
        &bytes,
    )?;
    Ok(PptxImportView {
        file: saved,
        slides: import.deck.slides.len(),
        left_out: import.left_out,
    })
}
