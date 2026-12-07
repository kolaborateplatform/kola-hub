//! Vector PDF writer: converts one SVG page at a time into a PDF with vector shapes,
//! embedded subset fonts and selectable text.
//!
//! Each page SVG is treated as untrusted: size, node, depth and expansion limits run before
//! `usvg` builds a tree, file and network picture readers are disabled, embedded PNG/JPEG data
//! URLs are bounded by bytes and pixel dimensions, and only embedded Poppins 400/600 TTF fonts
//! are loaded (never system fonts).

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

use krilla::Document;
use krilla::geom::Size;
use krilla::page::PageSettings;
use krilla_svg::{SurfaceExt, SvgSettings};
use usvg::fontdb::{Database, Source};
use usvg::roxmltree::{Document as XmlDocument, Node as XmlNode};
use usvg::{ImageHrefResolver, ImageKind, Node, Options, Tree};

use crate::error::DesignError;
use crate::model::MAX_EXTENT;
use crate::svg::{MAX_SVG_DEPTH, MAX_SVG_NODES, MAX_SVG_SIDE, MIN_SVG_SIDE, parse_xml, scan_xml};

/// Most pages in one PDF.
pub const MAX_PDF_PAGES: usize = 500;
/// Most bytes of SVG text in one PDF page (matches `design_save_svg`, holding up to 40 MiB of pictures as base64).
pub const MAX_PDF_PAGE_SVG_BYTES: usize = 64 << 20;
/// Most bytes in one embedded picture inside a page SVG.
pub const MAX_PDF_PICTURE_BYTES: usize = 8 << 20;
/// Most decoded picture bytes across all pictures on one page SVG.
pub const MAX_PDF_PAGE_PICTURE_BYTES: usize = 40 << 20;
/// Longest side of an embedded picture, in pixels.
pub const MAX_PDF_PICTURE_SIDE: u32 = 8_000;
/// Most pixels in one embedded picture.
pub const MAX_PDF_PICTURE_PIXELS: u64 = 40_000_000;
/// Most decoded pixels across all pictures on one page, which bounds the memory used to draw it.
pub const MAX_PDF_PAGE_PICTURE_PIXELS: u64 = 80_000_000;
/// Most bytes of different pictures in one PDF. The document keeps each of them until it is finished.
pub const MAX_PDF_DOCUMENT_PICTURE_BYTES: usize = 192 << 20;
/// Most filtered parts on one page. Each is drawn to a bitmap of its own.
pub const MAX_PDF_PAGE_FILTERS: usize = 64;
/// Most bytes in one finished PDF.
pub const MAX_PDF_BYTES: u64 = 512 << 20;

const UNITS_PER_INCH: f64 = 254.0;
const POINTS_PER_INCH: f64 = 72.0;
/// Raster scale for filtered pictures (brightness, contrast, black and white): 144 dpi on A4,
/// keeping memory bounded while matching screen tone.
const FILTER_SCALE: f32 = 2.0;
const MAX_REPORTED_MISSING_CHARS: usize = 5;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const PNG_IHDR: &[u8] = b"IHDR";
const PNG_MIN_BYTES: usize = 24;
const JPEG_START: [u8; 2] = [0xFF, 0xD8];
const JPEG_END: [u8; 2] = [0xFF, 0xD9];
const MARKER_PREFIX: u8 = 0xFF;
const SEGMENT_LENGTH_BYTES: usize = 2;
const SOF_BASELINE: u8 = 0xC0;
const SOF_EXTENDED: u8 = 0xC1;
const SOF_PROGRESSIVE: u8 = 0xC2;
const MARKER_RESTART_FIRST: u8 = 0xD0;
const MARKER_RESTART_LAST: u8 = 0xD7;
const MARKER_TEMPORARY: u8 = 0x01;
const MARKER_START_OF_IMAGE: u8 = 0xD8;
const MARKER_END_OF_IMAGE: u8 = 0xD9;
const MARKER_START_OF_SCAN: u8 = 0xDA;
const MARKER_HUFFMAN_TABLE: u8 = 0xC4;
const MARKER_JPEG_EXTENSION: u8 = 0xC8;
const MARKER_ARITHMETIC_CONDITIONING: u8 = 0xCC;
const SOF_PRECISION_BITS: u8 = 8;
const SOF_FIXED_BYTES: usize = 6;
const SOF_BYTES_PER_CHANNEL: usize = 3;

