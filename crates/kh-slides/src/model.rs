//! The deck: plain, versioned data that can be saved as JSON and never holds a file path.

use std::collections::HashSet;
use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

use crate::error::SlidesError;

/// The format number written into every saved deck.
pub const DECK_VERSION: u32 = 1;
/// Most slides in one deck.
pub const MAX_SLIDES: usize = 200;
/// Longest slide or deck title, in characters.
pub const MAX_TITLE_CHARS: usize = 120;
/// Most text lines in one column.
pub const MAX_LINES: usize = 20;
/// Longest text line, in characters.
pub const MAX_LINE_CHARS: usize = 300;
/// Most table rows.
pub const MAX_TABLE_ROWS: usize = 15;
/// Most table columns.
pub const MAX_TABLE_COLS: usize = 6;
/// Longest table cell, in characters.
pub const MAX_CELL_CHARS: usize = 100;
/// Longest speaker notes, in characters.
pub const MAX_NOTES_CHARS: usize = 5_000;
/// Longest picture description, in characters.
pub const MAX_ALT_CHARS: usize = 300;
/// Longest picture id, in characters.
pub const MAX_PICTURE_ID_CHARS: usize = 64;
/// Largest saved deck the reader accepts, in bytes.
pub const MAX_DECK_JSON_BYTES: usize = 4 * 1024 * 1024;

/// How a slide is arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Layout {
    /// A big title with an optional subtitle (the first line of `body`).
    Title,
    /// A title and a list of points.
    #[default]
    Bullets,
    /// A title and two lists side by side (`body` and `right`).
    TwoColumns,
    /// A title and a table.
    Table,
    /// A title and one picture.
    Picture,
}

/// A picture the caller supplies by id; the bytes travel separately.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PictureRef {
    /// The id the caller uses to find the bytes.
    pub id: String,
    /// What the picture shows, for people who cannot see it.
    pub alt: String,
}

/// One slide. Fields a layout does not use are kept but not shown.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Slide {
    /// Stable id inside the deck, for the screens to key on.
    pub id: u32,
    /// How the slide is arranged.
    pub layout: Layout,
    /// The slide title.
    pub title: String,
    /// The main list, or the subtitle on a title slide.
    pub body: Vec<String>,
    /// The second column on a two column slide.
    pub right: Vec<String>,
    /// Table rows, the first being the header.
    pub table: Vec<Vec<String>>,
    /// The picture on a picture slide.
    pub picture: Option<PictureRef>,
    /// What the speaker wants to say. Lines are separate paragraphs.
    pub notes: String,
}

impl Slide {
    /// An empty slide with the given id and layout.
    pub fn new(id: u32, layout: Layout) -> Slide {
        Slide {
            id,
            layout,
            ..Slide::default()
        }
    }
}

/// A whole deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Deck {
    /// The format number, see [`DECK_VERSION`].
    pub version: u32,
    /// The deck title, also the file's document title.
    pub title: String,
    /// The slides in order.
    pub slides: Vec<Slide>,
}

impl Default for Deck {
    fn default() -> Deck {
        Deck {
            version: DECK_VERSION,
            title: String::new(),
            slides: Vec::new(),
        }
    }
}

fn chars(text: &str) -> usize {
    text.chars().count()
}

fn within(text: &str, limit: usize, what: &'static str) -> Result<(), SlidesError> {
    if chars(text) > limit {
        return Err(SlidesError::OverLimit { what, limit });
    }
    Ok(())
}

fn lines_within(lines: &[String], what: &'static str) -> Result<(), SlidesError> {
    if lines.len() > MAX_LINES {
        return Err(SlidesError::OverLimit {
            what: "the number of lines in a column",
            limit: MAX_LINES,
        });
    }
    lines
        .iter()
        .try_for_each(|l| within(l, MAX_LINE_CHARS, what))
}

impl Slide {
    /// Checks the slide against every limit.
    pub fn check(&self) -> Result<(), SlidesError> {
        within(&self.title, MAX_TITLE_CHARS, "a slide title")?;
        lines_within(&self.body, "a line of text")?;
        lines_within(&self.right, "a line of text")?;
        within(&self.notes, MAX_NOTES_CHARS, "speaker notes")?;
        self.check_table()?;
        if let Some(p) = &self.picture {
            within(&p.id, MAX_PICTURE_ID_CHARS, "a picture id")?;
            within(&p.alt, MAX_ALT_CHARS, "a picture description")?;
        }
        Ok(())
    }

    fn check_table(&self) -> Result<(), SlidesError> {
        if self.table.len() > MAX_TABLE_ROWS {
            return Err(SlidesError::OverLimit {
                what: "the number of table rows",
                limit: MAX_TABLE_ROWS,
            });
        }
        for row in &self.table {
            if row.len() > MAX_TABLE_COLS {
                return Err(SlidesError::OverLimit {
                    what: "the number of table columns",
                    limit: MAX_TABLE_COLS,
                });
            }
            row.iter()
                .try_for_each(|c| within(c, MAX_CELL_CHARS, "a table cell"))?;
        }
        Ok(())
    }
}

impl Deck {
    /// A new deck with one title slide.
    pub fn new(title: &str) -> Deck {
        let mut first = Slide::new(1, Layout::Title);
        first.title = title.to_string();
        Deck {
            version: DECK_VERSION,
            title: title.to_string(),
            slides: vec![first],
        }
    }

    /// Checks the whole deck: version, counts, lengths and unique ids.
    pub fn check(&self) -> Result<(), SlidesError> {
        if self.version > DECK_VERSION {
            return Err(SlidesError::NewerVersion(self.version));
        }
        if self.slides.is_empty() {
            return Err(SlidesError::NoSlides);
        }
        if self.slides.len() > MAX_SLIDES {
            return Err(SlidesError::OverLimit {
                what: "the number of slides",
                limit: MAX_SLIDES,
            });
        }
        within(&self.title, MAX_TITLE_CHARS, "the deck title")?;
        let mut seen = HashSet::new();
        for slide in &self.slides {
            slide.check()?;
            if !seen.insert(slide.id) {
                return Err(SlidesError::DuplicateId);
            }
        }
        Ok(())
    }

    /// Reads a saved deck, refusing oversized input, newer formats and anything over a limit.
    pub fn from_json<R: Read>(reader: R) -> Result<Deck, SlidesError> {
        let mut bytes = Vec::new();
        reader
            .take(MAX_DECK_JSON_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| SlidesError::Unreadable(e.to_string()))?;
        if bytes.len() > MAX_DECK_JSON_BYTES {
            return Err(SlidesError::OverLimit {
                what: "the saved deck size in bytes",
                limit: MAX_DECK_JSON_BYTES,
            });
        }
        let deck: Deck =
            serde_json::from_slice(&bytes).map_err(|e| SlidesError::Unreadable(e.to_string()))?;
        deck.check()?;
        Ok(deck)
    }

    /// Writes the deck as JSON.
    pub fn to_json<W: Write>(&self, writer: W) -> Result<(), SlidesError> {
        serde_json::to_writer_pretty(writer, self).map_err(|e| SlidesError::Write(e.to_string()))
    }
}
