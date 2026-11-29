//! The zip package: content types, relationships, styles, the workbook and one part per sheet.

use crate::xlsx_write_guard::reaches_outside;
use std::collections::HashMap;
use std::io::{Cursor, Write};

use crate::xlsx_write::{
    Calculated, SavedValue, WriteBook, WriteFormat, WriteSheet, WriteValue, XlsxWriteError,
    clamp_width, clean_formula, known_error, strip_forbidden,
};
use crate::xlsx_write_chart::{chart_xml, drawing_rels, drawing_xml};

const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const FIRST_CUSTOM_FORMAT: usize = 164;
const MIN_AUTO_WIDTH: usize = 8;
const MAX_AUTO_WIDTH: usize = 60;
/// Characters a number, date or formula result is allowed when fitting a column.
const NUMBER_WIDTH: usize = 12;
const WIDTH_PADDING: usize = 2;

pub(crate) fn column_letters(col: usize) -> String {
    kh_calc::column_name(col as u32)
}

/// `A1`-style reference for a zero-based column and row.
pub(crate) fn cell_ref(col: usize, row: usize) -> String {
    format!("{}{}", column_letters(col), row + 1)
}

pub(crate) fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in strip_forbidden(s).chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct StyleKey {
    format: WriteFormat,
    bold: bool,
    // A text that starts like a formula keeps its quote mark, so editing it in Excel stays text.
    quote: bool,
}

/// The distinct cell styles; index 0 is the plain one.
struct Styles {
    keys: Vec<StyleKey>,
    index: HashMap<StyleKey, usize>,
}

impl Styles {
    fn new() -> Self {
        let mut s = Styles {
            keys: Vec::new(),
            index: HashMap::new(),
        };
        s.id(StyleKey {
            format: WriteFormat::General,
            bold: false,
            quote: false,
        });
        s
    }

    fn id(&mut self, key: StyleKey) -> usize {
        if let Some(&i) = self.index.get(&key) {
            return i;
        }
        self.keys.push(key.clone());
        self.index.insert(key, self.keys.len() - 1);
        self.keys.len() - 1
    }

