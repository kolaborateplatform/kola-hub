//! Find and replace over the text of a document.
//!
//! A match lies inside one run of text with one style. Text split between a bold and a plain run
//! is not found as one match, but whole word checks look at the neighbouring runs.

use serde::{Deserialize, Serialize};

use crate::model::{Block, Document, ListItem, Span};

/// Longest search text we accept, in characters.
pub const MAX_QUERY_CHARS: usize = 1000;
/// Most matches listed by [`find_all`].
pub const MAX_MATCHES: usize = 10_000;

/// How to compare.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindOptions {
    /// Capital letters must match.
    #[serde(default)]
    pub match_case: bool,
    /// Match whole words only.
    #[serde(default)]
    pub whole_word: bool,
}

/// One place the search text was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindMatch {
    /// Position among all matches, counting from 0. Pass it to [`replace_one`].
    pub ordinal: usize,
    /// Index of the top level block that holds the match.
    pub block: usize,
    /// The text around the match, for showing in a list.
    pub context: String,
}

const CONTEXT_CHARS: usize = 30;

/// Every match, in reading order, up to [`MAX_MATCHES`].
pub fn find_all(doc: &Document, query: &str, opts: FindOptions) -> Vec<FindMatch> {
    let q = query_chars(query);
    let mut found = Vec::new();
    if q.is_empty() {
        return found;
    }
    for (block, b) in doc.blocks.iter().enumerate() {
        for_each_group(b, &mut |group| {
            for i in 0..group.len() {
                let (before, after) = neighbours(group, i);
                for start in match_starts(&group[i].text, &q, opts, before, after) {
                    if found.len() < MAX_MATCHES {
                        found.push(FindMatch {
                            ordinal: found.len(),
                            block,
                            context: context(&group[i].text, start, q.len()),
                        });
                    }
                }
            }
        });
    }
    found
}

/// Replace every match. Returns how many were replaced.
pub fn replace_all(doc: &mut Document, query: &str, with: &str, opts: FindOptions) -> usize {
    replace_where(doc, query, with, opts, None)
}

/// Replace the match with this ordinal. Returns true if it existed.
pub fn replace_one(
    doc: &mut Document,
    query: &str,
    with: &str,
    opts: FindOptions,
    ordinal: usize,
) -> bool {
    replace_where(doc, query, with, opts, Some(ordinal)) > 0
}

fn replace_where(
    doc: &mut Document,
    query: &str,
    with: &str,
    opts: FindOptions,
    only: Option<usize>,
) -> usize {
    let q = query_chars(query);
    if q.is_empty() {
        return 0;
    }
    let mut seen = 0usize;
    let mut replaced = 0usize;
    for b in &mut doc.blocks {
        for_each_group_mut(b, &mut |group| {
            for i in 0..group.len() {
                let (before, after) = neighbours(group, i);
                let starts: Vec<usize> = match_starts(&group[i].text, &q, opts, before, after)
                    .into_iter()
                    .filter(|_| {
                        seen += 1;
                        only.is_none_or(|n| n == seen - 1)
                    })
                    .collect();
                if !starts.is_empty() {
                    replaced += starts.len();
                    group[i].text = splice(&group[i].text, &starts, q.len(), with);
                }
            }
        });
    }
    if replaced > 0 {
        doc.normalize();
    }
    replaced
}

fn query_chars(query: &str) -> Vec<char> {
    query.chars().take(MAX_QUERY_CHARS).collect()
}

fn same(a: char, b: char, match_case: bool) -> bool {
    a == b || (!match_case && a.to_lowercase().eq(b.to_lowercase()))
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The characters just outside a span, from its neighbours, for whole word checks.
fn neighbours(group: &[Span], i: usize) -> (Option<char>, Option<char>) {
    let before = i.checked_sub(1).and_then(|k| group[k].text.chars().last());
    let after = group.get(i + 1).and_then(|s| s.text.chars().next());
    (before, after)
}

/// Char offsets where the query starts, never overlapping. `before` and `after` are the characters
/// just outside the text, if any.
fn match_starts(
    text: &str,
    q: &[char],
    opts: FindOptions,
    before: Option<char>,
    after: Option<char>,
) -> Vec<usize> {
    let chars: Vec<char> = text.chars().collect();
    let mut starts = Vec::new();
    let mut i = 0;
    while i + q.len() <= chars.len() {
        let hit = q
            .iter()
            .enumerate()
            .all(|(k, &qc)| same(chars[i + k], qc, opts.match_case));
        let edges_ok = !opts.whole_word || {
            let left = if i == 0 { before } else { Some(chars[i - 1]) };
            let right = chars.get(i + q.len()).copied().or(after);
            !left.is_some_and(is_word_char) && !right.is_some_and(is_word_char)
        };
        if hit && edges_ok {
            starts.push(i);
            i += q.len();
        } else {
            i += 1;
        }
    }
    starts
}

fn splice(text: &str, starts: &[usize], len: usize, with: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for &s in starts {
        out.extend(&chars[at..s]);
        out.push_str(with);
        at = s + len;
    }
    out.extend(&chars[at..]);
    out
}

fn context(text: &str, start: usize, len: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let from = start.saturating_sub(CONTEXT_CHARS);
    let to = (start + len + CONTEXT_CHARS).min(chars.len());
    chars[from..to].iter().collect()
}

fn for_each_group(block: &Block, f: &mut dyn FnMut(&[Span])) {
    match block {
        Block::Heading { spans, .. } | Block::Paragraph { spans } => f(spans),
        Block::List { items, .. } => walk_items(items, f),
        Block::Table { header, rows } => header
            .iter()
            .chain(rows.iter().flatten())
            .for_each(|c| f(c)),
        Block::Picture { .. } | Block::PageBreak => {}
    }
}

fn walk_items(items: &[ListItem], f: &mut dyn FnMut(&[Span])) {
    for item in items {
        f(&item.spans);
        for child in &item.children {
            if let Block::List { items, .. } = child {
                walk_items(items, f);
            }
        }
    }
}

fn for_each_group_mut(block: &mut Block, f: &mut dyn FnMut(&mut Vec<Span>)) {
    match block {
        Block::Heading { spans, .. } | Block::Paragraph { spans } => f(spans),
        Block::List { items, .. } => walk_items_mut(items, f),
        Block::Table { header, rows } => header
            .iter_mut()
            .chain(rows.iter_mut().flatten())
            .for_each(f),
        Block::Picture { .. } | Block::PageBreak => {}
    }
}

fn walk_items_mut(items: &mut [ListItem], f: &mut dyn FnMut(&mut Vec<Span>)) {
    for item in items {
        f(&mut item.spans);
        for child in &mut item.children {
            if let Block::List { items, .. } = child {
                walk_items_mut(items, f);
            }
        }
    }
}
