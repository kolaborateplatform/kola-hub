//! A small streaming PDF writer: one JPEG picture per page, at the exact paper size.
//!
//! Pages are written as they arrive and never kept, so a long run of certificates stays small in memory.
//! The JPEG bytes are embedded as they are; only the header is read, with checked arithmetic.

use std::io::Write;

use crate::error::DesignError;
use crate::model::MAX_EXTENT;

/// Most pages in one PDF.
pub const MAX_PDF_PAGES: usize = 500;
/// Longest side of a page picture, in pixels.
pub const MAX_JPEG_SIDE: u32 = 8_000;
/// Most pixels in one page picture.
pub const MAX_JPEG_PIXELS: u64 = 40_000_000;
/// Most bytes in one page picture.
pub const MAX_JPEG_BYTES: usize = 16 << 20;
/// Most bytes in one PDF.
pub const MAX_PDF_BYTES: u64 = 512 << 20;

const UNITS_PER_INCH: i64 = 254;
const POINTS_PER_INCH: i64 = 72;
const HUNDREDTHS: i64 = 100;
const CATALOG_OBJECT: u32 = 1;
const PAGES_OBJECT: u32 = 2;
const FIRST_PAGE_OBJECT: u32 = 3;
const OBJECTS_PER_PAGE: u32 = 3;
const XREF_ENTRY_FREE: &str = "0000000000 65535 f \n";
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
const SOF_COLOUR_CHANNELS: u8 = 3;
/// Precision, height, width and channel count, then three bytes for each channel.
const SOF_FIXED_BYTES: usize = 6;
const SOF_BYTES_PER_CHANNEL: usize = 3;

fn bad_page(why: &'static str) -> DesignError {
    DesignError::BadPage(why)
}

fn write_failure(error: &std::io::Error) -> DesignError {
    DesignError::Write(error.to_string())
}

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    let pair = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([*pair.first()?, *pair.get(1)?]))
}

/// Points with two decimals, from tenths of a millimetre: `units * 72 / 254`, rounded.
fn points(units: i32) -> String {
    let scaled = i64::from(units) * POINTS_PER_INCH * HUNDREDTHS;
    let hundredths = (scaled + UNITS_PER_INCH / 2) / UNITS_PER_INCH;
    format!("{}.{:02}", hundredths / HUNDREDTHS, hundredths % HUNDREDTHS)
}

/// True for the frame headers a PDF viewer can show: baseline, extended and progressive Huffman JPEG.
fn is_supported_frame(marker: u8) -> bool {
    matches!(marker, SOF_BASELINE | SOF_EXTENDED | SOF_PROGRESSIVE)
}

fn is_other_frame(marker: u8) -> bool {
    (SOF_BASELINE..=0xCF).contains(&marker)
        && !matches!(
            marker,
            MARKER_HUFFMAN_TABLE | MARKER_JPEG_EXTENSION | MARKER_ARITHMETIC_CONDITIONING
        )
}

fn read_frame(segment: &[u8]) -> Result<(u32, u32), DesignError> {
    let channels = usize::from(
        *segment
            .get(5)
            .ok_or_else(|| bad_page("the picture header is cut short"))?,
    );
    let needed = SOF_FIXED_BYTES + channels * SOF_BYTES_PER_CHANNEL;
    if segment.len() < needed {
        return Err(bad_page("the picture header is cut short"));
    }
    if segment.first() != Some(&SOF_PRECISION_BITS) {
        return Err(bad_page("the picture must have 8 bits per colour"));
    }
    if channels != usize::from(SOF_COLOUR_CHANNELS) {
        return Err(bad_page("the picture must have three colour channels"));
    }
    let height = be16(segment, 1).map(u32::from).unwrap_or(0);
    let width = be16(segment, 3).map(u32::from).unwrap_or(0);
    if width == 0 || height == 0 {
        return Err(bad_page("the picture has no size"));
    }
    if width > MAX_JPEG_SIDE || height > MAX_JPEG_SIDE {
        return Err(DesignError::OverLimit {
            what: "a page picture side in pixels",
            limit: MAX_JPEG_SIDE as usize,
        });
    }
    if u64::from(width) * u64::from(height) > MAX_JPEG_PIXELS {
        return Err(DesignError::OverLimit {
            what: "a page picture in pixels",
            limit: MAX_JPEG_PIXELS as usize,
        });
    }
    Ok((width, height))
}