    fn xml(&self) -> String {
        let codes: Vec<Option<String>> = self.keys.iter().map(|k| k.format.code()).collect();
        let mut custom: Vec<&String> = Vec::new();
        for c in codes.iter().flatten() {
            if !custom.contains(&c) {
                custom.push(c);
            }
        }
        let mut s = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="{MAIN_NS}">"#
        );
        if !custom.is_empty() {
            s.push_str(&format!(r#"<numFmts count="{}">"#, custom.len()));
            for (i, c) in custom.iter().enumerate() {
                s.push_str(&format!(
                    r#"<numFmt numFmtId="{}" formatCode="{}"/>"#,
                    FIRST_CUSTOM_FORMAT + i,
                    esc(c)
                ));
            }
            s.push_str("</numFmts>");
        }
        s.push_str(r#"<fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#);
        s.push_str(&format!(r#"<cellXfs count="{}">"#, self.keys.len()));
        for (key, code) in self.keys.iter().zip(&codes) {
            let fmt = code
                .as_ref()
                .and_then(|c| custom.iter().position(|x| *x == c))
                .map_or(0, |i| FIRST_CUSTOM_FORMAT + i);
            let quote = if key.quote { r#" quotePrefix="1""# } else { "" };
            s.push_str(&format!(
                r#"<xf numFmtId="{fmt}" fontId="{}" fillId="0" borderId="0" xfId="0" applyNumberFormat="1" applyFont="1"{quote}/>"#,
                usize::from(key.bold)
            ));
        }
        s.push_str(r#"</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#);
        s
    }
}

pub(crate) fn pack(book: &WriteBook, calc: &Calculated) -> Result<Vec<u8>, XlsxWriteError> {
    let mut styles = Styles::new();
    let sheet_parts: Vec<String> = book
        .sheets
        .iter()
        .enumerate()
        .map(|(i, s)| {
            sheet_xml(
                s,
                i,
                calc,
                &mut styles,
                book.charts.iter().any(|c| c.sheet == i),
            )
        })
        .collect();
    let mut parts: Vec<(String, String)> = vec![
        ("[Content_Types].xml".into(), content_types(book)),
        ("_rels/.rels".into(), root_rels()),
        ("xl/workbook.xml".into(), workbook(book)),
        (
            "xl/_rels/workbook.xml.rels".into(),
            workbook_rels(book.sheets.len()),
        ),
        ("xl/styles.xml".into(), styles.xml()),
    ];
    let mut next_chart = 1;
    let mut drawing_no = 0;
    for (i, (sheet, xml)) in book.sheets.iter().zip(sheet_parts).enumerate() {
        parts.push((format!("xl/worksheets/sheet{}.xml", i + 1), xml));
        let mine: Vec<_> = book.charts.iter().filter(|c| c.sheet == i).collect();
        if mine.is_empty() {
            continue;
        }
        drawing_no += 1;
        let columns = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
        parts.push((
            format!("xl/worksheets/_rels/sheet{}.xml.rels", i + 1),
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL_NS}"><Relationship Id="rId1" Type="{REL_NS}/drawing" Target="../drawings/drawing{drawing_no}.xml"/></Relationships>"#
            ),
        ));
        parts.push((
            format!("xl/drawings/drawing{drawing_no}.xml"),
            drawing_xml(columns, mine.len()),
        ));
        parts.push((
            format!("xl/drawings/_rels/drawing{drawing_no}.xml.rels"),
            drawing_rels(next_chart, mine.len()),
        ));
        for spec in mine {
            parts.push((
                format!("xl/charts/chart{next_chart}.xml"),
                chart_xml(spec, book, calc)?,
            ));
            next_chart += 1;
        }
    }
    let pack_err = |e: &dyn std::fmt::Display| XlsxWriteError::Pack(e.to_string());
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, xml) in parts {
        zip.start_file(name, options).map_err(|e| pack_err(&e))?;
        zip.write_all(xml.as_bytes()).map_err(|e| pack_err(&e))?;
    }
    Ok(zip.finish().map_err(|e| pack_err(&e))?.into_inner())
}

fn content_types(book: &WriteBook) -> String {
    let mut s = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
    );
    for i in 1..=book.sheets.len() {
        s.push_str(&format!(r#"<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#));
    }
    let drawn = (0..book.sheets.len())
        .filter(|&i| book.charts.iter().any(|c| c.sheet == i))
        .count();
    for n in 1..=drawn {
        s.push_str(&format!(r#"<Override PartName="/xl/drawings/drawing{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>"#));
    }
    for n in 1..=book.charts.len() {
        s.push_str(&format!(r#"<Override PartName="/xl/charts/chart{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>"#));
    }
    s.push_str("</Types>");
    s
}

fn root_rels() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL_NS}"><Relationship Id="rId1" Type="{REL_NS}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
    )
}

fn workbook(book: &WriteBook) -> String {
    let mut s = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="{MAIN_NS}" xmlns:r="{REL_NS}"><sheets>"#
    );
    for (i, sheet) in book.sheets.iter().enumerate() {
        s.push_str(&format!(
            r#"<sheet name="{}" sheetId="{n}" r:id="rId{n}"/>"#,
            esc(&sheet.name),
            n = i + 1
        ));
    }
    // A formula stored without a result is filled in when the file is opened.
    s.push_str(r#"</sheets><calcPr fullCalcOnLoad="1"/></workbook>"#);
    s
}

fn workbook_rels(sheets: usize) -> String {
    let mut s = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL_NS}">"#
    );
    for i in 1..=sheets {
        s.push_str(&format!(r#"<Relationship Id="rId{i}" Type="{REL_NS}/worksheet" Target="worksheets/sheet{i}.xml"/>"#));
    }
    s.push_str(&format!(
        r#"<Relationship Id="rId{}" Type="{REL_NS}/styles" Target="styles.xml"/></Relationships>"#,
        sheets + 1
    ));
    s
}

fn starts_like_formula(text: &str) -> bool {
    text.starts_with(['=', '+', '-', '@'])
}

fn auto_widths(sheet: &WriteSheet) -> Vec<f64> {
    let columns = sheet
        .rows
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(0)
        .max(sheet.widths.len());
    let mut fit = vec![0usize; columns];
    for row in &sheet.rows {
        for (c, cell) in row.iter().enumerate() {
            let len = match &cell.value {
                WriteValue::Text(t) => t.chars().count(),
                WriteValue::Empty => 0,
                _ => NUMBER_WIDTH,
            };
            fit[c] = fit[c].max(len + WIDTH_PADDING);
        }
    }
    (0..columns)
        .map(|c| match sheet.widths.get(c).copied().flatten() {
            Some(w) => clamp_width(w),
            None => fit[c].clamp(MIN_AUTO_WIDTH, MAX_AUTO_WIDTH) as f64,
        })
        .collect()
}

fn sheet_xml(
    sheet: &WriteSheet,
    si: usize,
    calc: &Calculated,
    styles: &mut Styles,
    drawing: bool,
) -> String {
    let pane = if sheet.freeze_header {
        r#"<pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/>"#
    } else {
        ""
    };
    let mut s = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="{MAIN_NS}" xmlns:r="{REL_NS}"><sheetViews><sheetView workbookViewId="0">{pane}</sheetView></sheetViews><sheetFormatPr defaultRowHeight="15"/>"#
    );
    let widths = auto_widths(sheet);
    if !widths.is_empty() {
        s.push_str("<cols>");
        for (i, w) in widths.iter().enumerate() {
            s.push_str(&format!(
                r#"<col min="{n}" max="{n}" width="{w}" customWidth="1"/>"#,
                n = i + 1
            ));
        }
        s.push_str("</cols>");
    }
    s.push_str("<sheetData>");
    for (r, row) in sheet.rows.iter().enumerate() {
        if row.iter().all(|c| c.value == WriteValue::Empty) {
            continue;
        }
        s.push_str(&format!(r#"<row r="{}">"#, r + 1));
        for (c, cell) in row.iter().enumerate() {
            let at = cell_ref(c, r);
            let header = r == 0;
            s.push_str(&cell_xml(&at, cell, (si, r, c), header, calc, styles));
        }
        s.push_str("</row>");
    }
    s.push_str("</sheetData>");
    if drawing {
        s.push_str(r#"<drawing r:id="rId1"/>"#);
    }
    s.push_str("</worksheet>");
    s
}

fn cell_xml(
    at: &str,
    cell: &crate::xlsx_write::WriteCell,
    pos: (usize, usize, usize),
    header: bool,
    calc: &Calculated,
    styles: &mut Styles,
) -> String {
    let mut format = cell.format.clone();
    if matches!(cell.value, WriteValue::Date(_)) && format == WriteFormat::General {
        format = WriteFormat::Date;
    }
    let quote = matches!(&cell.value, WriteValue::Text(t) if starts_like_formula(t));
    let mut style = |bold: bool, quote: bool| match styles.id(StyleKey {
        format: format.clone(),
        bold,
        quote,
    }) {
        0 => String::new(),
        n => format!(r#" s="{n}""#),
    };
    match &cell.value {
        WriteValue::Formula { formula, .. } if reaches_outside(formula) => format!(
            r#"<c r="{at}"{} t="inlineStr"><is><t xml:space="preserve">={}</t></is></c>"#,
            style(false, true),
            esc(clean_formula(formula))
        ),
        WriteValue::Empty => String::new(),
        WriteValue::Text(t) => format!(
            r#"<c r="{at}"{} t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
            style(header, quote),
            esc(t)
        ),
        WriteValue::Number(n) | WriteValue::Date(n) => {
            format!(r#"<c r="{at}"{}><v>{n}</v></c>"#, style(false, false))
        }
        WriteValue::Bool(b) => format!(
            r#"<c r="{at}"{} t="b"><v>{}</v></c>"#,
            style(false, false),
            u8::from(*b)
        ),
        WriteValue::Formula { formula, saved } => {
            let saved = saved.as_ref().or_else(|| calc.get(pos.0, pos.1, pos.2));
            let (kind, v) = match saved {
                Some(SavedValue::Number(n)) if n.is_finite() => {
                    (String::new(), format!("<v>{n}</v>"))
                }
                Some(SavedValue::Text(t)) => (r#" t="str""#.into(), format!("<v>{}</v>", esc(t))),
                Some(SavedValue::Bool(b)) => {
                    (r#" t="b""#.into(), format!("<v>{}</v>", u8::from(*b)))
                }
                Some(SavedValue::Error(e)) => match known_error(e) {
                    Some(e) => (r#" t="e""#.into(), format!("<v>{e}</v>")),
                    None => (String::new(), String::new()),
                },
                _ => (String::new(), String::new()),
            };
            format!(
                r#"<c r="{at}"{}{kind}><f>{}</f>{v}</c>"#,
                style(false, false),
                esc(clean_formula(formula))
            )
        }
    }
}
