//! The document model. Plain data, no file paths, camelCase when serialised.
//!
//! [`Document::normalize`] puts a document in one canonical shape. Every reader returns normalised
//! documents and every writer normalises first, so the shapes the writers and readers meet are
//! the same.

use serde::{Deserialize, Serialize};

/// Deepest list nesting we keep. Deeper lists are folded into the deepest level we keep.
pub const MAX_LIST_DEPTH: usize = 6;
/// Longest picture name or link we accept, in bytes.
pub const MAX_NAME_BYTES: usize = 2048;
/// Highest start number for a numbered list.
pub const MAX_LIST_START: u32 = 100_000_000;
/// Most columns in one table.
pub const MAX_TABLE_COLUMNS: usize = 256;
/// Most cells in one table, counted after every row is made as wide as the widest.
pub const MAX_TABLE_CELLS: usize = 500_000;

/// Most text spans, table cells and list items in one document. A 100 page report holds a few
/// tens of thousands.
pub const MAX_PIECES: usize = 1_000_000;

/// What is left of [`MAX_PIECES`] while a document is read.
pub(crate) struct Budget(usize);

impl Budget {
    pub(crate) fn new() -> Self {
        Self(MAX_PIECES)
    }

    /// Spends one piece. False when none is left.
    pub(crate) fn take(&mut self) -> bool {
        let ok = self.0 > 0;
        self.0 = self.0.saturating_sub(1);
        ok
    }
}

/// A whole document.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Top level blocks in reading order.
    pub blocks: Vec<Block>,
}

/// One block of the document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Block {
    /// A heading, level 1 (largest) to 6.
    Heading {
        /// Level from 1 to 6.
        level: u8,
        /// The heading text.
        spans: Vec<Span>,
    },
    /// A paragraph.
    Paragraph {
        /// The paragraph text.
        spans: Vec<Span>,
    },
    /// A bulleted or numbered list.
    List {
        /// True for a numbered list.
        ordered: bool,
        /// Number of the first item of a numbered list.
        start: u32,
        /// The items.
        items: Vec<ListItem>,
    },
    /// A table with one header row.
    Table {
        /// Header cells.
        header: Vec<Vec<Span>>,
        /// Body rows. Every row has as many cells as the header.
        rows: Vec<Vec<Vec<Span>>>,
    },
    /// A picture, named by the caller. The name is relative to the project and holds no path to the machine.
    Picture {
        /// Project relative name.
        name: String,
        /// Short description for people who cannot see the picture.
        alt: String,
    },
    /// A page break.
    PageBreak,
}

/// One item of a list.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListItem {
    /// The item text.
    pub spans: Vec<Span>,
    /// Lists nested under the item.
    #[serde(default)]
    pub children: Vec<Block>,
}

/// A run of text with one style. A link is shown and kept, never opened or fetched.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    /// The text. Never holds a line break.
    pub text: String,
    /// Bold.
    #[serde(default)]
    pub bold: bool,
    /// Italic.
    #[serde(default)]
    pub italic: bool,
    /// Where the text links to, if it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

impl Span {
    /// Plain text.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// Bold text.
    pub fn bold(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            bold: true,
            ..Self::default()
        }
    }

    /// Italic text.
    pub fn italic(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            italic: true,
            ..Self::default()
        }
    }

    fn same_style(&self, other: &Self) -> bool {
        self.bold == other.bold && self.italic == other.italic && self.link == other.link
    }
}

/// True when `name` is a safe, project relative picture name: no drive, no leading slash, no `..`,
/// no backslash, no control characters.
pub fn is_valid_picture_name(name: &str) -> bool {
    if name.is_empty() || name.len() > MAX_NAME_BYTES {
        return false;
    }
    if name.starts_with('/') || name.contains('\\') || name.contains(':') {
        return false;
    }
    if name.chars().any(|c| c.is_control() || c == '<' || c == '>') {
        return false;
    }
    name.split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn is_valid_link(url: &str) -> bool {
    !url.is_empty()
        && url.len() <= MAX_NAME_BYTES
        && !url.chars().any(|c| c.is_control() || c == '<' || c == '>')
        && url.trim() == url
}

impl Document {
    /// A document with no blocks.
    pub fn new() -> Self {
        Self::default()
    }

    /// Put the document in canonical shape: no empty text, no line breaks inside text, trimmed
    /// block edges, styled text never starting or ending in a space, equal neighbours merged,
    /// tables as wide as their header, safe picture names and links, lists no deeper than
    /// [`MAX_LIST_DEPTH`].
    pub fn normalize(&mut self) {
        self.blocks = normalize_blocks(std::mem::take(&mut self.blocks), 0);
    }

    /// A normalised copy.
    pub fn normalized(&self) -> Self {
        let mut copy = self.clone();
        copy.normalize();
        copy
    }
}

/// Clean a list of spans: control characters become spaces, edge spaces of styled text move out,
/// neighbours with the same style merge, empty spans go.
pub fn normalize_spans(spans: Vec<Span>, trim_edges: bool) -> Vec<Span> {
    let mut merged: Vec<Span> = Vec::with_capacity(spans.len());
    for span in spans {
        push_merged(&mut merged, clean_span(span));
    }
    let mut out: Vec<Span> = Vec::with_capacity(merged.len());
    for span in merged {
        for piece in split_span(span) {
            push_merged(&mut out, piece);
        }
    }
    if trim_edges {
        trim_span_edges(&mut out);
    }
    out
}

fn clean_span(mut span: Span) -> Span {
    if span.text.chars().any(char::is_control) {
        span.text = span
            .text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
    }
    if span.link.as_deref().is_some_and(|u| !is_valid_link(u)) {
        span.link = None;
    }
    span
}

/// Spaces at the edges of styled or linked text become plain, unlinked spans, because Markdown
/// cannot hold them inside the marks.
fn split_span(span: Span) -> Vec<Span> {
    let styled = span.bold || span.italic || span.link.is_some();
    if span.text.is_empty() {
        return Vec::new();
    }
    if !styled {
        return vec![span];
    }
    let body = span.text.trim_matches(' ');
    if body.is_empty() {
        return vec![Span::plain(span.text)];
    }
    let lead = &span.text[..span.text.len() - span.text.trim_start_matches(' ').len()];
    let trail = &span.text[span.text.trim_end_matches(' ').len()..];
    let mut pieces = Vec::with_capacity(3);
    if !lead.is_empty() {
        pieces.push(Span::plain(lead));
    }
    pieces.push(Span {
        text: body.to_string(),
        ..span
    });
    if !trail.is_empty() {
        pieces.push(Span::plain(trail));
    }
    pieces
}

fn push_merged(out: &mut Vec<Span>, span: Span) {
    match out.last_mut() {
        Some(last) if last.same_style(&span) => last.text.push_str(&span.text),
        _ => out.push(span),
    }
}

fn trim_span_edges(spans: &mut Vec<Span>) {
    while let Some(first) = spans.first_mut() {
        let trimmed = first.text.trim_start_matches(' ').len();
        if trimmed == 0 {
            spans.remove(0);
        } else {
            let cut = first.text.len() - trimmed;
            first.text.drain(..cut);
            break;
        }
    }
    while let Some(last) = spans.last_mut() {
        let trimmed = last.text.trim_end_matches(' ').len();
        if trimmed == 0 {
            spans.pop();
        } else {
            last.text.truncate(trimmed);
            break;
        }
    }
}

fn normalize_blocks(blocks: Vec<Block>, depth: usize) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::with_capacity(blocks.len());
    for block in blocks {
        if let Some(block) = normalize_block(block, depth) {
            push_block(&mut out, block);
        }
    }
    out
}

