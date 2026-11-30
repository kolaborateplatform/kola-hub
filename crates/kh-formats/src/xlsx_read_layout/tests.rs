//! Layout reading on workbooks made here: by the writer, and by hand with hostile parts.
#![allow(clippy::unwrap_used)]

use std::io::{Cursor, Write};

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::{
    WriteBook, WriteCell, WriteFormat, WriteSheet, XlsxBook, XlsxFormat, XlsxLimits, write_xlsx,
};

const TYPES: &str = r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#;
const ROOT: &str = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
const BOOK: &str = r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Stock" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
const BOOK_RELS: &str = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;

fn by_hand(styles: &str, sheet_head: &str, rows: &str) -> Vec<u8> {
    by_hand_with(BOOK, styles, sheet_head, rows)
}

fn by_hand_with(book: &str, styles: &str, sheet_head: &str, rows: &str) -> Vec<u8> {
    let sheet = format!(
        r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{sheet_head}<sheetData>{rows}</sheetData></worksheet>"#
    );
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let parts = [
        ("[Content_Types].xml", TYPES.to_owned()),
        ("_rels/.rels", ROOT.to_owned()),
        ("xl/workbook.xml", book.to_owned()),
        ("xl/_rels/workbook.xml.rels", BOOK_RELS.to_owned()),
        ("xl/styles.xml", styles.to_owned()),
        ("xl/worksheets/sheet1.xml", sheet),
    ];
    for (name, text) in parts {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn styles(codes: &str, xfs: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts>{codes}</numFmts><cellXfs>{xfs}</cellXfs></styleSheet>"#
    )
}

fn open(bytes: Vec<u8>) -> XlsxBook<Cursor<Vec<u8>>> {
    XlsxBook::open(Cursor::new(bytes), XlsxLimits::default()).unwrap()
}

#[test]
fn what_the_writer_saves_is_read_back() {
    let sheet = WriteSheet {
        name: "Stock".to_owned(),
        rows: vec![
            vec![
                WriteCell::text("item"),
                WriteCell::text("price"),
                WriteCell::text("day"),
            ],
            vec![
                WriteCell::text("Beans"),
                WriteCell::number(2_700_000.0).with_format(WriteFormat::ugx()),
                WriteCell::date_iso("2026-11-18").unwrap(),
            ],
            vec![
                WriteCell::text("Share"),
                WriteCell::number(0.125).with_format(WriteFormat::Percent),
                WriteCell::number(1234.5).with_format(WriteFormat::Decimal),
            ],
        ],
        widths: vec![Some(24.0), None, Some(14.0)],
        freeze_header: true,
    };
    let bytes = write_xlsx(&WriteBook {
        sheets: vec![sheet],
        charts: Vec::new(),
    })
    .unwrap();
    let mut book = open(bytes);
    assert!(!book.contents().inexact_formats);
    let read = book.read_sheet("Stock").unwrap();
    let at = |row, column| {
        read.cells
            .iter()
            .find(|c| (c.row, c.column) == (row, column))
            .unwrap()
    };
    assert_eq!(
        at(1, 1).format,
        XlsxFormat::Currency {
            code: "UGX".into(),
            decimals: 0
        }
    );
    assert_eq!(at(1, 2).format, XlsxFormat::Date);
    assert!(at(1, 2).date_serial.is_some());
    assert_eq!(at(2, 1).format, XlsxFormat::Percent { decimals: 1 });
    assert_eq!(
        at(2, 2).format,
        XlsxFormat::Number {
            decimals: 2,
            thousands: true
        }
    );
    assert_eq!(at(1, 0).format, XlsxFormat::General);
    assert_eq!(read.frozen_rows, 1);
    let width = |col| read.column_widths.iter().find(|w| w.0 == col).map(|w| w.1);
    assert_eq!(width(0), Some(24.0));
    assert_eq!(width(2), Some(14.0));
}

#[test]
fn unusual_formats_and_frozen_columns_are_reported() {
    let xfs = r#"<xf numFmtId="0"/><xf numFmtId="165"/><xf numFmtId="166"/>"#;
    let codes = r#"<numFmt numFmtId="165" formatCode="dd/mm/yyyy"/><numFmt numFmtId="166" formatCode="0.00E+00"/>"#;
    let head = r#"<sheetViews><sheetView><pane xSplit="1" ySplit="2" state="frozen"/></sheetView></sheetViews>"#;
    let rows = r#"<row r="1"><c r="A1" s="1"><v>46000</v></c><c r="B1" s="2"><v>5</v></c></row>"#;
    let mut book = open(by_hand(&styles(codes, xfs), head, rows));
    assert!(book.contents().inexact_formats);
    assert!(book.contents().frozen_columns);
    let read = book.read_sheet("Stock").unwrap();
    assert_eq!(read.frozen_rows, 2);
    assert_eq!(read.cells[0].format, XlsxFormat::Date);
    assert_eq!(read.cells[1].format, XlsxFormat::General);
}

#[test]
fn hostile_style_and_layout_parts_never_panic_or_grow() {
    let long_code = "0".repeat(300_000);
    let codes = format!(
        r#"<numFmt numFmtId="170" formatCode="{long_code}"/><numFmt numFmtId="x" formatCode="0"/><numFmt/>"#
    );
    let mut xfs =
        String::from(r#"<xf numFmtId="170"/><xf numFmtId="4294967295"/><xf numFmtId="-3"/>"#);
    xfs.push_str(&r#"<xf numFmtId="2"/>"#.repeat(70_000));
    let head = r#"<sheetViews><sheetView><pane ySplit="1e308" state="frozen"/><pane ySplit="5" state="frozen"/></sheetView></sheetViews><cols><col min="0" max="4000000000" width="9"/><col min="1" max="3" width="NaN"/><col min="2" max="1" width="-4"/><col min="1" max="99999999999" width="1e300"/><col/></cols>"#;
    let rows = r#"<row r="1"><c r="A1" s="1"><v>1</v></c><c r="B1" s="99999999"><v>2</v></c><c r="C1" s="notanumber"><v>3</v></c><c s="2"><v>5</v></c></row>"#;
    let mut book = open(by_hand(&styles(&codes, &xfs), head, rows));
    let read = book.read_sheet("Stock").unwrap();
    assert!(read.frozen_rows <= 1_000);
    assert!(read.column_widths.len() <= 16_384);
    assert!(
        read.column_widths
            .iter()
            .all(|w| w.1.is_finite() && w.1 <= 255.0)
    );
}

#[test]
fn a_sheet_part_outside_the_package_is_not_followed() {
    assert_eq!(package_path_for("../../etc/passwd"), None);
    assert_eq!(package_path_for("a\\b"), None);
    assert_eq!(
        package_path_for("worksheets/sheet1.xml").as_deref(),
        Some("xl/worksheets/sheet1.xml")
    );
    assert_eq!(
        package_path_for("/xl/worksheets/sheet1.xml").as_deref(),
        Some("xl/worksheets/sheet1.xml")
    );
}

fn package_path_for(target: &str) -> Option<String> {
    super::package_path(target)
}

#[test]
fn a_missing_styles_part_costs_only_the_formats() {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let sheet = r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" s="1"><v>7</v></c></row></sheetData></worksheet>"#;
    for (name, text) in [
        ("[Content_Types].xml", TYPES),
        ("_rels/.rels", ROOT),
        ("xl/workbook.xml", BOOK),
        ("xl/_rels/workbook.xml.rels", BOOK_RELS),
        ("xl/worksheets/sheet1.xml", sheet),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    let mut book = open(zip.finish().unwrap().into_inner());
    let read = book.read_sheet("Stock").unwrap();
    assert_eq!(read.cells.len(), 1);
    assert_eq!(read.cells[0].format, XlsxFormat::General);
}

#[test]
fn dates_from_a_1904_workbook_count_from_1900_and_a_bare_time_stays_text() {
    let book = BOOK.replace("<sheets>", r#"<workbookPr date1904="1"/><sheets>"#);
    let styles = styles(
        "",
        r#"<xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="20"/>"#,
    );
    let rows = r#"<row r="1"><c r="A1" s="1"><v>0</v></c><c r="B1" s="1"><v>1.5</v></c></row>"#;
    let mut open = open(by_hand_with(&book, &styles, "", rows));
    let read = open.read_sheet("Stock").unwrap();
    assert_eq!(read.cells[0].date_serial, iso("1904-01-01"));
    assert_eq!(
        read.cells[1].date_serial,
        iso("1904-01-02").map(|d| d + 0.5)
    );

    let rows = r#"<row r="1"><c r="A1" s="2"><v>0.5</v></c></row>"#;
    let mut open = self::open(by_hand(&styles, "", rows));
    let read = open.read_sheet("Stock").unwrap();
    assert_eq!(read.cells[0].date_serial, None);
}

fn iso(day: &str) -> Option<f64> {
    crate::xlsx_write_table::iso_to_serial(day)
}

#[test]
fn a_part_named_by_many_sheets_is_scanned_once() {
    let again = r#"<sheet name="Again" sheetId="2" r:id="rId1"/></sheets>"#;
    let book = BOOK.replace("</sheets>", again);
    let styles = styles("", r#"<xf numFmtId="0"/>"#);
    let head = r#"<cols><col min="1" max="1" width="20"/></cols>"#;
    let bytes = by_hand_with(&book, &styles, head, "");
    let layout = super::read_layout(&mut Cursor::new(bytes), &XlsxLimits::default());
    assert!(layout.sheets.contains_key("Stock"));
    assert!(!layout.sheets.contains_key("Again"));
    assert!(layout.inexact_formats);
}

const PLAIN_STYLES: &str = r#"<?xml version="1.0"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="1"><font><sz val="11"/><name val="Arial"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0"/></cellXfs></styleSheet>"#;
const FILLED_STYLES: &str = r#"<?xml version="1.0"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="1"><font><sz val="11"/><name val="Arial"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFFF0000"/></patternFill></fill></fills><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0"/><xf numFmtId="0" fontId="0" fillId="2"/></cellXfs></styleSheet>"#;
const COLOURED_FONT_STYLES: &str = r#"<?xml version="1.0"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Arial"/></font><font><sz val="11"/><color rgb="FF00FF00"/><name val="Arial"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0"/><xf numFmtId="0" fontId="1" fillId="0"/></cellXfs></styleSheet>"#;

#[test]
fn only_real_colours_and_fonts_are_marked() {
    let rows = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>x</t></is></c></row>"#;
    let rich = |styles: &str| open(by_hand(styles, "", rows)).contents().rich_styles;
    assert!(!rich(PLAIN_STYLES));
    assert!(rich(FILLED_STYLES));
    assert!(rich(COLOURED_FONT_STYLES));

    let made = write_xlsx(&WriteBook {
        sheets: vec![WriteSheet {
            name: "Stock".to_owned(),
            rows: vec![vec![WriteCell::text("head"), WriteCell::number(1.0)]],
            widths: Vec::new(),
            freeze_header: true,
        }],
        charts: Vec::new(),
    })
    .unwrap();
    assert!(!open(made).contents().rich_styles);
}
