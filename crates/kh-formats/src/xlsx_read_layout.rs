//! Number formats, column widths and frozen rows of an Excel file.
//!
//! Read from the style part and from each sheet part, with the same limits as the rest of the
//! reader. A part that cannot be read costs the layout only: the values are still read.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufReader, Read, Seek};

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use zip::ZipArchive;

use crate::xlsx_read::XlsxLimits;
use crate::xlsx_read_format::{Style, builtin, from_code};

/// Excel allows 64,000 cell styles; a hostile file may declare more.
const MAX_STYLES: usize = 65_536;
/// Custom number formats kept.
const MAX_CUSTOM_FORMATS: usize = 4_096;
/// First number format id that comes with a code in the file.
const FIRST_CUSTOM_ID: u32 = 164;
/// `<col>` elements read per sheet; each may cover many columns.
const MAX_COL_ELEMENTS: usize = 1_024;
/// Attributes of a font element looked at when comparing fonts.
const MAX_FONT_ATTRS: usize = 8;
/// Fills every file starts with: none and gray125.
const MADE_FILLS: usize = 2;
/// Frozen rows kept, the same limit the sheet editor has.
const MAX_FROZEN_ROWS: u32 = 1_000;
/// Widest a column may be, in characters.
const MAX_WIDTH: f64 = 255.0;
/// Excel's last row.
const LAST_ROW: u64 = 1_048_576;
const XML_BUFFER: usize = 4096;

/// What the file says about one sheet's layout.
#[derive(Debug, Clone, Default)]
pub(crate) struct SheetLayout {
    /// Column and width in characters, widths that are not the default.
    pub widths: Vec<(u32, f32)>,
    /// Rows frozen at the top.
    pub frozen_rows: u32,
    /// Cells whose style is not General, by (row, column), with the style number.
    pub styles: HashMap<(u32, u32), u32>,
}

/// The layout of a whole book.
#[derive(Debug, Default)]
pub(crate) struct Layout {
    /// One entry per cell style of the file.
    pub styles: Vec<Style>,
    /// By sheet name.
    pub sheets: HashMap<String, SheetLayout>,
    /// Some cell uses a format Sheets shows differently.
    pub inexact_formats: bool,
    /// Some cell style uses a fill or a font that differs from the file's default, other than bold.
    pub rich_styles: bool,
    /// Some sheet freezes columns, which Sheets does not.
    pub frozen_columns: bool,
}

/// What the style part says: one entry per cell style, and whether any of them has colours or fonts.
struct StyleTable {
    styles: Vec<Style>,
    rich: bool,
}

fn reader_of<R: Read>(entry: R) -> Reader<BufReader<R>> {
    let mut xml = Reader::from_reader(BufReader::new(entry));
    let config = xml.config_mut();
    config.check_end_names = false;
    config.check_comments = false;
    config.expand_empty_elements = true;
    xml
}

fn attr(element: &BytesStart<'_>, wanted: &str) -> Option<String> {
    element
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|a| a.key.local_name().as_ref() == wanted)
        .and_then(|a| {
            a.normalized_value(XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned())
        })
}

fn part<'a, R: Read + Seek>(
    archive: &'a mut ZipArchive<R>,
    name: &str,
    limits: &XlsxLimits,
) -> Option<impl Read + 'a> {
    let entry = archive.by_name(name).ok()?;
    Some(entry.take(limits.max_unpacked_bytes))
}

/// Reads the layout. Never fails: what cannot be read is left out.
pub(crate) fn read_layout<R: Read + Seek>(reader: &mut R, limits: &XlsxLimits) -> Layout {
    let Ok(mut archive) = ZipArchive::new(&mut *reader) else {
        return Layout::default();
    };
    let table = read_styles(&mut archive, limits);
    let mut layout = Layout {
        rich_styles: table.as_ref().is_some_and(|t| t.rich),
        styles: table.map(|t| t.styles).unwrap_or_default(),
        ..Layout::default()
    };
    let mut cell_budget = limits.max_cells;
    // A hostile workbook can name one large part thousands of times, so each part is scanned once.
    let mut scanned = HashSet::new();
    for (name, path) in sheet_parts(&mut archive, limits) {
        if !scanned.insert(path.clone()) {
            layout.inexact_formats = true;
            continue;
        }
        let Some(entry) = part(&mut archive, &path, limits) else {
            continue;
        };
        let sheet = scan_sheet(entry, limits, &mut cell_budget);
        layout.frozen_columns |= sheet.frozen_columns;
        layout.inexact_formats |= sheet.over_budget;
        layout.inexact_formats |= sheet
            .layout
            .styles
            .values()
            .any(|&xf| layout.styles.get(xf as usize).is_some_and(|s| !s.exact));
        layout.sheets.insert(name, sheet.layout);
    }
    layout
}

