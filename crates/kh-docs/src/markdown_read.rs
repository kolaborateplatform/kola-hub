//! Markdown to document model.
//!
//! What Docs has no place for is dropped, not kept as marks: raw HTML (except the page break
//! comment), horizontal rules, code styling and quote bars. Block quotes and code become plain
//! paragraphs. Pictures inside lists and tables become their description text.

use std::collections::BTreeMap;

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use serde::Serialize;

use crate::docx_body::MAX_BLOCKS;
use crate::error::{DocsError, Result};
use crate::model::{
    Block, Budget, Document, ListItem, MAX_LIST_DEPTH, MAX_LIST_START, MAX_NAME_BYTES, Span,
    table_room,
};

/// Largest Markdown text we read, in bytes.
pub const MAX_MARKDOWN_BYTES: usize = 16 * 1024 * 1024;

/// The text that marks a page break in the Markdown file.
pub const PAGE_BREAK_MARK: &str = "<!-- pagebreak -->";

/// The empty comment written by [`crate::to_markdown`] between adjacent styled runs.
const SEPARATOR_MARK: &str = "<!---->";

/// Markdown marks that Docs cannot keep and will leave out when saving a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MarkdownDroppedKind {
    /// Block quotes (`> ...`).
    BlockQuotes,
    /// Inline code and code blocks.
    Code,
    /// Horizontal rules (`---`).
    HorizontalRules,
    /// Strikethrough (`~~...~~`).
    Strikethrough,
    /// Raw HTML other than Docs page breaks.
    RawHtml,
}

/// Count of one unsupported Markdown mark found when opening a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkdownDropped {
    /// Which mark was dropped or turned into plain text.
    pub kind: MarkdownDroppedKind,
    /// How many times it appeared in the file.
    pub count: usize,
}

/// A parsed Markdown document together with any marks Docs cannot keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownRead {
    /// The normalised document.
    pub document: Document,
    /// Unsupported marks found in the Markdown file.
    pub dropped: Vec<MarkdownDropped>,
}

/// Read Markdown from any reader, refusing anything over [`MAX_MARKDOWN_BYTES`] or not UTF-8.
pub fn read_markdown<R: std::io::Read>(reader: R) -> Result<Document> {
    read_markdown_report(reader).map(|r| r.document)
}

