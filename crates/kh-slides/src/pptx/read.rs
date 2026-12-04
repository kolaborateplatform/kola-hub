//! The `.pptx` reader. It keeps the text, tables and speaker notes, and says what it left out.
//!
//! The file is hostile until proven otherwise: see `read_zip` for the size limits (the same as
//! the Word reader's) and `read_xml` for the XML limits. Nothing is run, fetched or written, a
//! relationship that points outside the file is never followed, and pictures are never unpacked.

use std::io::{Read, Seek};

use serde::Serialize;

use super::read_slide::{Block, Counts, Para, Role, SlideText, bump, read_slide};
use super::read_xml::{Item, attr, prefixed_attr, walk};
use super::read_zip::{MAX_XML_BYTES, Package, resolve_target};
use crate::error::SlidesError;
use crate::model::{
    Deck, Layout, MAX_CELL_CHARS, MAX_LINE_CHARS, MAX_LINES, MAX_NOTES_CHARS, MAX_SLIDES,
    MAX_TABLE_COLS, MAX_TABLE_ROWS, MAX_TITLE_CHARS, Slide,
};

const DEFAULT_MAIN_PART: &str = "ppt/presentation.xml";
const CORE_PART: &str = "docProps/core.xml";
const CORE_MAX_BYTES: u64 = 1024 * 1024;
/// Most slide references collected from the slide list; the rest are only counted.
const MAX_SLIDE_REFS: usize = 100_000;

/// What the file had that Slides does not keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftOutKind {
    /// Pictures. They are not copied out of the file.
    Pictures,
    /// Charts.
    Charts,
    /// SmartArt, embedded files and other objects.
    Objects,
    /// Audio and video.
    Media,
    /// Drawn shapes and lines with no text.
    Shapes,
    /// Tables after the first on a slide.
    ExtraTables,
    /// Slides with transitions or animations.
    Animations,
    /// Slides with comments.
    Comments,
    /// Macros. They are never run.
    Macros,
    /// Slides marked hidden, which now show.
    HiddenSlides,
    /// Bullets that were indented under another bullet, now at one level.
    NestedBullets,
    /// Bold, italic and underlined text, now plain.
    TextStyle,
    /// Text cut to fit what a slide can hold, or text with no place on the slide layout.
    CutText,
    /// Slides past the limit of a deck.
    ExtraSlides,
    /// Slides that could not be read.
    SkippedSlides,
}

/// One kind of thing left out, and how many.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    /// What it was.
    pub kind: LeftOutKind,
    /// How many.
    pub count: usize,
}

/// The result of opening a PowerPoint file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PptxImport {
    /// The deck. Its title is empty when the file has none and no slide has a title.
    pub deck: Deck,
    /// What the file had that the deck does not keep.
    pub left_out: Vec<LeftOut>,
}

struct Rel {
    id: String,
    kind: String,
    target: String,
    external: bool,
}

/// Reads a PowerPoint file. Only the text, tables and speaker notes are taken.
pub fn read_pptx<R: Read + Seek>(reader: R) -> Result<PptxImport, SlidesError> {
    let mut pkg = Package::open(reader)?;
    let main = main_part(&mut pkg)?;
    let dir = main.rsplit_once('/').map_or("", |(d, _)| d).to_string();
    let file = main.rsplit('/').next().unwrap_or("").to_string();
    let rels = rels_of(&mut pkg, &format!("{dir}/_rels/{file}.rels"))?;
    let main_xml = pkg
        .read(&main, MAX_XML_BYTES)?
        .ok_or(SlidesError::BadPptx("it is not a PowerPoint (.pptx) file"))?;
    let (refs, total_refs) = slide_refs(&main_xml)?;

    let mut left = Counts::new();
    bump(
        &mut left,
        LeftOutKind::ExtraSlides,
        total_refs.saturating_sub(MAX_SLIDES),
    );
    let mut slides: Vec<Slide> = Vec::new();
    for rid in refs.iter().take(MAX_SLIDES) {
        let part = rels
            .iter()
            .find(|r| &r.id == rid && r.kind == "slide" && !r.external)
            .and_then(|r| resolve_target(&dir, &r.target));
        let Some(part) = part else {
            bump(&mut left, LeftOutKind::SkippedSlides, 1);
            continue;
        };
        match read_one(&mut pkg, &part)? {
            Some((text, notes, counts)) => {
                for (kind, n) in counts {
                    bump(&mut left, kind, n);
                }
                let id = slides.len() as u32 + 1;
                slides.push(build_slide(id, text, &notes, &mut left));
            }
            None => bump(&mut left, LeftOutKind::SkippedSlides, 1),
        }
    }
    if slides.is_empty() {
        return Err(SlidesError::BadPptx("no slides in it could be read"));
    }
    if pkg.has("ppt/vbaProject.bin") {
        bump(&mut left, LeftOutKind::Macros, 1);
    }
    let title = core_title(&mut pkg)
        .or_else(|| {
            slides
                .iter()
                .map(|s| s.title.clone())
                .find(|t| !t.is_empty())
        })
        .unwrap_or_default();
    let mut deck = Deck::new("");
    deck.title = clamp(&title, MAX_TITLE_CHARS).0;
    deck.slides = slides;
    // The limits are enforced above, so this is a last guard, not the first.
    deck.check()?;
    Ok(PptxImport {
        deck,
        left_out: left
            .into_iter()
            .map(|(kind, count)| LeftOut { kind, count })
            .collect(),
    })
}