/// Width and height in pixels of a JPEG, read from its header. Refuses anything that is not a complete
/// three channel picture within the limits.
pub fn jpeg_size(bytes: &[u8]) -> Result<(u32, u32), DesignError> {
    if bytes.len() > MAX_JPEG_BYTES {
        return Err(DesignError::OverLimit {
            what: "a page picture in bytes",
            limit: MAX_JPEG_BYTES,
        });
    }
    if !bytes.starts_with(&JPEG_START) || !bytes.ends_with(&JPEG_END) {
        return Err(bad_page("the picture is not a complete JPEG"));
    }
    let mut at = JPEG_START.len();
    loop {
        if bytes.get(at) != Some(&MARKER_PREFIX) {
            return Err(bad_page("the picture header is broken"));
        }
        let mut marker_at = at + 1;
        while bytes.get(marker_at) == Some(&MARKER_PREFIX) {
            marker_at += 1;
        }
        let marker = *bytes
            .get(marker_at)
            .ok_or_else(|| bad_page("the picture header is cut short"))?;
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
            return Err(bad_page("the picture has no size"));
        }
        let length = usize::from(
            be16(bytes, after).ok_or_else(|| bad_page("the picture header is cut short"))?,
        );
        if length < SEGMENT_LENGTH_BYTES {
            return Err(bad_page("the picture header is broken"));
        }
        let end = after
            .checked_add(length)
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| bad_page("the picture header is cut short"))?;
        if is_supported_frame(marker) {
            let segment = bytes
                .get(after + SEGMENT_LENGTH_BYTES..end)
                .unwrap_or_default();
            return read_frame(segment);
        }
        if is_other_frame(marker) {
            return Err(bad_page("this kind of JPEG cannot be used"));
        }
        at = end;
    }
}

/// Writes a PDF to `out` one page at a time.
pub struct PdfWriter<W: Write> {
    out: W,
    position: u64,
    /// Where each object from [`FIRST_PAGE_OBJECT`] on starts, in object number order.
    offsets: Vec<u64>,
    pages: usize,
    width: String,
    height: String,
}

