//! The body of a Word document turned into blocks, with a count of what could not be kept.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::docx_parts::{Numbering, Rel, StyleKind, Styles};
use crate::docx_xml::{Item, attr, walk};
use crate::error::{DocsError, Result};
use crate::model::{
    Block, Budget, ListItem, MAX_LIST_DEPTH, MAX_NAME_BYTES, Span, normalize_spans, table_room,
};

/// Most top level blocks read from one file. More are left out.
pub const MAX_BLOCKS: usize = 200_000;

/// Kinds of content a Word file can hold that Docs does not keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftOutKind {
    /// Tracked changes. Inserted text is kept and deleted text is dropped.
    TrackedChanges,
    /// Comments.
    Comments,
    /// Footnotes and endnotes.
    Footnotes,
    /// Text boxes.
    TextBoxes,
    /// Equations.
    Equations,
    /// Shapes, charts and diagrams.
    Drawings,
    /// Pictures in a format we do not read, too big, missing, or kept outside the file.
    Pictures,
    /// Embedded objects and old style pictures.
    Objects,
    /// Headers and footers.
    HeadersFooters,
    /// Merged table cells. The cells are kept unmerged.
    MergedCells,
    /// Tables inside tables. Their text is kept in the cell.
    NestedTables,
    /// Macros.
    Macros,
    /// Links that are not web or mail addresses.
    Links,
    /// Content past the most blocks we read.
    TooLong,
}

/// One kind of content left out and how many times it came up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    /// What was left out.
    pub kind: LeftOutKind,
    /// How many times.
    pub count: usize,
}

/// Everything the body reader needs to know about the rest of the file.
pub(crate) struct Env<'a> {
    pub rels: HashMap<String, Rel>,
    pub styles: &'a Styles,
    pub numbering: &'a Numbering,
}

/// Turns a picture relationship id and its description into a project name, or None to leave it out.
pub(crate) type Resolver<'a> = dyn FnMut(&str, &str) -> Result<Option<String>> + 'a;

pub(crate) fn read_body(
    xml: &[u8],
    env: &Env<'_>,
    resolve: &mut Resolver<'_>,
) -> Result<(Vec<Block>, BTreeMap<LeftOutKind, usize>)> {
    let mut w = Walker::new(env, resolve);
    walk(xml, |item| {
        w.item(item);
        w.error.is_none() && !w.full
    })?;
    if let Some(e) = w.error.take() {
        return Err(e);
    }
    w.finish_all();
    Ok((w.blocks, w.left))
}

#[derive(Default)]
struct Para {
    style: Option<String>,
    num_id: Option<String>,
    ilvl: Option<u8>,
    outline: Option<u8>,
    break_before: bool,
    break_after: bool,
    spans: Vec<Span>,
    pictures: Vec<(String, String)>,
}

#[derive(Default)]
struct Drawing {
    rid: Option<String>,
    alt: String,
    shape: bool,
    counted: bool,
}

struct ListEntry {
    level: u8,
    ordered: bool,
    start: u32,
    spans: Vec<Span>,
}

#[derive(Default)]
struct TableAcc {
    rows: Vec<Vec<Vec<Span>>>,
    row: Vec<Vec<Span>>,
}

struct Walker<'a, 'r> {
    env: &'a Env<'a>,
    resolve: &'a mut Resolver<'r>,
    blocks: Vec<Block>,
    left: BTreeMap<LeftOutKind, usize>,
    error: Option<DocsError>,
    full: bool,
    budget: Budget,
    skip_depth: usize,
    para: Option<Para>,
    in_ppr: bool,
    in_rpr: bool,
    in_text: bool,
    bold: bool,
    italic: bool,
    para_bold: bool,
    para_italic: bool,
    link: Option<String>,
    text: String,
    drawing: Option<Drawing>,
    tbl_depth: usize,
    table: Option<TableAcc>,
    cell: Vec<Span>,
    list_run: Vec<ListEntry>,
}

fn flag_on(attrs: &[(String, String)]) -> bool {
    !matches!(attr(attrs, "val"), Some("0" | "false" | "off" | "none"))
}

impl<'a, 'r> Walker<'a, 'r> {
    fn new(env: &'a Env<'a>, resolve: &'a mut Resolver<'r>) -> Self {
        Self {
            env,
            resolve,
            blocks: Vec::new(),
            left: BTreeMap::new(),
            error: None,
            full: false,
            budget: Budget::new(),
            skip_depth: 0,
            para: None,
            in_ppr: false,
            in_rpr: false,
            in_text: false,
            bold: false,
            italic: false,
            para_bold: false,
            para_italic: false,
            link: None,
            text: String::new(),
            drawing: None,
            tbl_depth: 0,
            table: None,
            cell: Vec::new(),
            list_run: Vec::new(),
        }
    }

