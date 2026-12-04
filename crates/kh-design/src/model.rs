//! The design: plain, versioned data that can be saved as JSON and never holds a file path.

use std::collections::HashSet;
use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

use crate::adjust::PictureAdjust;
use crate::error::DesignError;
use crate::page::PageSize;
use crate::paint::{Cap, Colour, FillRule, Join, Paint};
use crate::path::{self, Subpath};

/// The format number written into every saved design.
pub const DESIGN_VERSION: u32 = 2;
/// Most items on one page, counting every item inside groups.
pub const MAX_ITEMS: usize = 500;
/// Most items in a whole design.
pub const MAX_DESIGN_ITEMS: usize = 2_000;
/// Most pages in a design.
pub const MAX_PAGES: usize = 50;
/// Most groups inside groups.
pub const MAX_GROUP_DEPTH: usize = 8;
/// Most path points in a whole design.
pub const MAX_DESIGN_POINTS: usize = 40_000;
/// Longest item or page name, in characters.
pub const MAX_NAME_CHARS: usize = 120;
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
        /// Inside paint, or none.
        fill: Option<Paint>,
        /// Outline paint, or none.
        stroke: Option<Paint>,
        /// Outline width.
        stroke_width: i32,
        /// Corner look.
        #[serde(default)]
        join: Join,
    },
    /// An ellipse inside its box.
    Ellipse {
        /// Inside paint, or none.
        fill: Option<Paint>,
        /// Outline paint, or none.
        stroke: Option<Paint>,
        /// Outline width.
        stroke_width: i32,
    },
    /// A straight line across its box, optionally attached to items at either end and with arrow heads.
    Line {
        /// Line colour.
        color: Colour,
        /// Line width.
        stroke_width: i32,
        /// Runs from bottom left to top right instead of top left to bottom right.
        flip: bool,
        /// Start and end are swapped (start sits at the right edge of the box, end at the left).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        reverse: bool,
        /// End look.
        #[serde(default)]
        cap: Cap,
        /// Item id the start end is attached to, on the same page.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<u32>,
        /// Item id the end is attached to, on the same page.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<u32>,
        /// Arrow head at the start end.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        start_arrow: bool,
        /// Arrow head at the end.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        end_arrow: bool,
    },
    /// A picture from the project folder.
    Picture {
        /// The id of the project file the picture comes from.
        picture_id: String,
        /// What the picture shows, for people who cannot see it.
        alt: String,
        /// How it fills the box.
        fit: PictureFit,
        /// Crop, turn, mirror and tone. Left out of the file when nothing is changed.
        #[serde(default, skip_serializing_if = "PictureAdjust::is_default")]
        adjust: PictureAdjust,
    },
    /// Straight and curved segments. The box (`x`, `y`, `w`, `h`) is worked out from the points.
    Path {
        /// Inside paint, or none.
        fill: Option<Paint>,
        /// Outline paint, or none.
        stroke: Option<Paint>,
        /// Outline width.
        stroke_width: i32,
        /// End look of open subpaths.
        #[serde(default)]
        cap: Cap,
        /// Corner look.
        #[serde(default)]
        join: Join,
        /// What counts as inside where the path crosses itself.
        #[serde(default)]
        fill_rule: FillRule,
        /// The pieces, with points in hundredths of a millimetre from the item's top left.
        subpaths: Vec<Subpath>,
    },
    /// Items that move, turn, hide and lock together. The box is worked out from the children.
    Group {
        /// The items inside, back to front, using page positions.
        children: Vec<Item>,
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
    /// Turn about the middle of the box, clockwise, in tenths of a degree from 0 to 3599.
    #[serde(default)]
    pub rotation: i32,
    /// The name shown in the layers list. May be empty.
    #[serde(default)]
    pub name: String,
    /// Not drawn and not exported.
    #[serde(default)]
    pub hidden: bool,
    /// Refuses commands that change it.
    #[serde(default)]
    pub locked: bool,
    /// What the item is.
    #[serde(flatten)]
    pub body: ItemBody,
}

/// One page of a design.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    /// Stable id inside the design.
    pub id: u32,
    /// The page name. May be empty.
    #[serde(default)]
    pub name: String,
    /// The page size.
    pub size: PageSize,
    /// True when the page is turned on its side.
    pub landscape: bool,
    /// The page colour.
    pub background: Colour,
    /// The items, back to front.
    pub items: Vec<Item>,
}

/// A whole design.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "RawDesign")]
pub struct Design {
    /// The format number, see [`DESIGN_VERSION`].
    pub version: u32,
    /// The design title.
    pub title: String,
    /// The pages, in order. At least one.
    pub pages: Vec<Page>,
}

