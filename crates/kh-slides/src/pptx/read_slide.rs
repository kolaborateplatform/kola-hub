//! Pulls the text, tables and a count of everything else out of one slide (or notes page).

use std::collections::BTreeMap;

use super::read::LeftOutKind;
use super::read_xml::{Item, attr, is_on, walk};
use crate::error::SlidesError;

/// Longest paragraph kept while reading, in characters. The model cuts it shorter later.
const MAX_PARA_CHARS: usize = 1_200;
/// Most paragraphs kept from one shape.
const MAX_PARAS_PER_SHAPE: usize = 200;
/// Most text kept from one slide, in characters.
const MAX_SLIDE_CHARS: usize = 1_000_000;
/// Most table rows and columns kept while reading.
const MAX_ROWS_READ: usize = 200;
const MAX_COLS_READ: usize = 64;

pub(super) type Counts = BTreeMap<LeftOutKind, usize>;

pub(super) fn bump(counts: &mut Counts, kind: LeftOutKind, by: usize) {
    if by > 0 {
        let slot = counts.entry(kind).or_insert(0);
        *slot = slot.saturating_add(by);
    }
}

/// What a text shape is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Title,
    Subtitle,
    Body,
    /// A text box that is not a placeholder.
    Plain,
    /// Date, footer, slide number and the like. Not content.
    Ignore,
}

/// One paragraph: its list level and its text.
pub(super) type Para = (u32, String);

/// A shape's text.
#[derive(Debug, Clone)]
pub(super) struct Block {
    pub role: Role,
    pub paras: Vec<Para>,
}

/// What one slide held.
#[derive(Debug, Default)]
pub(super) struct SlideText {
    pub hidden: bool,
    /// A title-slide placeholder was present.
    pub cover: bool,
    pub blocks: Vec<Block>,
    pub table: Option<Vec<Vec<String>>>,
}

struct Shape {
    role: Role,
    is_placeholder: bool,
    paras: Vec<Para>,
}

struct Table {
    keep: bool,
    rows: Vec<Vec<String>>,
    row: Vec<String>,
    cell: Option<String>,
}

struct Reader {
    out: SlideText,
    counts: Counts,
    shape: Option<Shape>,
    table: Option<Table>,
    tables_seen: usize,
    para: Option<(u32, String, bool)>,
    in_text: bool,
    kept_chars: usize,
    timing: bool,
}

impl Reader {
    fn open(&mut self, name: &str, attrs: &[(String, String)]) {
        match name {
            "sld" => self.out.hidden = matches!(attr(attrs, "show"), Some("0" | "false")),
            "sp" => {
                self.shape = Some(Shape {
                    role: Role::Plain,
                    is_placeholder: false,
                    paras: Vec::new(),
                });
            }
            "ph" => self.placeholder(attr(attrs, "type")),
            "cxnSp" => bump(&mut self.counts, LeftOutKind::Shapes, 1),
            "pic" => bump(&mut self.counts, LeftOutKind::Pictures, 1),
            "videoFile" | "audioFile" => bump(&mut self.counts, LeftOutKind::Media, 1),
            "graphicData" => self.frame(attr(attrs, "uri").unwrap_or("")),
            "tbl" => {
                let keep = self.tables_seen == 0;
                if !keep {
                    bump(&mut self.counts, LeftOutKind::ExtraTables, 1);
                }
                self.tables_seen += 1;
                self.table = Some(Table {
                    keep,
                    rows: Vec::new(),
                    row: Vec::new(),
                    cell: None,
                });
            }
            "tr" => {
                if let Some(t) = &mut self.table {
                    t.row = Vec::new();
                }
            }
            "tc" => {
                if let Some(t) = &mut self.table {
                    t.cell = Some(String::new());
                }
            }
            "p" => self.para = Some((0, String::new(), false)),
            "pPr" => {
                if let Some(p) = &mut self.para {
                    p.0 = attr(attrs, "lvl").and_then(|v| v.parse().ok()).unwrap_or(0);
                }
            }
            "rPr" => {
                let title = self.shape.as_ref().is_some_and(|s| s.role == Role::Title);
                let styled = is_on(attr(attrs, "b"))
                    || is_on(attr(attrs, "i"))
                    || attr(attrs, "u").is_some_and(|u| u != "none");
                if styled && !title && self.table.is_none() {
                    bump(&mut self.counts, LeftOutKind::TextStyle, 1);
                }
            }
            "t" => self.in_text = self.para.is_some(),
            "br" | "tab" => self.push_text(" "),
            "transition" | "timing" => self.timing = true,
            _ => {}
        }
    }

