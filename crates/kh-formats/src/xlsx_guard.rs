//! Checks an Excel file before the workbook library sees it.
//!
//! The library sizes some buffers from numbers written in the file, and the app closes if such a
//! buffer cannot be made. Declared zip sizes can lie too, so every entry is unpacked and counted here.

use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use zip::ZipArchive;

use crate::xlsx_read::{XlsxContents, XlsxError, XlsxLimits};

/// Small workbooks compress very well, so the ratio rule starts above this unpacked size.
const RATIO_FLOOR_BYTES: u64 = 32 << 20;
const MAX_XML_BUFFER_START: usize = 4096;
/// The last row and column Excel has.
const LAST_ROW: u64 = 1_048_576;
const LAST_COLUMN: u64 = 16_384;

pub(crate) fn preflight<R: Read + Seek>(
    reader: &mut R,
    limits: &XlsxLimits,
) -> Result<XlsxContents, XlsxError> {
    let file_len = reader.seek(SeekFrom::End(0))?;
    if file_len > limits.max_file_bytes {
        return Err(XlsxError::TooLarge("the file is too big"));
    }
    reader.seek(SeekFrom::Start(0))?;
    let mut archive = ZipArchive::new(&mut *reader).map_err(|_| XlsxError::NotXlsx)?;
    if archive.len() > limits.max_entries {
        return Err(XlsxError::TooLarge("the file has too many parts"));
    }
    let mut contents = XlsxContents::default();
    let mut unpacked = 0u64;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|_| XlsxError::Locked)?;
        let name = entry.name().map_err(|_| XlsxError::Damaged)?;
        note_contents(&name, &mut contents);
        let is_strings = name.to_ascii_lowercase().contains("sharedstrings");
        drop(name);
        let left = limits.max_unpacked_bytes - unpacked;
        let mut counted = Counted {
            inner: entry.take(left + 1),
            read: 0,
        };
        check_entry(&mut counted, limits)?;
        io::copy(&mut counted, &mut io::sink()).map_err(|_| XlsxError::Damaged)?;
        if is_strings && counted.read > limits.max_shared_strings_bytes {
            return Err(XlsxError::TooLarge("the shared texts are too large"));
        }
        unpacked += counted.read;
        if unpacked > limits.max_unpacked_bytes {
            return Err(XlsxError::TooLarge("the file unpacks to too much data"));
        }
        let ratio_limit = file_len.saturating_mul(limits.max_ratio);
        if unpacked > RATIO_FLOOR_BYTES && unpacked > ratio_limit {
            return Err(XlsxError::TooLarge("the file unpacks far beyond its size"));
        }
    }
    reader.seek(SeekFrom::Start(0))?;
    Ok(contents)
}

fn note_contents(name: &str, contents: &mut XlsxContents) {
    let name = name.to_ascii_lowercase();
    contents.macros |= name.ends_with("vbaproject.bin");
    contents.charts |= name.starts_with("xl/charts/");
    contents.pictures |= name.starts_with("xl/media/");
    contents.comments |= name.starts_with("xl/comments") || name.starts_with("xl/threadedcomments");
    contents.pivot_tables |= name.starts_with("xl/pivottables/");
}

struct Counted<R> {
    inner: R,
    read: u64,
}

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        Ok(n)
    }
}

/// Reads an entry as XML, the same way the workbook library does, and refuses dangerous numbers.
/// Reading stops at the first thing that is not XML: the library stops there too.
fn check_entry<R: Read>(entry: &mut R, limits: &XlsxLimits) -> Result<(), XlsxError> {
    let mut buffered = BufReader::new(entry);
    let start = buffered.fill_buf().map_err(|_| XlsxError::Damaged)?;
    if start.starts_with(&[0xFF, 0xFE]) || start.starts_with(&[0xFE, 0xFF]) {
        return Err(XlsxError::Unsupported("text saved as UTF-16"));
    }
    let mut xml = Reader::from_reader(buffered);
    let config = xml.config_mut();
    config.check_end_names = false;
    config.check_comments = false;
    config.expand_empty_elements = true;
    let mut buf = Vec::with_capacity(MAX_XML_BUFFER_START);
    loop {
        buf.clear();
        match xml.read_event_into(&mut buf) {
            Ok(Event::Start(element)) => check_element(&element, limits)?,
            Ok(Event::Eof) | Err(_) => return Ok(()),
            Ok(_) => {}
        }
    }
}

fn check_element(element: &BytesStart<'_>, limits: &XlsxLimits) -> Result<(), XlsxError> {
    let name = element.local_name();
    match name.as_ref() {
        "sst" => check_number(element, "uniqueCount", limits.max_shared_strings),
        "f" => check_number(element, "si", limits.max_shared_formulas),
        "dimension" => check_references(element, "ref"),
        "c" | "row" => check_references(element, "r"),
        _ => Ok(()),
    }
}

fn check_number(element: &BytesStart<'_>, wanted: &str, max: u64) -> Result<(), XlsxError> {
    for attribute in element.attributes().with_checks(false).flatten() {
        if attribute.key.local_name().as_ref() != wanted {
            continue;
        }
        let fits = attribute.value.parse::<u64>().is_ok_and(|n| n <= max);
        if !fits {
            return Err(XlsxError::TooLarge(
                "the file declares more than it can hold",
            ));
        }
    }
    Ok(())
}

/// The workbook library reads cell names with unchecked sums, so a huge one would wrap round to a
/// real cell. A sheet size written backwards, such as `B2:A1`, upsets it too.
fn check_references(element: &BytesStart<'_>, wanted: &str) -> Result<(), XlsxError> {
    for attribute in element.attributes().with_checks(false).flatten() {
        if attribute.key.local_name().as_ref() != wanted {
            continue;
        }
        let corners: Vec<_> = attribute.value.split(':').map(position).collect();
        let outside = |&(row, column): &(u64, u64)| row > LAST_ROW || column > LAST_COLUMN;
        let backwards = matches!(corners[..], [a, b] if b.0 < a.0 || b.1 < a.1);
        if backwards || corners.iter().any(outside) {
            return Err(XlsxError::Damaged);
        }
    }
    Ok(())
}

/// Row and column of a cell name, saturating on nonsense. Only used to check bounds.
fn position(cell: &str) -> (u64, u64) {
    let mut row = 0u64;
    let mut column = 0u64;
    for c in cell.chars() {
        if let Some(digit) = c.to_digit(10) {
            row = row.saturating_mul(10).saturating_add(u64::from(digit));
        } else if c.is_ascii_alphabetic() {
            let letter = u64::from(c.to_ascii_uppercase() as u8 - b'A') + 1;
            column = column.saturating_mul(26).saturating_add(letter);
        }
    }
    (row, column)
}