/// Two lists of the same kind side by side would read back as one list, so they merge here.
fn push_block(out: &mut Vec<Block>, block: Block) {
    if let (
        Some(Block::List {
            ordered: prev,
            items: prev_items,
            ..
        }),
        Block::List { ordered, items, .. },
    ) = (out.last_mut(), &block)
        && prev == ordered
    {
        prev_items.extend(items.iter().cloned());
        return;
    }
    out.push(block);
}

fn normalize_block(block: Block, depth: usize) -> Option<Block> {
    match block {
        Block::Heading { level, spans } => {
            let spans = normalize_spans(spans, true);
            (!spans.is_empty()).then(|| Block::Heading {
                level: level.clamp(1, 6),
                spans,
            })
        }
        Block::Paragraph { spans } => {
            let spans = normalize_spans(spans, true);
            (!spans.is_empty()).then_some(Block::Paragraph { spans })
        }
        Block::List {
            ordered,
            start,
            items,
        } => normalize_list(ordered, start, items, depth),
        Block::Table { header, rows } => normalize_table(header, rows),
        Block::Picture { name, alt } => Some(normalize_picture(name, alt)).filter(|b| match b {
            Block::Paragraph { spans } => !spans.is_empty(),
            _ => true,
        }),
        Block::PageBreak => Some(Block::PageBreak),
    }
}

fn normalize_picture(name: String, alt: String) -> Block {
    let alt = normalize_spans(vec![Span::plain(alt)], true);
    if is_valid_picture_name(&name) {
        let alt = alt.into_iter().map(|s| s.text).collect();
        Block::Picture { name, alt }
    } else {
        Block::Paragraph { spans: alt }
    }
}

fn normalize_list(ordered: bool, start: u32, items: Vec<ListItem>, depth: usize) -> Option<Block> {
    let mut kept = Vec::with_capacity(items.len());
    for item in items {
        let spans = normalize_spans(item.spans, true);
        let children = if depth + 1 < MAX_LIST_DEPTH {
            normalize_blocks(
                item.children
                    .into_iter()
                    .filter(|b| matches!(b, Block::List { .. }))
                    .collect(),
                depth + 1,
            )
        } else {
            Vec::new()
        };
        if !spans.is_empty() || !children.is_empty() {
            kept.push(ListItem { spans, children });
        }
    }
    (!kept.is_empty()).then(|| Block::List {
        ordered,
        start: if ordered {
            start.min(MAX_LIST_START)
        } else {
            1
        },
        items: kept,
    })
}

/// The columns and body rows a table read from a file may have. Squaring a table costs its widest row times its row
/// count, so one very wide row among very many short ones would use up the memory.
pub(crate) fn table_room(width: usize, rows: usize) -> (usize, usize) {
    let width = width.min(MAX_TABLE_COLUMNS);
    let rows = rows.min((MAX_TABLE_CELLS / width.max(1)).saturating_sub(1));
    (width, rows)
}

fn normalize_table(header: Vec<Vec<Span>>, rows: Vec<Vec<Vec<Span>>>) -> Option<Block> {
    let width = rows
        .iter()
        .map(Vec::len)
        .chain([header.len()])
        .max()
        .unwrap_or(0);
    if width == 0 {
        return None;
    }
    let fix = |mut row: Vec<Vec<Span>>| -> Vec<Vec<Span>> {
        row.resize_with(width, Vec::new);
        row.into_iter()
            .map(|cell| normalize_spans(cell, true))
            .collect()
    };
    Some(Block::Table {
        header: fix(header),
        rows: rows.into_iter().map(fix).collect(),
    })
}

/// All the text of some spans, joined.
pub fn spans_text(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}