/// Version 1 and version 2 files side by side; a version 1 file becomes one page.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawDesign {
    version: u32,
    title: String,
    pages: Vec<Page>,
    size: PageSize,
    landscape: bool,
    background: Colour,
    items: Vec<Item>,
}

impl Default for RawDesign {
    fn default() -> RawDesign {
        RawDesign {
            version: 1,
            title: String::new(),
            pages: Vec::new(),
            size: PageSize::default(),
            landscape: false,
            background: Colour::White,
            items: Vec::new(),
        }
    }
}

impl From<RawDesign> for Design {
    fn from(raw: RawDesign) -> Design {
        if raw.version >= 2 {
            return Design {
                version: raw.version,
                title: raw.title,
                pages: raw.pages,
            };
        }
        let page = Page {
            id: 1,
            name: String::new(),
            size: raw.size,
            landscape: raw.landscape,
            background: raw.background,
            items: raw.items,
        };
        Design {
            version: DESIGN_VERSION,
            title: raw.title,
            pages: vec![page],
        }
    }
}

impl Default for Design {
    fn default() -> Design {
        Design {
            version: DESIGN_VERSION,
            title: String::new(),
            pages: vec![Page::new(1, PageSize::default(), false, Colour::White)],
        }
    }
}

impl Page {
    /// An empty page.
    pub fn new(id: u32, size: PageSize, landscape: bool, background: Colour) -> Page {
        Page {
            id,
            name: String::new(),
            size,
            landscape,
            background,
            items: Vec::new(),
        }
    }

