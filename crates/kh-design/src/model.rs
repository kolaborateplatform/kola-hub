//! The design: plain, versioned data that can be saved as JSON and never holds a file path.

use std::collections::HashSet;
use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

use crate::error::DesignError;
use crate::page::PageSize;

/// The format number written into every saved design.
pub const DESIGN_VERSION: u32 = 1;
/// Most items on the page.
pub const MAX_ITEMS: usize = 200;
/// Longest text in one item, in characters.
pub const MAX_TEXT_CHARS: usize = 2_000;
/// Longest design title, in characters.
pub const MAX_TITLE_CHARS: usize = 120;
/// Longest picture description, in characters.
pub const MAX_ALT_CHARS: usize = 300;
/// Longest picture id, in characters.
pub const MAX_PICTURE_ID_CHARS: usize = 64;
/// Most different pictures in one design.
pub const MAX_DESIGN_PICTURES: usize = 50;
/// Smallest and largest `x` or `y`.
pub const MIN_POSITION: i32 = -10_000;
/// Largest `x` or `y`.
pub const MAX_POSITION: i32 = 10_000;
/// Largest `w` or `h`.
pub const MAX_EXTENT: i32 = 10_000;
/// Smallest letter height of a text item.
pub const MIN_TEXT_SIZE: i32 = 20;
/// Largest letter height of a text item.
pub const MAX_TEXT_SIZE: i32 = 2_000;
/// Largest stroke width.
pub const MAX_STROKE_WIDTH: i32 = 200;
/// Largest saved design the reader accepts, in bytes.
pub const MAX_DESIGN_JSON_BYTES: usize = 4 * 1024 * 1024;

/// A brand colour, by name. Codes never appear in a design.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Colour {
    /// Main green.
    Green,
    /// Dark green.
    GreenDark,
    /// Pale green.
    GreenLight,
    /// Grey.
    Grey,
    /// Yellow accent.
    Yellow,
    /// Paper white.
    #[default]
    White,
    /// Black.
    Black,
}

/// How text sits in its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    /// Against the left side.
    #[default]
    Left,
    /// In the middle.
    Center,
    /// Against the right side.
    Right,
}

/// How a picture fills its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PictureFit {
    /// Fills the box and cuts what sticks out.
    #[default]
    Cover,
    /// Shows the whole picture inside the box.
    Contain,
}

/// What an item is, with the fields only that kind has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ItemBody {
    /// Words. New lines are kept and long lines wrap to the width.
    Text {
        /// The words.
        text: String,
        /// Letter height.
        size: i32,
        /// Heavy letters.
        bold: bool,
        /// Where the lines sit in the box.
        align: Align,
        /// Letter colour.
        color: Colour,
    },
    /// A rectangle.
    Rect {
        /// Inside colour, or none.
        fill: Option<Colour>,
        /// Outline colour, or none.
        stroke: Option<Colour>,
        /// Outline width.
        stroke_width: i32,
    },
    /// An ellipse inside its box.
    Ellipse {
        /// Inside colour, or none.
        fill: Option<Colour>,
        /// Outline colour, or none.
        stroke: Option<Colour>,
        /// Outline width.
        stroke_width: i32,
    },
    /// A straight line across its box.
    Line {
        /// Line colour.
        color: Colour,
        /// Line width.
        stroke_width: i32,
        /// Runs from bottom left to top right instead of top left to bottom right.
        flip: bool,
    },
    /// A picture from the project folder.
    Picture {
        /// The id of the project file the picture comes from.
        picture_id: String,
        /// What the picture shows, for people who cannot see it.
        alt: String,
        /// How it fills the box.
        fit: PictureFit,
    },
}

/// One thing on the page. Items are drawn in list order, so the last one is in front.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// Stable id inside the design, for the screens to key on.
    pub id: u32,
    /// Distance from the left edge of the page.
    pub x: i32,
    /// Distance from the top edge of the page.
    pub y: i32,
    /// Width.
    pub w: i32,
    /// Height.
    pub h: i32,
    /// What the item is.
    #[serde(flatten)]
    pub body: ItemBody,
}

/// A whole design: one page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Design {
    /// The format number, see [`DESIGN_VERSION`].
    pub version: u32,
    /// The design title.
    pub title: String,
    /// The page size.
    pub size: PageSize,
    /// True when the page is turned on its side.
    pub landscape: bool,
    /// The page colour.
    pub background: Colour,
    /// The items, back to front.
    pub items: Vec<Item>,
}

impl Default for Design {
    fn default() -> Design {
        Design {
            version: DESIGN_VERSION,
            title: String::new(),
            size: PageSize::default(),
            landscape: false,
            background: Colour::White,
            items: Vec::new(),
        }
    }
}