    /// Spends one piece of the document budget. Past it, the rest of the file is left out.
    fn spend(&mut self) -> bool {
        if self.budget.take() {
            return true;
        }
        if !self.full {
            self.tally(LeftOutKind::TooLong);
        }
        self.full = true;
        false
    }

    fn tally(&mut self, kind: LeftOutKind) {
        *self.left.entry(kind).or_insert(0) += 1;
    }

    fn item(&mut self, item: Item) {
        match item {
            Item::Open { name, attrs, empty } => {
                if self.skip_depth > 0 {
                    self.skip_depth += usize::from(!empty);
                    return;
                }
                self.open(&name, &attrs, empty);
                if empty && self.skip_depth == 0 {
                    self.close(&name);
                }
            }
            Item::Close { name } => {
                if self.skip_depth > 0 {
                    self.skip_depth -= 1;
                    return;
                }
                self.close(&name);
            }
            Item::Text(t) => {
                if self.in_text && self.skip_depth == 0 {
                    self.text.push_str(&t);
                }
            }
        }
    }

    fn open(&mut self, name: &str, attrs: &[(String, String)], empty: bool) {
        match name {
            "txbxContent" => self.skip(LeftOutKind::TextBoxes, empty),
            "oMath" | "oMathPara" => self.skip(LeftOutKind::Equations, empty),
            "del" | "moveFrom" => self.skip(LeftOutKind::TrackedChanges, empty),
            "object" | "pict" => self.skip(LeftOutKind::Objects, empty),
            "Fallback" => self.skip_depth = usize::from(!empty),
            "ins" => self.tally(LeftOutKind::TrackedChanges),
            "commentReference" => self.tally(LeftOutKind::Comments),
            "footnoteReference" | "endnoteReference" => self.tally(LeftOutKind::Footnotes),
            "headerReference" | "footerReference" => self.tally(LeftOutKind::HeadersFooters),
            "p" => {
                self.para = Some(Para::default());
                self.para_bold = false;
                self.para_italic = false;
            }
            "pPr" => self.in_ppr = true,
            "rPr" if !self.in_ppr => self.in_rpr = true,
            "r" => {
                self.bold = self.para_bold;
                self.italic = self.para_italic;
            }
            "t" => {
                self.in_text = true;
                self.text.clear();
            }
            "hyperlink" => self.start_link(attrs),
            "drawing" => self.drawing = Some(Drawing::default()),
            "tbl" => self.start_table(),
            "tr" if self.tbl_depth == 1 => {
                if let Some(t) = self.table.as_mut() {
                    t.row.clear();
                }
            }
            "tc" if self.tbl_depth == 1 => self.cell.clear(),
            "gridSpan" if attr(attrs, "val").is_some_and(|v| v != "1") => {
                self.tally(LeftOutKind::MergedCells)
            }
            "vMerge" => self.tally(LeftOutKind::MergedCells),
            _ => self.open_inline(name, attrs),
        }
    }

    fn open_inline(&mut self, name: &str, attrs: &[(String, String)]) {
        let val = attr(attrs, "val");
        match name {
            "pStyle" if self.in_ppr => self.paragraph_style(val),
            "numId" if self.in_ppr => self.with_para(|p| p.num_id = val.map(str::to_string)),
            "ilvl" if self.in_ppr => self.with_para(|p| p.ilvl = val.and_then(|v| v.parse().ok())),
            "outlineLvl" if self.in_ppr => {
                self.with_para(|p| p.outline = val.and_then(|v| v.parse().ok()))
            }
            "pageBreakBefore" if self.in_ppr && flag_on(attrs) => {
                self.with_para(|p| p.break_before = true)
            }
            "rStyle" if self.in_rpr => self.apply_char_style(val),
            "b" if self.in_rpr => self.bold = flag_on(attrs),
            "i" if self.in_rpr => self.italic = flag_on(attrs),
            "tab" => self.add_text(" "),
            "noBreakHyphen" => self.add_text("-"),
            "br" | "cr" if attr(attrs, "type") == Some("page") => {
                self.with_para(|p| p.break_after = true)
            }
            "br" | "cr" => self.add_text(" "),
            "docPr" => {
                self.with_drawing(|d| d.alt = attr(attrs, "descr").unwrap_or("").to_string())
            }
            "blip" => self.with_drawing(|d| d.rid = attr(attrs, "embed").map(str::to_string)),
            "wsp" | "wgp" | "chart" | "relIds" => self.with_drawing(|d| d.shape = true),
            _ => {}
        }
    }