const POPPINS_REGULAR_TTF: &[u8] = include_bytes!("../fonts/Poppins-Regular.ttf");
const POPPINS_SEMIBOLD_TTF: &[u8] = include_bytes!("../fonts/Poppins-SemiBold.ttf");

fn font_database() -> Arc<Database> {
    static DB: OnceLock<Arc<Database>> = OnceLock::new();
    Arc::clone(DB.get_or_init(|| {
        let mut db = Database::new();
        // Load only the embedded Poppins weights, never system fonts, so output is identical on every machine.
        db.load_font_source(Source::Binary(Arc::new(POPPINS_REGULAR_TTF)));
        db.load_font_source(Source::Binary(Arc::new(POPPINS_SEMIBOLD_TTF)));
        db.set_sans_serif_family("Poppins");
        Arc::new(db)
    }))
}

fn bad_page(why: &'static str) -> DesignError {
    DesignError::BadPage(why)
}

fn to_points(units: i32) -> f32 {
    (f64::from(units) * POINTS_PER_INCH / UNITS_PER_INCH) as f32
}

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    let pair = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([*pair.first()?, *pair.get(1)?]))
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    let quad = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([
        *quad.first()?,
        *quad.get(1)?,
        *quad.get(2)?,
        *quad.get(3)?,
    ]))
}

fn check_picture_dimensions(width: u32, height: u32) -> Result<u64, DesignError> {
    if width == 0 || height == 0 {
        return Err(bad_page("an embedded picture has no size"));
    }
    if width > MAX_PDF_PICTURE_SIDE || height > MAX_PDF_PICTURE_SIDE {
        return Err(DesignError::OverLimit {
            what: "a picture side in pixels",
            limit: MAX_PDF_PICTURE_SIDE as usize,
        });
    }
    if u64::from(width) * u64::from(height) > MAX_PDF_PICTURE_PIXELS {
        return Err(DesignError::OverLimit {
            what: "a picture in pixels",
            limit: MAX_PDF_PICTURE_PIXELS as usize,
        });
    }
    Ok(u64::from(width) * u64::from(height))
}

fn check_png(bytes: &[u8]) -> Result<u64, DesignError> {
    if bytes.len() < PNG_MIN_BYTES
        || !bytes.starts_with(PNG_SIGNATURE)
        || bytes.get(12..16) != Some(PNG_IHDR)
    {
        return Err(bad_page("an embedded PNG picture is not valid"));
    }
    let width = be32(bytes, 16).unwrap_or(0);
    let height = be32(bytes, 20).unwrap_or(0);
    check_picture_dimensions(width, height)
}

fn is_supported_sof(marker: u8) -> bool {
    matches!(marker, SOF_BASELINE | SOF_EXTENDED | SOF_PROGRESSIVE)
}

fn is_other_sof(marker: u8) -> bool {
    (SOF_BASELINE..=0xCF).contains(&marker)
        && !matches!(
            marker,
            MARKER_HUFFMAN_TABLE | MARKER_JPEG_EXTENSION | MARKER_ARITHMETIC_CONDITIONING
        )
}

fn check_jpeg_frame(segment: &[u8]) -> Result<u64, DesignError> {
    let channels = usize::from(
        *segment
            .get(5)
            .ok_or_else(|| bad_page("an embedded JPEG header is cut short"))?,
    );
    let needed = SOF_FIXED_BYTES + channels * SOF_BYTES_PER_CHANNEL;
    if segment.len() < needed {
        return Err(bad_page("an embedded JPEG header is cut short"));
    }
    if segment.first() != Some(&SOF_PRECISION_BITS) {
        return Err(bad_page("an embedded JPEG must have 8 bits per colour"));
    }
    if !matches!(channels, 1 | 3 | 4) {
        return Err(bad_page("an embedded JPEG has unsupported colour channels"));
    }
    let height = be16(segment, 1).map(u32::from).unwrap_or(0);
    let width = be16(segment, 3).map(u32::from).unwrap_or(0);
    check_picture_dimensions(width, height)
}

