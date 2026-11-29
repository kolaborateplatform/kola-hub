//! Outline and word count.

use serde::{Deserialize, Serialize};

use crate::model::{Block, Document, Span, spans_text};

/// One heading in the outline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineEntry {
    /// Index of the heading in the document's top level blocks.
    pub block: usize,
    /// Heading level, 1 to 6.
    pub level: u8,
    /// The heading text.
    pub text: String,
}

/// The headings of a document, in order.
pub fn outline(doc: &Document) -> Vec<OutlineEntry> {
    doc.blocks
        .iter()
        .enumerate()
        .filter_map(|(block, b)| match b {
            Block::Heading { level, spans } => Some(OutlineEntry {
                block,
                level: *level,
                text: spans_text(spans),
            }),
            _ => None,
        })
        .collect()
}

/// Words in a document: every run of text between spaces that holds a letter or digit. Picture
/// descriptions and link addresses are not counted.
pub fn word_count(doc: &Document) -> usize {
    doc.blocks.iter().map(block_words).sum()
}

fn spans_words(spans: &[Span]) -> usize {
    let mut count = 0;
    let mut in_word = false;
    let mut has_alnum = false;
    // Words may span styled runs ("**un**believable"), so walk the characters of all spans together.
    for c in spans.iter().flat_map(|s| s.text.chars()) {
        if c.is_whitespace() {
            count += usize::from(in_word && has_alnum);
            in_word = false;
            has_alnum = false;
        } else {
            in_word = true;
            has_alnum |= c.is_alphanumeric();
        }
    }
    count + usize::from(in_word && has_alnum)
}

fn block_words(block: &Block) -> usize {
    match block {
        Block::Heading { spans, .. } | Block::Paragraph { spans } => spans_words(spans),
        Block::List { items, .. } => items
            .iter()
            .map(|i| spans_words(&i.spans) + i.children.iter().map(block_words).sum::<usize>())
            .sum(),
        Block::Table { header, rows } => header
            .iter()
            .chain(rows.iter().flatten())
            .map(|c| spans_words(c))
            .sum(),
        Block::Picture { .. } | Block::PageBreak => 0,
    }
}