    /// Bold and italic from a paragraph style apply to every run that does not say otherwise.
    fn paragraph_style(&mut self, val: Option<&str>) {
        // A heading is bold by its look, and Docs already shows headings as such, so its
        // style adds nothing to the text.
        let heading = val.is_some_and(|v| matches!(self.env.styles.kind(v), StyleKind::Heading(_)));
        let inherited = val
            .filter(|_| !heading)
            .map(|v| self.env.styles.inherited(v))
            .unwrap_or_default();
        self.para_bold = inherited.bold.unwrap_or(false);
        self.para_italic = inherited.italic.unwrap_or(false);
        self.with_para(|p| p.style = val.map(str::to_string));
    }

    /// A character style sits between the paragraph style and the run's own settings.
    fn apply_char_style(&mut self, val: Option<&str>) {
        let inherited = val
            .map(|v| self.env.styles.inherited(v))
            .unwrap_or_default();
        self.bold = inherited.bold.unwrap_or(self.para_bold);
        self.italic = inherited.italic.unwrap_or(self.para_italic);
    }

    fn skip(&mut self, kind: LeftOutKind, empty: bool) {
        self.tally(kind);
        if kind == LeftOutKind::TextBoxes
            && let Some(d) = self.drawing.as_mut()
        {
            d.counted = true;
        }
        self.skip_depth = usize::from(!empty);
    }

    fn with_para(&mut self, f: impl FnOnce(&mut Para)) {
        if let Some(p) = self.para.as_mut() {
            f(p);
        }
    }

    fn with_drawing(&mut self, f: impl FnOnce(&mut Drawing)) {
        if let Some(d) = self.drawing.as_mut() {
            f(d);
        }
    }

    fn start_link(&mut self, attrs: &[(String, String)]) {
        let rel = attr(attrs, "id").and_then(|id| self.env.rels.get(id));
        let Some(rel) = rel.filter(|r| r.external) else {
            return;
        };
        let lower = rel.target.to_ascii_lowercase();
        // Every run of text keeps its own copy of the link, so a long one is refused here.
        let web = lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("mailto:");
        if web && rel.target.len() <= MAX_NAME_BYTES {
            self.link = Some(rel.target.clone());
        } else {
            self.tally(LeftOutKind::Links);
        }
    }

    fn start_table(&mut self) {
        self.tbl_depth += 1;
        if self.tbl_depth == 1 {
            self.flush_list();
            self.table = Some(TableAcc::default());
        } else {
            self.tally(LeftOutKind::NestedTables);
        }
    }

    fn close(&mut self, name: &str) {
        match name {
            "pPr" => self.in_ppr = false,
            "rPr" => self.in_rpr = false,
            "t" => {
                self.in_text = false;
                let text = std::mem::take(&mut self.text);
                self.add_text(&text);
            }
            "hyperlink" => self.link = None,
            "drawing" => self.finish_drawing(),
            "p" => self.end_para(),
            "tc" => self.end_cell(),
            "tr" if self.tbl_depth == 1 => {
                if let Some(t) = self.table.as_mut() {
                    let row = std::mem::take(&mut t.row);
                    t.rows.push(row);
                }
            }
            "tbl" => self.end_table(),
            _ => {}
        }
    }

    fn add_text(&mut self, text: &str) {
        if text.is_empty() || !self.spend() {
            return;
        }
        let span = Span {
            text: text.to_string(),
            bold: self.bold,
            italic: self.italic,
            link: self.link.clone(),
        };
        self.with_para(|p| p.spans.push(span));
    }

    fn finish_drawing(&mut self) {
        let Some(d) = self.drawing.take() else { return };
        let Some(rid) = d.rid else {
            if d.shape && !d.counted {
                self.tally(LeftOutKind::Drawings);
            }
            return;
        };
        match (self.resolve)(&rid, &d.alt) {
            Ok(Some(name)) => self.with_para(|p| p.pictures.push((name, d.alt))),
            Ok(None) => self.tally(LeftOutKind::Pictures),
            Err(e) => self.error = Some(e),
        }
    }

    fn end_cell(&mut self) {
        if self.tbl_depth > 1 {
            self.cell.push(Span::plain(" "));
            return;
        }
        if !self.spend() {
            return;
        }
        if let Some(t) = self.table.as_mut() {
            t.row.push(std::mem::take(&mut self.cell));
        }
    }

    fn end_table(&mut self) {
        self.tbl_depth = self.tbl_depth.saturating_sub(1);
        if self.tbl_depth > 0 {
            return;
        }
        let Some(mut t) = self.table.take() else {
            return;
        };
        if t.rows.is_empty() {
            return;
        }
        let mut header = t.rows.remove(0);
        let widest = t.rows.iter().map(Vec::len).chain([header.len()]).max();
        let widest = widest.unwrap_or(0);
        let (width, rows) = table_room(widest, t.rows.len());
        if (width, rows) != (widest, t.rows.len()) {
            self.tally(LeftOutKind::TooLong);
            header.truncate(width);
            t.rows.truncate(rows);
            t.rows.iter_mut().for_each(|row| row.truncate(width));
        }
        self.push_block(Block::Table {
            header,
            rows: t.rows,
        });
    }