fn check_jpeg(bytes: &[u8]) -> Result<u64, DesignError> {
    if !bytes.starts_with(&JPEG_START) || !bytes.ends_with(&JPEG_END) {
        return Err(bad_page("an embedded JPEG picture is not complete"));
    }
    let mut at = JPEG_START.len();
    loop {
        if bytes.get(at) != Some(&MARKER_PREFIX) {
            return Err(bad_page("an embedded JPEG header is broken"));
        }
        let mut marker_at = at + 1;
        while bytes.get(marker_at) == Some(&MARKER_PREFIX) {
            marker_at += 1;
        }
        let marker = *bytes
            .get(marker_at)
            .ok_or_else(|| bad_page("an embedded JPEG header is cut short"))?;
        let after = marker_at + 1;
        if marker == MARKER_TEMPORARY
            || (MARKER_RESTART_FIRST..=MARKER_RESTART_LAST).contains(&marker)
        {
            at = after;
            continue;
        }
        if matches!(
            marker,
            MARKER_START_OF_IMAGE | MARKER_END_OF_IMAGE | MARKER_START_OF_SCAN
        ) {
            return Err(bad_page("an embedded JPEG has no size"));
        }
        let length = usize::from(
            be16(bytes, after).ok_or_else(|| bad_page("an embedded JPEG header is cut short"))?,
        );
        if length < SEGMENT_LENGTH_BYTES {
            return Err(bad_page("an embedded JPEG header is broken"));
        }
        let end = after
            .checked_add(length)
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| bad_page("an embedded JPEG header is cut short"))?;
        if is_supported_sof(marker) {
            let segment = bytes
                .get(after + SEGMENT_LENGTH_BYTES..end)
                .unwrap_or_default();
            return check_jpeg_frame(segment);
        }
        if is_other_sof(marker) {
            return Err(bad_page("this kind of JPEG cannot be used"));
        }
        at = end;
    }
}

/// What the pictures of one page add up to, and which different pictures it holds.
#[derive(Default)]
struct PagePictures {
    bytes: usize,
    pixels: u64,
    found: HashMap<u64, usize>,
    error: Option<DesignError>,
}

impl PagePictures {
    fn take(&mut self, mime: &str, data: Arc<Vec<u8>>) -> Result<ImageKind, DesignError> {
        if data.len() > MAX_PDF_PICTURE_BYTES {
            return Err(DesignError::OverLimit {
                what: "an embedded picture in bytes",
                limit: MAX_PDF_PICTURE_BYTES,
            });
        }
        self.bytes = self.bytes.saturating_add(data.len());
        if self.bytes > MAX_PDF_PAGE_PICTURE_BYTES {
            return Err(DesignError::OverLimit {
                what: "pictures on one page in bytes",
                limit: MAX_PDF_PAGE_PICTURE_BYTES,
            });
        }
        let mut hasher = DefaultHasher::new();
        data.hash(&mut hasher);
        self.found.insert(hasher.finish(), data.len());
        let (pixels, kind) = match mime.to_ascii_lowercase().as_str() {
            "image/png" => (check_png(&data)?, ImageKind::PNG(data)),
            "image/jpeg" | "image/jpg" => (check_jpeg(&data)?, ImageKind::JPEG(data)),
            _ => return Err(bad_page("only PNG and JPEG pictures can be put in a PDF")),
        };
        self.pixels = self.pixels.saturating_add(pixels);
        if self.pixels > MAX_PDF_PAGE_PICTURE_PIXELS {
            return Err(DesignError::OverLimit {
                what: "pictures on one page in pixels",
                limit: MAX_PDF_PAGE_PICTURE_PIXELS as usize,
            });
        }
        Ok(kind)
    }
}

fn record_chars(text: &str, seen: &mut HashSet<char>, out: &mut Vec<char>) {
    for ch in text.chars() {
        if !ch.is_ascii_whitespace() && !ch.is_control() && seen.insert(ch) {
            out.push(ch);
        }
    }
}

