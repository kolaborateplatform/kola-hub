//! Document model to Markdown. Reading the result back gives the same normalised document.

use std::io::Write;

use crate::error::Result;
use crate::markdown_read::PAGE_BREAK_MARK;
use crate::model::{Block, Document, ListItem, MAX_LIST_DEPTH, Span};

/// Marks nothing, but keeps two styled runs from fusing into one run of `*` characters.
const SEPARATOR: &str = "<!---->";

/// Write a document as Markdown.
pub fn write_markdown<W: Write>(doc: &Document, out: &mut W) -> Result<()> {
    out.write_all(to_markdown(doc).as_bytes())?;
    Ok(())
}

/// A document as Markdown text, with blank lines between blocks and one newline at the end.
pub fn to_markdown(doc: &Document) -> String {
    let doc = doc.normalized();
    let parts: Vec<String> = doc.blocks.iter().map(|b| block_text(b, 0)).collect();
    if parts.is_empty() {
        return String::new();
    }
    let mut text = parts.join("\n\n");
    text.push('\n');
    text
}

fn block_text(block: &Block, depth: usize) -> String {
    match block {
        Block::Heading { level, spans } => {
            format!("{} {}", "#".repeat(usize::from(*level)), inline(spans))
        }
        Block::Paragraph { spans } => inline(spans),
        Block::List {
            ordered,
            start,
            items,
        } => list_text(*ordered, *start, items, depth),
        Block::Table { header, rows } => table_text(header, rows),
        Block::Picture { name, alt } => format!("![{}]({})", escape_plain(alt), destination(name)),
        Block::PageBreak => PAGE_BREAK_MARK.to_string(),
    }
}

fn list_text(ordered: bool, start: u32, items: &[ListItem], depth: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let marker = if ordered {
            format!("{}. ", u64::from(start) + i as u64)
        } else {
            "- ".to_string()
        };
        let pad = " ".repeat(marker.len());
        lines.push(
            format!("{marker}{}", inline(&item.spans))
                .trim_end()
                .to_string(),
        );
        if depth + 1 >= MAX_LIST_DEPTH {
            continue;
        }
        for child in &item.children {
            for line in block_text(child, depth + 1).lines() {
                lines.push(format!("{pad}{line}"));
            }
        }
    }
    lines.join("\n")
}

fn table_text(header: &[Vec<Span>], rows: &[Vec<Vec<Span>>]) -> String {
    let row = |cells: &[Vec<Span>]| {
        let cells: Vec<String> = cells
            .iter()
            .map(|c| {
                if c.is_empty() {
                    " ".to_string()
                } else {
                    format!(" {} ", inline(c))
                }
            })
            .collect();
        format!("|{}|", cells.join("|"))
    };
    let rule = format!("|{}|", vec![" --- "; header.len()].join("|"));
    let mut lines = vec![row(header), rule];
    lines.extend(rows.iter().map(|r| row(r)));
    lines.join("\n")
}

/// Inline text for one block's spans.
fn inline(spans: &[Span]) -> String {
    let mut out = String::new();
    let mut closed_emphasis = false;
    let mut i = 0;
    while i < spans.len() {
        let link = spans[i].link.as_deref();
        let run_end = i + spans[i..]
            .iter()
            .take_while(|s| s.link.as_deref() == link)
            .count();
        let run = &spans[i..run_end];
        if link.is_some() {
            out.push('[');
            closed_emphasis = false;
        }
        for (k, span) in run.iter().enumerate() {
            let first = i == 0 && k == 0;
            let last = run_end == spans.len() && k + 1 == run.len();
            write_span(&mut out, span, first, last, &mut closed_emphasis);
        }
        if let Some(url) = link {
            out.push_str("](");
            out.push_str(&destination(url));
            out.push(')');
            closed_emphasis = false;
        }
        i = run_end;
    }
    out
}

fn write_span(out: &mut String, span: &Span, first: bool, last: bool, closed_emphasis: &mut bool) {
    let mark = match (span.bold, span.italic) {
        (true, true) => "***",
        (true, false) => "**",
        (false, true) => "*",
        (false, false) => "",
    };
    if !mark.is_empty() && *closed_emphasis {
        out.push_str(SEPARATOR);
    }
    out.push_str(mark);
    out.push_str(&escape(&span.text, first, last));
    out.push_str(mark);
    *closed_emphasis = !mark.is_empty();
}

/// Characters that are always escaped, because they can start a mark anywhere in a line.
const ALWAYS: &[char] = &['\\', '*', '_', '[', ']', '<', '>', '`', '|', '&', '~'];

fn escape_plain(text: &str) -> String {
    escape(text, false, false)
}

/// Escape text. Characters that only matter at the start or end of a block are escaped there only,
/// so ordinary prose such as "issue #4" stays clean.
fn escape(text: &str, block_start: bool, block_end: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let digits = if block_start {
        chars.iter().take_while(|c| c.is_ascii_digit()).count()
    } else {
        0
    };
    let mut out = String::with_capacity(text.len() + 4);
    for (i, &c) in chars.iter().enumerate() {
        let at_start = block_start && i == 0;
        let at_end = i + 1 == chars.len();
        let numbered = block_start && digits > 0 && i == digits && (c == '.' || c == ')');
        let escape_it = ALWAYS.contains(&c)
            || (at_start && matches!(c, '#' | '+' | '-'))
            || (block_end && at_end && c == '#')
            || numbered
            || (c == '!' && at_end);
        if escape_it {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A link or picture target that reads back unchanged.
fn destination(url: &str) -> String {
    if url.contains(' ') {
        return format!("<{}>", url.replace('\\', "\\\\"));
    }
    let mut out = String::with_capacity(url.len());
    for c in url.chars() {
        if matches!(c, '\\' | '(' | ')' | '&') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