    fn end_para(&mut self) {
        let Some(mut p) = self.para.take() else {
            return;
        };
        if self.tbl_depth > 0 {
            self.end_cell_para(p);
            return;
        }
        if p.break_before {
            self.push_block(Block::PageBreak);
        }
        let spans = normalize_spans(std::mem::take(&mut p.spans), true);
        if !spans.is_empty() {
            self.place(&p, spans);
        }
        for (name, alt) in p.pictures {
            self.push_block(Block::Picture { name, alt });
        }
        if p.break_after {
            self.push_block(Block::PageBreak);
        }
    }

    fn end_cell_para(&mut self, p: Para) {
        let spans = normalize_spans(p.spans, true);
        if !spans.is_empty() {
            if !self.cell.is_empty() {
                self.cell.push(Span::plain(" "));
            }
            self.cell.extend(spans);
        }
        for _ in &p.pictures {
            self.tally(LeftOutKind::Pictures);
        }
    }

    fn place(&mut self, p: &Para, spans: Vec<Span>) {
        let styles = self.env.styles;
        let kind = p
            .style
            .as_deref()
            .map_or(StyleKind::Plain, |s| styles.kind(s));
        if let StyleKind::Heading(level) = kind {
            return self.push_block(Block::Heading { level, spans });
        }
        if let Some(level) = p.outline.filter(|l| *l < 6) {
            return self.push_block(Block::Heading {
                level: level + 1,
                spans,
            });
        }
        // A list number set on the paragraph wins; "0" there means no list at all.
        let from_style = p.style.as_deref().map(|s| styles.inherited(s));
        let (num_id, style_ilvl) = match (&p.num_id, from_style) {
            (Some(id), _) => (Some(id.clone()), None),
            (None, Some(i)) => (i.num_id, i.ilvl),
            _ => (None, None),
        };
        let ilvl = p.ilvl.or(style_ilvl).unwrap_or(0);
        let level = ilvl.min(MAX_LIST_DEPTH as u8 - 1);
        let entry = match (num_id.as_deref().filter(|n| *n != "0"), kind) {
            (Some(id), _) => Some(self.env.numbering.level(id, ilvl)),
            (None, StyleKind::Bullet) => Some((false, 1)),
            (None, StyleKind::Numbered) => Some((true, 1)),
            _ => None,
        };
        match entry {
            Some(_) if !self.spend() => {}
            Some((ordered, start)) => self.list_run.push(ListEntry {
                level,
                ordered,
                start,
                spans,
            }),
            None => self.push_block(Block::Paragraph { spans }),
        }
    }

    fn push_block(&mut self, block: Block) {
        self.flush_list();
        self.push_raw(block);
    }

    fn push_raw(&mut self, block: Block) {
        if self.blocks.len() >= MAX_BLOCKS {
            if !self.full {
                self.tally(LeftOutKind::TooLong);
            }
            self.full = true;
            return;
        }
        self.blocks.push(block);
    }

    fn flush_list(&mut self) {
        if self.list_run.is_empty() {
            return;
        }
        let entries = std::mem::take(&mut self.list_run);
        for block in build_lists(entries) {
            self.push_raw(block);
        }
    }

    fn finish_all(&mut self) {
        self.flush_list();
    }
}

struct Frame {
    level: u8,
    ordered: bool,
    start: u32,
    items: Vec<ListItem>,
}

fn pop_frame(stack: &mut Vec<Frame>, out: &mut Vec<Block>) {
    let Some(f) = stack.pop() else { return };
    let block = Block::List {
        ordered: f.ordered,
        start: f.start,
        items: f.items,
    };
    match stack.last_mut().and_then(|p| p.items.last_mut()) {
        Some(parent) => parent.children.push(block),
        None => out.push(block),
    }
}

/// Paragraphs with list levels become nested lists.
fn build_lists(entries: Vec<ListEntry>) -> Vec<Block> {
    let mut out = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    for e in entries {
        while stack.last().is_some_and(|t| t.level > e.level) {
            pop_frame(&mut stack, &mut out);
        }
        let same_level = stack.last().is_some_and(|t| t.level == e.level);
        if same_level && stack.last().is_some_and(|t| t.ordered != e.ordered) {
            pop_frame(&mut stack, &mut out);
        }
        if !stack.last().is_some_and(|t| t.level == e.level) {
            stack.push(Frame {
                level: e.level,
                ordered: e.ordered,
                start: e.start,
                items: Vec::new(),
            });
        }
        if let Some(top) = stack.last_mut() {
            top.items.push(ListItem {
                spans: e.spans,
                children: Vec::new(),
            });
        }
    }
    while !stack.is_empty() {
        pop_frame(&mut stack, &mut out);
    }
    out
}