/// Collects every non-whitespace character inside visible `<text>` elements of the XML document.
fn collect_xml_text_chars(doc: &XmlDocument<'_>) -> Vec<char> {
    let mut chars = Vec::new();
    let mut seen = HashSet::new();
    let mut stack = vec![(doc.root_element(), false)];
    while let Some((node, in_text)) = stack.pop() {
        let tag = node.tag_name().name();
        if tag == "defs" {
            continue;
        }
        let next_text = in_text || tag == "text";
        if next_text {
            for text in node.children().filter_map(|c| c.text()) {
                record_chars(text, &mut seen, &mut chars);
            }
        }
        for child in node.children().filter(XmlNode::is_element) {
            stack.push((child, next_text));
        }
    }
    chars
}

fn inspect_text_node(text: &usvg::Text, rendered: &mut HashSet<char>, notdef: &mut Vec<char>) {
    for span in text.layouted() {
        for glyph in &span.positioned_glyphs {
            if glyph.id.0 == 0 {
                notdef.extend(
                    glyph
                        .text
                        .chars()
                        .filter(|c| !c.is_ascii_whitespace() && !c.is_control()),
                );
            } else {
                rendered.extend(glyph.text.chars());
            }
        }
    }
}

/// Walks the converted `usvg` tree to enforce depth and positive finite image sizes (preventing
/// panics inside `krilla-svg`) and collects every rendered character and any `.notdef` glyphs.
fn inspect_tree(
    group: &usvg::Group,
    depth: u32,
    filters: &mut usize,
    rendered: &mut HashSet<char>,
    notdef: &mut Vec<char>,
) -> Result<(), DesignError> {
    if depth > MAX_SVG_DEPTH {
        return Err(bad_page("the page is nested too deeply"));
    }
    for node in group.children() {
        match node {
            Node::Group(inner) => {
                *filters = filters.saturating_add(inner.filters().len());
                if *filters > MAX_PDF_PAGE_FILTERS {
                    return Err(DesignError::OverLimit {
                        what: "picture effects on one page",
                        limit: MAX_PDF_PAGE_FILTERS,
                    });
                }
                inspect_tree(inner, depth + 1, filters, rendered, notdef)?;
            }
            Node::Image(img) => {
                let (w, h) = (img.size().width(), img.size().height());
                if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
                    return Err(bad_page("an embedded picture has no usable size"));
                }
            }
            Node::Text(text) => inspect_text_node(text, rendered, notdef),
            Node::Path(_) => {}
        }
    }
    Ok(())
}