    fn placeholder(&mut self, kind: Option<&str>) {
        let Some(shape) = &mut self.shape else {
            return;
        };
        shape.is_placeholder = true;
        shape.role = match kind {
            Some("title") => Role::Title,
            Some("ctrTitle") => {
                self.out.cover = true;
                Role::Title
            }
            Some("subTitle") => {
                self.out.cover = true;
                Role::Subtitle
            }
            None | Some("body" | "obj") => Role::Body,
            Some(_) => Role::Ignore,
        };
    }

    fn frame(&mut self, uri: &str) {
        if uri.ends_with("/table") {
            return;
        }
        let kind = if uri.ends_with("/chart") {
            LeftOutKind::Charts
        } else {
            LeftOutKind::Objects
        };
        bump(&mut self.counts, kind, 1);
    }

    fn push_text(&mut self, text: &str) {
        if !self.in_text && text != " " {
            return;
        }
        if let Some(p) = &mut self.para {
            if p.1.chars().count() >= MAX_PARA_CHARS {
                p.2 = true;
            } else {
                p.1.push_str(text);
            }
        }
    }

    fn close(&mut self, name: &str) {
        match name {
            "t" => self.in_text = false,
            "p" => self.end_paragraph(),
            "tc" => {
                if let Some(t) = &mut self.table
                    && let Some(cell) = t.cell.take()
                {
                    if t.row.len() < MAX_COLS_READ {
                        t.row.push(cell);
                    } else {
                        bump(&mut self.counts, LeftOutKind::CutText, 1);
                    }
                }
            }
            "tr" => {
                if let Some(t) = &mut self.table {
                    let row = std::mem::take(&mut t.row);
                    if t.rows.len() < MAX_ROWS_READ {
                        t.rows.push(row);
                    } else {
                        bump(&mut self.counts, LeftOutKind::CutText, 1);
                    }
                }
            }
            "tbl" => {
                if let Some(t) = self.table.take()
                    && t.keep
                {
                    self.out.table = Some(t.rows);
                }
            }
            "sp" => self.end_shape(),
            _ => {}
        }
    }

    fn end_paragraph(&mut self) {
        self.in_text = false;
        let Some((level, raw, clipped)) = self.para.take() else {
            return;
        };
        if clipped {
            bump(&mut self.counts, LeftOutKind::CutText, 1);
        }
        let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return;
        }
        if let Some(t) = &mut self.table {
            if let Some(cell) = &mut t.cell {
                if !cell.is_empty() {
                    cell.push(' ');
                }
                cell.push_str(&text);
            }
            return;
        }
        let Some(shape) = &mut self.shape else {
            return;
        };
        let size = text.chars().count();
        if shape.paras.len() >= MAX_PARAS_PER_SHAPE || self.kept_chars + size > MAX_SLIDE_CHARS {
            bump(&mut self.counts, LeftOutKind::CutText, 1);
            return;
        }
        self.kept_chars += size;
        shape.paras.push((level, text));
    }

    fn end_shape(&mut self) {
        let Some(shape) = self.shape.take() else {
            return;
        };
        if shape.role == Role::Ignore {
            return;
        }
        if shape.paras.is_empty() {
            if !shape.is_placeholder {
                bump(&mut self.counts, LeftOutKind::Shapes, 1);
            }
            return;
        }
        self.out.blocks.push(Block {
            role: shape.role,
            paras: shape.paras,
        });
    }
}

/// Reads one slide or notes page. The counts are what the file had that cannot be kept.
pub(super) fn read_slide(xml: &[u8]) -> Result<(SlideText, Counts), SlidesError> {
    let mut reader = Reader {
        out: SlideText::default(),
        counts: Counts::new(),
        shape: None,
        table: None,
        tables_seen: 0,
        para: None,
        in_text: false,
        kept_chars: 0,
        timing: false,
    };
    walk(xml, |item| match item {
        Item::Open { name, attrs, .. } => reader.open(&name, &attrs),
        Item::Close { name } => reader.close(&name),
        Item::Text(text) => {
            if reader.in_text {
                reader.push_text(&text);
            }
        }
    })?;
    if reader.timing {
        bump(&mut reader.counts, LeftOutKind::Animations, 1);
    }
    Ok((reader.out, reader.counts))
}

#[cfg(test)]
mod cut_tests {
    use super::*;

    #[test]
    fn rows_and_cells_past_the_limit_are_counted() {
        let cell = "<a:tc><a:p><a:r><a:t>x</a:t></a:r></a:p></a:tc>";
        let wide = format!("<a:tr>{}</a:tr>", cell.repeat(MAX_COLS_READ + 1));
        let tall = format!("<a:tr>{cell}</a:tr>").repeat(MAX_ROWS_READ);
        let xml =
            format!("<p:sld><p:graphicFrame><a:tbl>{wide}{tall}</a:tbl></p:graphicFrame></p:sld>");
        let (_, counts) = read_slide(xml.as_bytes()).expect("reads");
        assert_eq!(counts.get(&LeftOutKind::CutText), Some(&2));
    }
}