fn main_part<R: Read + Seek>(pkg: &mut Package<R>) -> Result<String, SlidesError> {
    let root = rels_of(pkg, "_rels/.rels")?;
    let found = root
        .iter()
        .find(|r| r.kind == "officeDocument" && !r.external)
        .and_then(|r| resolve_target("", &r.target))
        .filter(|p| pkg.has(p));
    match found {
        Some(p) => Ok(p),
        None if pkg.has(DEFAULT_MAIN_PART) => Ok(DEFAULT_MAIN_PART.to_string()),
        None => Err(SlidesError::BadPptx("it is not a PowerPoint (.pptx) file")),
    }
}

fn rels_of<R: Read + Seek>(pkg: &mut Package<R>, path: &str) -> Result<Vec<Rel>, SlidesError> {
    let Some(xml) = pkg.read(path.trim_start_matches('/'), MAX_XML_BYTES)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    walk(&xml, |item| {
        if let Item::Open { name, attrs, .. } = item
            && name == "Relationship"
        {
            let kind = attr(&attrs, "Type").unwrap_or("");
            out.push(Rel {
                id: attr(&attrs, "Id").unwrap_or("").to_string(),
                kind: kind.rsplit('/').next().unwrap_or("").to_string(),
                target: attr(&attrs, "Target").unwrap_or("").to_string(),
                external: attr(&attrs, "TargetMode") == Some("External"),
            });
        }
    })?;
    Ok(out)
}

/// The slide relationship ids in show order, and how many the list had.
fn slide_refs(xml: &[u8]) -> Result<(Vec<String>, usize), SlidesError> {
    let mut refs = Vec::new();
    let mut total = 0usize;
    walk(xml, |item| {
        if let Item::Open { name, attrs, .. } = item
            && name == "sldId"
        {
            // Sections list the same slide ids again without a link; those are not slides.
            let Some(rid) = prefixed_attr(&attrs, "id") else {
                return;
            };
            total = total.saturating_add(1);
            if refs.len() < MAX_SLIDE_REFS {
                refs.push(rid.to_string());
            }
        }
    })?;
    Ok((refs, total))
}

type Read1 = Option<(SlideText, String, Counts)>;

/// One slide with its notes. None when the slide part is missing or is not good XML; a part
/// that breaks a size limit stops the whole file instead.
fn read_one<R: Read + Seek>(pkg: &mut Package<R>, part: &str) -> Result<Read1, SlidesError> {
    let Some(xml) = pkg.read(part, MAX_XML_BYTES)? else {
        return Ok(None);
    };
    let Ok((text, mut counts)) = read_slide(&xml) else {
        return Ok(None);
    };
    drop(xml);
    let dir = part.rsplit_once('/').map_or("", |(d, _)| d);
    let file = part.rsplit('/').next().unwrap_or("");
    let rels = rels_of(pkg, &format!("{dir}/_rels/{file}.rels"))?;
    if rels.iter().any(|r| r.kind.contains("comments")) {
        bump(&mut counts, LeftOutKind::Comments, 1);
    }
    let notes_part = rels
        .iter()
        .find(|r| r.kind == "notesSlide" && !r.external)
        .and_then(|r| resolve_target(dir, &r.target));
    let notes = match notes_part {
        Some(p) => match pkg.read(&p, MAX_XML_BYTES)? {
            Some(xml) => notes_text(&xml, &mut counts),
            None => String::new(),
        },
        None => String::new(),
    };
    Ok(Some((text, notes, counts)))
}