fn check_missing_chars(
    xml_chars: &[char],
    rendered: &HashSet<char>,
    notdef: &[char],
) -> Result<(), DesignError> {
    let mut missing = Vec::new();
    let mut seen = HashSet::new();
    for &ch in notdef.iter().chain(xml_chars.iter()) {
        if !rendered.contains(&ch) && seen.insert(ch) {
            missing.push(ch);
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let shown: Vec<String> = missing
        .iter()
        .take(MAX_REPORTED_MISSING_CHARS)
        .map(|c| format!("'{c}'"))
        .collect();
    let summary = if missing.len() > MAX_REPORTED_MISSING_CHARS {
        format!(
            "{} (and {} more)",
            shown.join(", "),
            missing.len() - MAX_REPORTED_MISSING_CHARS
        )
    } else {
        shown.join(", ")
    };
    Err(DesignError::UnsupportedText(summary))
}

/// Builds a vector PDF one SVG page at a time.
///
/// Fonts are shared and subsetted once across the entire document on [`PdfWriter::finish`].
pub struct PdfWriter {
    document: Document,
    pages: usize,
    pictures: HashMap<u64, usize>,
}

impl Default for PdfWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl PdfWriter {
    /// Starts an empty PDF.
    pub fn new() -> Self {
        Self {
            document: Document::new(),
            pages: 0,
            pictures: HashMap::new(),
        }
    }

    /// How many pages have been added.
    pub fn pages(&self) -> usize {
        self.pages
    }

    /// Adds one SVG page with exact physical size `width` by `height` tenths of a millimetre.
    ///
    /// Never panics on untrusted SVG input and never reads files or network URLs.
    pub fn add_page(&mut self, svg: &str, width: i32, height: i32) -> Result<(), DesignError> {
        if self.pages >= MAX_PDF_PAGES {
            return Err(DesignError::OverLimit {
                what: "the number of pages",
                limit: MAX_PDF_PAGES,
            });
        }
        let range = 1..=MAX_EXTENT;
        if !range.contains(&width) || !range.contains(&height) {
            return Err(DesignError::OutOfRange {
                what: "the page size",
                min: 1,
                max: MAX_EXTENT,
            });
        }
        if svg.len() > MAX_PDF_PAGE_SVG_BYTES {
            return Err(DesignError::OverLimit {
                what: "a PDF page in bytes",
                limit: MAX_PDF_PAGE_SVG_BYTES,
            });
        }
        if svg.as_bytes().starts_with(&[0x1f, 0x8b]) {
            return Err(bad_page("compressed SVG pages are not supported"));
        }

        let doc = parse_xml(svg)?;
        scan_xml(&doc)?;
        let xml_chars = collect_xml_text_chars(&doc);

        let page_pictures = Arc::new(Mutex::new(PagePictures::default()));
        let slot = Arc::clone(&page_pictures);

        let mut options = Options {
            font_family: "Poppins".to_owned(),
            fontdb: font_database(),
            image_href_resolver: ImageHrefResolver {
                resolve_data: Box::new(move |mime, data, _| {
                    let mut pictures = slot.lock().ok()?;
                    pictures
                        .take(mime, data)
                        .map_err(|err| pictures.error.get_or_insert(err))
                        .ok()
                }),
                // Never read file paths or network URLs from an SVG.
                resolve_string: Box::new(|_, _| None),
            },
            ..Options::default()
        };
        options.resources_dir = None;

        let tree = Tree::from_xmltree(&doc, &options).map_err(|e| match e {
            usvg::Error::ElementsLimitReached => DesignError::OverLimit {
                what: "the number of parts in a PDF page",
                limit: MAX_SVG_NODES as usize,
            },
            usvg::Error::InvalidSize => bad_page("the page SVG has no usable size"),
            _ => bad_page("the page SVG could not be read"),
        })?;
        drop(doc);

        let mut found = HashMap::new();
        if let Ok(mut pictures) = page_pictures.lock() {
            if let Some(err) = pictures.error.take() {
                return Err(err);
            }
            found = std::mem::take(&mut pictures.found);
        }
        let mut kept = self.pictures.clone();
        kept.extend(found);
        if kept.values().sum::<usize>() > MAX_PDF_DOCUMENT_PICTURE_BYTES {
            return Err(DesignError::OverLimit {
                what: "different pictures in one PDF in bytes",
                limit: MAX_PDF_DOCUMENT_PICTURE_BYTES,
            });
        }

        let (tw, th) = (tree.size().width(), tree.size().height());
        if !(MIN_SVG_SIDE..=MAX_SVG_SIDE).contains(&tw)
            || !(MIN_SVG_SIDE..=MAX_SVG_SIDE).contains(&th)
        {
            return Err(bad_page("the page SVG size is not usable"));
        }

        let mut rendered = HashSet::new();
        let mut notdef = Vec::new();
        inspect_tree(tree.root(), 0, &mut 0, &mut rendered, &mut notdef)?;
        check_missing_chars(&xml_chars, &rendered, &notdef)?;

        let page_size = Size::from_wh(to_points(width), to_points(height))
            .ok_or_else(|| bad_page("the page size is not usable"))?;
        let mut page = self.document.start_page_with(PageSettings::new(page_size));
        let mut surface = page.surface();
        let settings = SvgSettings {
            embed_text: true,
            filter_scale: FILTER_SCALE,
        };
        surface
            .draw_svg(&tree, page_size, settings)
            .ok_or_else(|| bad_page("the page could not be drawn"))?;
        surface.finish();
        page.finish();

        self.pictures = kept;
        self.pages += 1;
        Ok(())
    }

    /// Finishes the PDF, subsetting shared fonts once across all pages, and returns the PDF bytes.
    pub fn finish(self) -> Result<Vec<u8>, DesignError> {
        if self.pages == 0 {
            return Err(bad_page("a PDF needs at least one page"));
        }
        let bytes = self
            .document
            .finish()
            .map_err(|_| bad_page("the PDF could not be built"))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_PDF_BYTES {
            return Err(DesignError::OverLimit {
                what: "the PDF size in bytes",
                limit: MAX_PDF_BYTES as usize,
            });
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests;