    /// Width and height of the page in tenths of a millimetre.
    pub fn dimensions(&self) -> (i32, i32) {
        self.size.dimensions(self.landscape)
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

/// Counts bytes without keeping them, to measure the saved size.
struct Counter(usize);

impl Write for Counter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 += buf.len();
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What a design check counts on the way.
#[derive(Default)]
struct Tally {
    ids: HashSet<u32>,
    total_items: usize,
    points: usize,
    weight: usize,
}

impl Item {
    /// A new item with no name, not turned, shown and unlocked.
    pub fn new(id: u32, rect: [i32; 4], body: ItemBody) -> Item {
        let [x, y, w, h] = rect;
        Item {
            id,
            x,
            y,
            w,
            h,
            rotation: 0,
            name: String::new(),
            hidden: false,
            locked: false,
            body,
        }
    }

    /// Checks this item against every limit, not the items inside a group.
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
        range(self.rotation, 0, 3599, "the turn of an item")?;
        within(&self.name, MAX_NAME_CHARS, "the name of an item")?;
        let width = |w: i32| range(w, 0, MAX_STROKE_WIDTH, "the line width");
        let paint = |p: &Option<Paint>| p.as_ref().map_or(Ok(()), Paint::check);
        match &self.body {
            ItemBody::Text { text, size, .. } => {
                within(text, MAX_TEXT_CHARS, "the text of an item")?;
                range(*size, MIN_TEXT_SIZE, MAX_TEXT_SIZE, "the letter size")
            }
            ItemBody::Rect {
                fill,
                stroke,
                stroke_width,
                ..
            }
            | ItemBody::Ellipse {
                fill,
                stroke,
                stroke_width,
            } => {
                paint(fill)?;
                paint(stroke)?;
                width(*stroke_width)
            }
            ItemBody::Line { stroke_width, .. } => width(*stroke_width),
            ItemBody::Path {
                fill,
                stroke,
                stroke_width,
                subpaths,
                ..
            } => {
                paint(fill)?;
                paint(stroke)?;
                width(*stroke_width)?;
                path::check(subpaths)
            }
            ItemBody::Group { children } => {
                if children.is_empty() {
                    return Err(DesignError::Invalid("a group needs at least one item"));
                }
                Ok(())
            }
            ItemBody::Picture {
                picture_id,
                alt,
                adjust,
                ..
            } => {
                adjust.check()?;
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

    /// The children of a group, or nothing.
    pub fn children(&self) -> &[Item] {
        match &self.body {
            ItemBody::Group { children } => children,
            _ => &[],
        }
    }

    /// True when this item or anything inside it uses a picture for which `missing` says true.
    pub fn any_picture(&self, missing: &dyn Fn(&str) -> bool) -> bool {
        self.picture_id().is_some_and(missing)
            || self.children().iter().any(|c| c.any_picture(missing))
    }

    fn check_deep(
        &self,
        depth: usize,
        page_items: &mut usize,
        tally: &mut Tally,
    ) -> Result<(), DesignError> {
        self.check()?;
        *page_items += 1;
        tally.total_items += 1;
        if *page_items > MAX_ITEMS {
            return Err(DesignError::OverLimit {
                what: "the number of items on a page",
                limit: MAX_ITEMS,
            });
        }
        if tally.total_items > MAX_DESIGN_ITEMS {
            return Err(DesignError::OverLimit {
                what: "the number of items in a design",
                limit: MAX_DESIGN_ITEMS,
            });
        }
        if !tally.ids.insert(self.id) {
            return Err(DesignError::DuplicateId);
        }
        tally.weight += 256 + self.name.len();
        match &self.body {
            ItemBody::Text { text, .. } => tally.weight += text.len(),
            ItemBody::Path { subpaths, .. } => {
                let n = path::point_count(subpaths);
                tally.points += n;
                tally.weight += n * 32;
                if tally.points > MAX_DESIGN_POINTS {
                    return Err(DesignError::OverLimit {
                        what: "the number of points in a design",
                        limit: MAX_DESIGN_POINTS,
                    });
                }
            }
            ItemBody::Group { children } => {
                if depth >= MAX_GROUP_DEPTH {
                    return Err(DesignError::OverLimit {
                        what: "how deep groups are nested",
                        limit: MAX_GROUP_DEPTH,
                    });
                }
                for child in children {
                    child.check_deep(depth + 1, page_items, tally)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Every item of a list and, inside groups, theirs, front-most last at each level.
pub fn walk<'a>(items: &'a [Item], visit: &mut dyn FnMut(&'a Item)) {
    for item in items {
        visit(item);
        walk(item.children(), visit);
    }
}

impl Design {
    /// An empty A4 portrait design with one page.
    pub fn new(title: &str) -> Design {
        Design {
            title: title.to_string(),
            ..Design::default()
        }
    }

    /// The first page. A checked design always has one.
    pub fn first_page(&self) -> Option<&Page> {
        self.pages.first()
    }

    /// The different pictures used on every page, in order of first use.
    pub fn picture_ids(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = Vec::new();
        for page in &self.pages {
            walk(&page.items, &mut |item| {
                if let Some(id) = item.picture_id()
                    && !ids.contains(&id)
                {
                    ids.push(id);
                }
            });
        }
        ids
    }

    /// Checks the whole design: version, counts, lengths, ranges, unique ids and the saved size.
    pub fn check(&self) -> Result<(), DesignError> {
        self.check_weighed().map(|_| ())
    }

    /// Like [`Design::check`], and says roughly how many bytes the design takes in memory.
    pub(crate) fn check_weighed(&self) -> Result<usize, DesignError> {
        if self.version > DESIGN_VERSION {
            return Err(DesignError::NewerVersion(self.version));
        }
        within(&self.title, MAX_TITLE_CHARS, "the design title")?;
        if self.pages.is_empty() {
            return Err(DesignError::Invalid("a design needs at least one page"));
        }
        if self.pages.len() > MAX_PAGES {
            return Err(DesignError::OverLimit {
                what: "the number of pages",
                limit: MAX_PAGES,
            });
        }
        let mut tally = Tally::default();
        let mut page_ids = HashSet::new();
        for page in &self.pages {
            if !page_ids.insert(page.id) {
                return Err(DesignError::DuplicateId);
            }
            within(&page.name, MAX_NAME_CHARS, "the name of a page")?;
            let mut page_items = 0;
            for item in &page.items {
                item.check_deep(0, &mut page_items, &mut tally)?;
            }
            tally.weight += 256 + page.name.len();
        }
        if self.picture_ids().len() > MAX_DESIGN_PICTURES {
            return Err(DesignError::TooManyPictures(MAX_DESIGN_PICTURES));
        }
        let mut counter = Counter(0);
        serde_json::to_writer(&mut counter, self).map_err(|e| DesignError::Write(e.to_string()))?;
        if counter.0 > MAX_DESIGN_JSON_BYTES {
            return Err(DesignError::OverLimit {
                what: "the saved design size in bytes",
                limit: MAX_DESIGN_JSON_BYTES,
            });
        }
        Ok(tally.weight + self.title.len())
    }

    /// Reads a saved design, refusing oversized input, newer formats and anything over a limit. Version 1
    /// files become one page. Path and group boxes are made to match their contents.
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
        let mut design: Design =
            serde_json::from_slice(&bytes).map_err(|e| DesignError::Unreadable(e.to_string()))?;
        if design.version > DESIGN_VERSION {
            return Err(DesignError::NewerVersion(design.version));
        }
        crate::tree::normalise(&mut design)?;
        design.check()?;
        Ok(design)
    }

    /// Writes the design as JSON, on one line, so a big drawing stays under the size limit.
    pub fn to_json<W: Write>(&self, writer: W) -> Result<(), DesignError> {
        serde_json::to_writer(writer, self).map_err(|e| DesignError::Write(e.to_string()))
    }
}