impl<W: Write> PdfWriter<W> {
    /// Starts a PDF whose pages are `width` by `height` tenths of a millimetre.
    pub fn new(out: W, width: i32, height: i32) -> Result<Self, DesignError> {
        let range = 1..=MAX_EXTENT;
        if !range.contains(&width) || !range.contains(&height) {
            return Err(DesignError::OutOfRange {
                what: "the page size",
                min: 1,
                max: MAX_EXTENT,
            });
        }
        let mut writer = Self {
            out,
            position: 0,
            offsets: Vec::new(),
            pages: 0,
            width: points(width),
            height: points(height),
        };
        // The second line holds high bytes so tools treat the file as binary.
        writer.put(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n")?;
        Ok(writer)
    }

    /// How many pages have been added.
    pub fn pages(&self) -> usize {
        self.pages
    }

    fn put(&mut self, data: &[u8]) -> Result<(), DesignError> {
        let length = u64::try_from(data.len()).unwrap_or(u64::MAX);
        let next = self
            .position
            .checked_add(length)
            .filter(|next| *next <= MAX_PDF_BYTES)
            .ok_or(DesignError::OverLimit {
                what: "the PDF size in bytes",
                limit: MAX_PDF_BYTES as usize,
            })?;
        self.out.write_all(data).map_err(|e| write_failure(&e))?;
        self.position = next;
        Ok(())
    }

    /// Writes the start of object `number` and returns where it began.
    fn start_object(&mut self, number: u32) -> Result<u64, DesignError> {
        let started = self.position;
        self.put(format!("{number} 0 obj\n").as_bytes())?;
        Ok(started)
    }

    fn simple_object(&mut self, number: u32, body: &str) -> Result<u64, DesignError> {
        let started = self.start_object(number)?;
        self.put(body.as_bytes())?;
        self.put(b"\nendobj\n")?;
        Ok(started)
    }

    /// Adds a page showing `jpeg` over the whole page.
    pub fn add_page(&mut self, jpeg: &[u8]) -> Result<(), DesignError> {
        if self.pages >= MAX_PDF_PAGES {
            return Err(DesignError::OverLimit {
                what: "the number of pages",
                limit: MAX_PDF_PAGES,
            });
        }
        let (pixel_width, pixel_height) = jpeg_size(jpeg)?;
        let page = FIRST_PAGE_OBJECT + OBJECTS_PER_PAGE * self.pages as u32;
        let (content, image) = (page + 1, page + 2);
        let (width, height) = (self.width.clone(), self.height.clone());

        let dictionary = format!(
            "<< /Type /Page /Parent {PAGES_OBJECT} 0 R /MediaBox [0 0 {width} {height}] \
             /Resources << /XObject << /Im0 {image} 0 R >> >> /Contents {content} 0 R >>"
        );
        let page_start = self.simple_object(page, &dictionary)?;

        let drawing = format!("q {width} 0 0 {height} 0 0 cm /Im0 Do Q");
        let stream = format!(
            "<< /Length {} >>\nstream\n{drawing}\nendstream",
            drawing.len()
        );
        let content_start = self.simple_object(content, &stream)?;

        let image_start = self.start_object(image)?;
        let head = format!(
            "<< /Type /XObject /Subtype /Image /Width {pixel_width} /Height {pixel_height} \
             /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            jpeg.len()
        );
        self.put(head.as_bytes())?;
        self.put(jpeg)?;
        self.put(b"\nendstream\nendobj\n")?;

        self.offsets
            .extend([page_start, content_start, image_start]);
        self.pages += 1;
        Ok(())
    }

    /// Writes the page list, the cross reference table and the trailer, and gives the output back.
    pub fn finish(mut self) -> Result<W, DesignError> {
        if self.pages == 0 {
            return Err(bad_page("a PDF needs at least one page"));
        }
        let kids: Vec<String> = (0..self.pages)
            .map(|i| format!("{} 0 R", FIRST_PAGE_OBJECT + OBJECTS_PER_PAGE * i as u32))
            .collect();
        let pages = format!(
            "<< /Type /Pages /Count {} /Kids [{}] >>",
            self.pages,
            kids.join(" ")
        );
        let pages_start = self.simple_object(PAGES_OBJECT, &pages)?;
        let catalog = format!("<< /Type /Catalog /Pages {PAGES_OBJECT} 0 R >>");
        let catalog_start = self.simple_object(CATALOG_OBJECT, &catalog)?;

        let xref_start = self.position;
        let total = FIRST_PAGE_OBJECT as usize + self.offsets.len();
        let mut table = format!("xref\n0 {total}\n{XREF_ENTRY_FREE}");
        for offset in [catalog_start, pages_start].iter().chain(&self.offsets) {
            table.push_str(&format!("{offset:010} 00000 n \n"));
        }
        table.push_str(&format!(
            "trailer\n<< /Size {total} /Root {CATALOG_OBJECT} 0 R >>\nstartxref\n{xref_start}\n%%EOF\n"
        ));
        self.put(table.as_bytes())?;
        self.out.flush().map_err(|e| write_failure(&e))?;
        Ok(self.out)
    }
}

#[cfg(test)]
mod tests;