fn read_styles<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    limits: &XlsxLimits,
) -> Option<StyleTable> {
    let entry = part(archive, "xl/styles.xml", limits)?;
    let mut xml = reader_of(entry);
    let mut codes: HashMap<u32, Style> = HashMap::new();
    let mut styles = Vec::new();
    let mut in_xfs = false;
    let mut fonts: Vec<String> = Vec::new();
    let mut font_now: Option<String> = None;
    let mut used: Vec<(usize, usize)> = Vec::new();
    let mut buf = Vec::with_capacity(XML_BUFFER);
    loop {
        buf.clear();
        match xml.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                "numFmt" if codes.len() < MAX_CUSTOM_FORMATS => {
                    let id = attr(&e, "numFmtId").and_then(|v| v.parse::<u32>().ok());
                    if let (Some(id), Some(code)) = (id, attr(&e, "formatCode")) {
                        codes.insert(id, from_code(&code));
                    }
                }
                "font" if fonts.len() < MAX_STYLES => font_now = Some(String::new()),
                name if font_now.is_some() && name != "b" => {
                    if let Some(sig) = font_now.as_mut() {
                        sig.push_str(name);
                        for a in e.attributes().flatten().take(MAX_FONT_ATTRS) {
                            sig.push_str(&a.value);
                            sig.push(',');
                        }
                        sig.push(';');
                    }
                }
                "cellXfs" => in_xfs = true,
                "xf" if in_xfs && styles.len() < MAX_STYLES => {
                    let id = attr(&e, "numFmtId")
                        .and_then(|v| v.parse::<u32>().ok())
                        .unwrap_or(0);
                    let number = |name: &str| {
                        attr(&e, name)
                            .and_then(|v| v.parse::<usize>().ok())
                            .unwrap_or(0)
                    };
                    used.push((number("fontId"), number("fillId")));
                    styles.push(style_for(id, &codes));
                }
                _ => {}
            },
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                "cellXfs" => in_xfs = false,
                "font" => fonts.extend(font_now.take()),
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
    // The first two fills are the "none" and "gray125" every file has; the writer makes no others.
    let rich = used
        .iter()
        .any(|&(font, fill)| fill >= MADE_FILLS || (font != 0 && fonts.get(font) != fonts.first()));
    Some(StyleTable { styles, rich })
}

fn style_for(id: u32, codes: &HashMap<u32, Style>) -> Style {
    if id >= FIRST_CUSTOM_ID {
        codes.get(&id).cloned().unwrap_or_else(|| builtin(u32::MAX))
    } else {
        builtin(id)
    }
}