/// Read Markdown from any reader and also report any marks Docs cannot keep.
pub fn read_markdown_report<R: std::io::Read>(reader: R) -> Result<MarkdownRead> {
    use std::io::Read;
    let mut bytes = Vec::new();
    reader
        .take(MAX_MARKDOWN_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_MARKDOWN_BYTES {
        return Err(DocsError::TooLarge);
    }
    let text = String::from_utf8(bytes).map_err(|_| DocsError::NotText)?;
    parse_markdown_report(&text)
}

/// Parse Markdown text into a normalised document.
pub fn parse_markdown(text: &str) -> Result<Document> {
    parse_markdown_report(text).map(|r| r.document)
}

/// Parse Markdown text into a normalised document and report any marks Docs cannot keep.
pub fn parse_markdown_report(text: &str) -> Result<MarkdownRead> {
    if text.len() > MAX_MARKDOWN_BYTES {
        return Err(DocsError::TooLarge);
    }
    let mut b = Builder::default();
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    for event in Parser::new_ext(text, opts) {
        b.event(event);
        if b.blocks.len() > MAX_BLOCKS || b.over {
            return Err(DocsError::TooLarge);
        }
    }
    // Refused rather than cut: the person would not see what was missing from their own file.
    if b.blocks.iter().any(oversized_table) {
        return Err(DocsError::TooLarge);
    }
    let mut document = Document { blocks: b.blocks };
    document.normalize();
    let dropped = b
        .dropped
        .into_iter()
        .map(|(kind, count)| MarkdownDropped { kind, count })
        .collect();
    Ok(MarkdownRead { document, dropped })
}

fn oversized_table(block: &Block) -> bool {
    let Block::Table { header, rows } = block else {
        return false;
    };
    let widest = rows.iter().map(Vec::len).chain([header.len()]).max();
    let widest = widest.unwrap_or(0);
    table_room(widest, rows.len()) != (widest, rows.len())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ctx {
    None,
    Paragraph,
    Heading(u8),
}

struct ListFrame {
    ordered: bool,
    start: u32,
    items: Vec<ListItem>,
}

#[derive(Default)]
struct TableFrame {
    header: Vec<Vec<Span>>,
    rows: Vec<Vec<Vec<Span>>>,
    row: Vec<Vec<Span>>,
}

struct Image {
    dest: String,
    alt: String,
}

struct Builder {
    blocks: Vec<Block>,
    spans: Vec<Span>,
    bold: u32,
    italic: u32,
    link: Option<String>,
    ctx: Ctx,
    lists: Vec<ListFrame>,
    overflow: usize,
    table: Option<TableFrame>,
    flat_table: bool,
    image: Option<Image>,
    html: Option<String>,
    budget: Budget,
    over: bool,
    dropped: BTreeMap<MarkdownDroppedKind, usize>,
}

impl Default for Builder {
    fn default() -> Self {
        Self {
            blocks: Vec::new(),
            spans: Vec::new(),
            bold: 0,
            italic: 0,
            link: None,
            ctx: Ctx::None,
            lists: Vec::new(),
            overflow: 0,
            table: None,
            flat_table: false,
            image: None,
            html: None,
            budget: Budget::new(),
            over: false,
            dropped: BTreeMap::new(),
        }
    }
}

impl Builder {
    fn note_dropped(&mut self, kind: MarkdownDroppedKind) {
        *self.dropped.entry(kind).or_insert(0) += 1;
    }

    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => self.text(&t),
            Event::Code(t) => {
                self.note_dropped(MarkdownDroppedKind::Code);
                self.text(&t);
            }
            Event::SoftBreak | Event::HardBreak => self.text(" "),
            Event::Rule => self.note_dropped(MarkdownDroppedKind::HorizontalRules),
            Event::Html(h) => {
                if let Some(buf) = self.html.as_mut() {
                    buf.push_str(&h);
                }
            }
            Event::InlineHtml(h) if !is_own_comment(&h) => {
                self.note_dropped(MarkdownDroppedKind::RawHtml);
            }
            _ => {}
        }
    }

    /// Spends one piece of the document budget. Past it the file is refused.
    fn spend(&mut self) {
        self.over |= !self.budget.take();
    }

    fn text(&mut self, text: &str) {
        if let Some(img) = self.image.as_mut() {
            img.alt.push_str(text);
            return;
        }
        self.spend();
        self.spans.push(Span {
            text: text.to_string(),
            bold: self.bold > 0,
            italic: self.italic > 0,
            link: self.link.clone(),
        });
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => self.open_text_block(Ctx::Paragraph),
            Tag::CodeBlock(CodeBlockKind::Fenced(_) | CodeBlockKind::Indented) => {
                self.note_dropped(MarkdownDroppedKind::Code);
                self.open_text_block(Ctx::Paragraph);
            }
            Tag::BlockQuote(_) => self.note_dropped(MarkdownDroppedKind::BlockQuotes),
            Tag::Strikethrough => self.note_dropped(MarkdownDroppedKind::Strikethrough),
            Tag::Heading { level, .. } => self.open_text_block(Ctx::Heading(heading_level(level))),
            Tag::Emphasis => self.italic += 1,
            Tag::Strong => self.bold += 1,
            // Every piece of text keeps its own copy of the link, so a long one is dropped here.
            Tag::Link { dest_url, .. } => {
                self.link = (dest_url.len() <= MAX_NAME_BYTES).then(|| dest_url.to_string())
            }
            Tag::Image { dest_url, .. } => {
                self.image = Some(Image {
                    dest: dest_url.to_string(),
                    alt: String::new(),
                })
            }
            Tag::List(first) => self.start_list(first),
            Tag::Item => self.start_item(),
            Tag::Table(_) => self.start_table(),
            Tag::TableRow => {}
            Tag::TableCell => self.spans.clear(),
            Tag::HtmlBlock => self.html = Some(String::new()),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::CodeBlock | TagEnd::Heading(_) => self.close_text_block(),
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Link => self.link = None,
            TagEnd::Image => self.end_image(),
            TagEnd::List(_) => self.end_list(),
            TagEnd::Item => self.end_item(),
            TagEnd::Table => self.end_table(),
            TagEnd::TableHead => {
                if let Some(t) = self.table.as_mut() {
                    t.header = std::mem::take(&mut t.row);
                }
            }
            TagEnd::TableRow => {
                if let Some(t) = self.table.as_mut() {
                    let row = std::mem::take(&mut t.row);
                    t.rows.push(row);
                }
            }
            TagEnd::TableCell => self.end_cell(),
            TagEnd::HtmlBlock => self.end_html(),
            _ => {}
        }
    }

    fn open_text_block(&mut self, ctx: Ctx) {
        self.ctx = ctx;
        if !self.lists.is_empty() && !self.spans.is_empty() {
            self.spans.push(Span::plain(" "));
        }
    }

    fn close_text_block(&mut self) {
        let ctx = std::mem::replace(&mut self.ctx, Ctx::None);
        if !self.lists.is_empty() || self.table.is_some() || self.flat_table {
            return;
        }
        let spans = std::mem::take(&mut self.spans);
        match ctx {
            Ctx::Heading(level) => self.blocks.push(Block::Heading { level, spans }),
            _ => self.blocks.push(Block::Paragraph { spans }),
        }
    }

    fn end_image(&mut self) {
        let Some(img) = self.image.take() else { return };
        let top_level_paragraph = self.ctx == Ctx::Paragraph
            && self.lists.is_empty()
            && self.table.is_none()
            && !self.flat_table;
        if top_level_paragraph {
            let spans = std::mem::take(&mut self.spans);
            self.blocks.push(Block::Paragraph { spans });
            self.blocks.push(Block::Picture {
                name: img.dest,
                alt: img.alt,
            });
        } else {
            self.text(&img.alt);
        }
    }

    fn start_list(&mut self, first: Option<u64>) {
        self.stash_item_text();
        if self.lists.len() >= MAX_LIST_DEPTH {
            self.overflow += 1;
            return;
        }
        let start = first.map_or(1, |n| {
            u32::try_from(n.min(u64::from(MAX_LIST_START))).unwrap_or(1)
        });
        self.lists.push(ListFrame {
            ordered: first.is_some(),
            start,
            items: Vec::new(),
        });
    }

    /// Text written before a nested list belongs to the item that holds the list.
    fn stash_item_text(&mut self) {
        if self.spans.is_empty() {
            return;
        }
        let spans = std::mem::take(&mut self.spans);
        if let Some(item) = self.lists.last_mut().and_then(|l| l.items.last_mut()) {
            item.spans.extend(spans);
        }
    }

    fn start_item(&mut self) {
        self.spend();
        self.spans.clear();
        if self.overflow == 0
            && let Some(list) = self.lists.last_mut()
        {
            list.items.push(ListItem::default());
        }
    }

    fn end_item(&mut self) {
        let spans = std::mem::take(&mut self.spans);
        let Some(list) = self.lists.last_mut() else {
            return;
        };
        if self.overflow > 0 {
            list.items.push(ListItem {
                spans,
                children: Vec::new(),
            });
        } else if let Some(item) = list.items.last_mut() {
            item.spans.extend(spans);
        }
    }

    fn end_list(&mut self) {
        if self.overflow > 0 {
            self.overflow -= 1;
            return;
        }
        let Some(frame) = self.lists.pop() else {
            return;
        };
        let block = Block::List {
            ordered: frame.ordered,
            start: frame.start,
            items: frame.items,
        };
        match self.lists.last_mut().and_then(|l| l.items.last_mut()) {
            Some(parent) => parent.children.push(block),
            None => self.blocks.push(block),
        }
    }

    fn start_table(&mut self) {
        if self.lists.is_empty() {
            self.table = Some(TableFrame::default());
        } else {
            self.flat_table = true;
        }
    }

    fn end_cell(&mut self) {
        if self.flat_table {
            self.spans.push(Span::plain(" "));
            return;
        }
        self.spend();
        let cell = std::mem::take(&mut self.spans);
        if let Some(t) = self.table.as_mut() {
            t.row.push(cell);
        }
    }

    fn end_table(&mut self) {
        self.flat_table = false;
        if let Some(t) = self.table.take() {
            self.blocks.push(Block::Table {
                header: t.header,
                rows: t.rows,
            });
        }
    }

    fn end_html(&mut self) {
        let Some(html) = self.html.take() else { return };
        if is_page_break_comment(&html) && self.lists.is_empty() {
            self.blocks.push(Block::PageBreak);
        } else if !is_own_comment(&html) {
            self.note_dropped(MarkdownDroppedKind::RawHtml);
        }
    }
}

fn is_page_break_comment(html: &str) -> bool {
    let compact: String = html.chars().filter(|c| !c.is_whitespace()).collect();
    let mark: String = PAGE_BREAK_MARK
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    compact.eq_ignore_ascii_case(&mark)
}

fn is_own_comment(html: &str) -> bool {
    let trimmed = html.trim();
    trimmed.is_empty() || trimmed == SEPARATOR_MARK || is_page_break_comment(trimmed)
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}