/// The speaker notes: the lines of the notes placeholder, one paragraph each.
fn notes_text(xml: &[u8], left: &mut Counts) -> String {
    let Ok((text, found)) = read_slide(xml) else {
        return String::new();
    };
    if let Some(&cut) = found.get(&LeftOutKind::CutText) {
        bump(left, LeftOutKind::CutText, cut);
    }
    text.blocks
        .iter()
        .filter(|b| b.role == Role::Body)
        .flat_map(|b| b.paras.iter().map(|(_, line)| line.as_str()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn core_title<R: Read + Seek>(pkg: &mut Package<R>) -> Option<String> {
    let xml = pkg.read(CORE_PART, CORE_MAX_BYTES).ok()??;
    let mut title = String::new();
    let mut inside = false;
    walk(&xml, |item| match item {
        Item::Open { name, .. } if name == "title" => inside = true,
        Item::Close { name } if name == "title" => inside = false,
        Item::Text(t) if inside => title.push_str(&t),
        _ => {}
    })
    .ok()?;
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    (!title.is_empty()).then_some(title)
}

/// Cuts text to `limit` characters. The flag says whether anything was cut.
fn clamp(text: &str, limit: usize) -> (String, bool) {
    match text.char_indices().nth(limit) {
        Some((at, _)) => (text[..at].to_string(), true),
        None => (text.to_string(), false),
    }
}

/// Lines of a column, cut to the limits. Cut and flattened text is counted, never silent.
fn lines(paras: Vec<Para>, left: &mut Counts) -> Vec<String> {
    let mut out = Vec::new();
    for (level, text) in paras {
        if out.len() >= MAX_LINES {
            bump(left, LeftOutKind::CutText, 1);
            continue;
        }
        if level > 0 {
            bump(left, LeftOutKind::NestedBullets, 1);
        }
        let (text, cut) = clamp(&text, MAX_LINE_CHARS);
        if cut {
            bump(left, LeftOutKind::CutText, 1);
        }
        out.push(text);
    }
    out
}

fn table_rows(rows: Vec<Vec<String>>, left: &mut Counts) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    for row in rows {
        if out.len() >= MAX_TABLE_ROWS {
            bump(left, LeftOutKind::CutText, 1);
            continue;
        }
        if row.len() > MAX_TABLE_COLS {
            bump(left, LeftOutKind::CutText, row.len() - MAX_TABLE_COLS);
        }
        out.push(
            row.into_iter()
                .take(MAX_TABLE_COLS)
                .map(|cell| {
                    let (cell, cut) = clamp(&cell, MAX_CELL_CHARS);
                    if cut {
                        bump(left, LeftOutKind::CutText, 1);
                    }
                    cell
                })
                .collect(),
        );
    }
    out
}

fn build_slide(id: u32, text: SlideText, notes: &str, left: &mut Counts) -> Slide {
    if text.hidden {
        bump(left, LeftOutKind::HiddenSlides, 1);
    }
    let mut titles: Vec<Para> = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();
    for block in text.blocks {
        if block.role == Role::Title {
            titles.extend(block.paras);
        } else {
            blocks.push(block);
        }
    }
    let joined = titles
        .into_iter()
        .map(|(_, t)| t)
        .collect::<Vec<_>>()
        .join(" ");
    let (title, cut) = clamp(&joined, MAX_TITLE_CHARS);
    if cut {
        bump(left, LeftOutKind::CutText, 1);
    }
    let mut slide = Slide::new(id, Layout::Bullets);
    slide.title = title;
    let (notes, cut) = clamp(notes, MAX_NOTES_CHARS);
    if cut {
        bump(left, LeftOutKind::CutText, 1);
    }
    slide.notes = notes;

    let table = text.table.filter(|rows| !rows.is_empty());
    if let Some(rows) = table {
        slide.layout = Layout::Table;
        slide.table = table_rows(rows, left);
        // A table slide has no place for other text.
        let unplaced: usize = blocks.iter().map(|b| b.paras.len()).sum();
        bump(left, LeftOutKind::CutText, unplaced);
        return slide;
    }
    let bodies = blocks.iter().filter(|b| b.role == Role::Body).count();
    if text.cover && blocks.len() <= 1 {
        slide.layout = Layout::Title;
        let paras = blocks.into_iter().flat_map(|b| b.paras).collect();
        slide.body = lines(paras, left);
    } else if bodies >= 2 {
        slide.layout = Layout::TwoColumns;
        let mut first = true;
        let (mut left_col, mut right_col): (Vec<Para>, Vec<Para>) = (Vec::new(), Vec::new());
        for block in blocks {
            if block.role == Role::Body && first {
                first = false;
                left_col.extend(block.paras);
            } else if block.role == Role::Body || !first {
                right_col.extend(block.paras);
            } else {
                left_col.extend(block.paras);
            }
        }
        slide.body = lines(left_col, left);
        slide.right = lines(right_col, left);
    } else {
        let paras = blocks.into_iter().flat_map(|b| b.paras).collect();
        slide.body = lines(paras, left);
    }
    slide
}