/// Sheet names with the part each one is stored in, in the order of the workbook.
fn sheet_parts<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    limits: &XlsxLimits,
) -> Vec<(String, String)> {
    let mut targets: HashMap<String, String> = HashMap::new();
    if let Some(entry) = part(archive, "xl/_rels/workbook.xml.rels", limits) {
        let mut xml = reader_of(entry);
        let mut buf = Vec::with_capacity(XML_BUFFER);
        loop {
            buf.clear();
            match xml.read_event_into(&mut buf) {
                Ok(Event::Start(e)) if e.local_name().as_ref() == "Relationship" => {
                    if let (Some(id), Some(target)) = (attr(&e, "Id"), attr(&e, "Target"))
                        && targets.len() < limits.max_entries
                    {
                        targets.insert(id, target);
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    let Some(entry) = part(archive, "xl/workbook.xml", limits) else {
        return out;
    };
    let mut xml = reader_of(entry);
    let mut buf = Vec::with_capacity(XML_BUFFER);
    loop {
        buf.clear();
        match xml.read_event_into(&mut buf) {
            Ok(Event::Start(e)) if e.local_name().as_ref() == "sheet" => {
                let name = attr(&e, "name");
                let target = attr(&e, "id").and_then(|id| targets.get(&id));
                if let (Some(name), Some(target)) = (name, target)
                    && let Some(path) = package_path(target)
                    && out.len() < limits.max_entries
                {
                    out.push((name, path));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
    out
}

/// The zip name a relationship target points to, or `None` for one that leaves the package.
fn package_path(target: &str) -> Option<String> {
    if target.split('/').any(|p| p == "..") || target.contains('\\') {
        return None;
    }
    Some(match target.strip_prefix('/') {
        Some(absolute) => absolute.to_owned(),
        None => format!("xl/{target}"),
    })
}

struct Scanned {
    layout: SheetLayout,
    frozen_columns: bool,
    over_budget: bool,
}

fn scan_sheet<R: Read>(entry: R, limits: &XlsxLimits, cell_budget: &mut usize) -> Scanned {
    let mut xml = reader_of(entry);
    let mut out = Scanned {
        layout: SheetLayout::default(),
        frozen_columns: false,
        over_budget: false,
    };
    let mut widths: BTreeMap<u32, f32> = BTreeMap::new();
    let mut col_elements = 0usize;
    let mut pane_seen = false;
    let (mut row, mut next_col) = (0u32, 0u32);
    let mut buf = Vec::with_capacity(XML_BUFFER);
    loop {
        buf.clear();
        match xml.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                "col" if col_elements < MAX_COL_ELEMENTS => {
                    col_elements += 1;
                    add_widths(&e, limits, &mut widths);
                }
                "pane" if !pane_seen => {
                    pane_seen = true;
                    read_pane(&e, &mut out);
                }
                "row" => {
                    row = attr(&e, "r")
                        .and_then(|v| v.parse::<u64>().ok())
                        .filter(|r| (1..=LAST_ROW).contains(r))
                        .map_or(row.saturating_add(1), |r| (r - 1) as u32);
                    next_col = 0;
                }
                "c" => {
                    let col = attr(&e, "r")
                        .and_then(|r| column_of(&r))
                        .filter(|&c| c < limits.max_columns)
                        .unwrap_or(next_col);
                    next_col = col.saturating_add(1);
                    let xf = attr(&e, "s").and_then(|v| v.parse::<u32>().ok());
                    if let Some(xf) = xf.filter(|&xf| xf != 0) {
                        if *cell_budget == 0 {
                            out.over_budget = true;
                        } else if col < limits.max_columns
                            && out.layout.styles.insert((row, col), xf).is_none()
                        {
                            *cell_budget -= 1;
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
    out.layout.widths = widths.into_iter().collect();
    out
}

fn read_pane(e: &BytesStart<'_>, out: &mut Scanned) {
    let frozen = attr(e, "state").is_some_and(|s| s.starts_with("frozen"));
    if !frozen {
        return;
    }
    let count = |name: &str| {
        attr(e, name)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|n| n.is_finite() && *n > 0.0)
    };
    if let Some(rows) = count("ySplit") {
        out.layout.frozen_rows = rows.min(f64::from(MAX_FROZEN_ROWS)) as u32;
    }
    out.frozen_columns |= count("xSplit").is_some();
}

fn add_widths(e: &BytesStart<'_>, limits: &XlsxLimits, widths: &mut BTreeMap<u32, f32>) {
    let parse = |name: &str| attr(e, name).and_then(|v| v.parse::<u32>().ok());
    let width = attr(e, "width").and_then(|v| v.parse::<f64>().ok());
    let hidden = attr(e, "hidden").is_some_and(|v| v == "1" || v == "true");
    let (Some(min), Some(max), Some(width)) = (parse("min"), parse("max"), width) else {
        return;
    };
    if hidden || !width.is_finite() || width <= 0.0 || min == 0 {
        return;
    }
    let last = max.min(limits.max_columns).max(min);
    for col in (min - 1)..last.min(limits.max_columns) {
        widths.insert(col, width.min(MAX_WIDTH) as f32);
    }
}

/// Zero-based column of a cell name such as `B7`.
fn column_of(name: &str) -> Option<u32> {
    let mut column = 0u32;
    let mut letters = 0;
    for c in name.chars().take_while(char::is_ascii_alphabetic) {
        column = column
            .checked_mul(26)?
            .checked_add(u32::from(c.to_ascii_uppercase() as u8 - b'A') + 1)?;
        letters += 1;
    }
    (letters > 0).then(|| column - 1)
}

#[cfg(test)]
mod tests;