fn within(text: &str, limit: usize, what: &'static str) -> Result<(), DesignError> {
    if text.chars().count() > limit {
        return Err(DesignError::OverLimit { what, limit });
    }
    Ok(())
}

fn range(value: i32, min: i32, max: i32, what: &'static str) -> Result<(), DesignError> {
    if value < min || value > max {
        return Err(DesignError::OutOfRange { what, min, max });
    }
    Ok(())
}

impl Item {
    /// Checks the item against every limit.
    pub fn check(&self) -> Result<(), DesignError> {
        range(
            self.x,
            MIN_POSITION,
            MAX_POSITION,
            "the left position of an item",
        )?;
        range(
            self.y,
            MIN_POSITION,
            MAX_POSITION,
            "the top position of an item",
        )?;
        // A line may be flat or upright, but it cannot be a dot.
        let is_line = matches!(self.body, ItemBody::Line { .. });
        let least = if is_line { 0 } else { 1 };
        range(self.w, least, MAX_EXTENT, "the width of an item")?;
        range(self.h, least, MAX_EXTENT, "the height of an item")?;
        if is_line && self.w == 0 && self.h == 0 {
            return Err(DesignError::OutOfRange {
                what: "the width or the height of a line",
                min: 1,
                max: MAX_EXTENT,
            });
        }
        match &self.body {
            ItemBody::Text { text, size, .. } => {
                within(text, MAX_TEXT_CHARS, "the text of an item")?;
                range(*size, MIN_TEXT_SIZE, MAX_TEXT_SIZE, "the letter size")
            }
            ItemBody::Rect { stroke_width, .. }
            | ItemBody::Ellipse { stroke_width, .. }
            | ItemBody::Line { stroke_width, .. } => {
                range(*stroke_width, 0, MAX_STROKE_WIDTH, "the line width")
            }
            ItemBody::Picture {
                picture_id, alt, ..
            } => {
                within(picture_id, MAX_PICTURE_ID_CHARS, "a picture id")?;
                within(alt, MAX_ALT_CHARS, "a picture description")
            }
        }
    }

    /// The picture this item shows, when it is a picture with an id.
    pub fn picture_id(&self) -> Option<&str> {
        match &self.body {
            ItemBody::Picture { picture_id, .. } if !picture_id.is_empty() => Some(picture_id),
            _ => None,
        }
    }
}

impl Design {
    /// An empty A4 portrait design.
    pub fn new(title: &str) -> Design {
        Design {
            title: title.to_string(),
            ..Design::default()
        }
    }

    /// Width and height of the page in tenths of a millimetre.
    pub fn page(&self) -> (i32, i32) {
        self.size.dimensions(self.landscape)
    }

    /// The different pictures used, in order of first use.
    pub fn picture_ids(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = Vec::new();
        for id in self.items.iter().filter_map(Item::picture_id) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }

    /// Checks the whole design: version, counts, lengths, ranges and unique ids.
    pub fn check(&self) -> Result<(), DesignError> {
        if self.version > DESIGN_VERSION {
            return Err(DesignError::NewerVersion(self.version));
        }
        within(&self.title, MAX_TITLE_CHARS, "the design title")?;
        if self.items.len() > MAX_ITEMS {
            return Err(DesignError::OverLimit {
                what: "the number of items",
                limit: MAX_ITEMS,
            });
        }
        let mut seen = HashSet::new();
        for item in &self.items {
            item.check()?;
            if !seen.insert(item.id) {
                return Err(DesignError::DuplicateId);
            }
        }
        if self.picture_ids().len() > MAX_DESIGN_PICTURES {
            return Err(DesignError::TooManyPictures(MAX_DESIGN_PICTURES));
        }
        Ok(())
    }

    /// Reads a saved design, refusing oversized input, newer formats and anything over a limit.
    pub fn from_json<R: Read>(reader: R) -> Result<Design, DesignError> {
        let mut bytes = Vec::new();
        reader
            .take(MAX_DESIGN_JSON_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| DesignError::Unreadable(e.to_string()))?;
        if bytes.len() > MAX_DESIGN_JSON_BYTES {
            return Err(DesignError::OverLimit {
                what: "the saved design size in bytes",
                limit: MAX_DESIGN_JSON_BYTES,
            });
        }
        let design: Design =
            serde_json::from_slice(&bytes).map_err(|e| DesignError::Unreadable(e.to_string()))?;
        design.check()?;
        Ok(design)
    }

    /// Writes the design as JSON.
    pub fn to_json<W: Write>(&self, writer: W) -> Result<(), DesignError> {
        serde_json::to_writer_pretty(writer, self).map_err(|e| DesignError::Write(e.to_string()))
    }
}
