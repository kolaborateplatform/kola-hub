//! Excel reader tests on small workbooks built here, so no binary fixtures are committed.
#![allow(clippy::unwrap_used)]

use std::io::{Cursor, Write};

use kh_formats::{XlsxBook, XlsxBudget, XlsxError, XlsxLimits, XlsxValue};
use proptest::prelude::*;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/></Types>"#;
const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
const WORKBOOK: &str = r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Stock" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
const WORKBOOK_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#;
const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="14" applyNumberFormat="1"/></cellXfs></styleSheet>"#;
const STRINGS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="2"><si><t>Item</t></si><si><t>Price</t></si></sst>"#;

fn sheet(rows: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{rows}</sheetData></worksheet>"#
    )
}

fn workbook(sheet_xml: &str, strings: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let parts = [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("xl/workbook.xml", WORKBOOK),
        ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
        ("xl/styles.xml", STYLES),
        ("xl/sharedStrings.xml", strings),
        ("xl/worksheets/sheet1.xml", sheet_xml),
    ];
    let all = parts
        .iter()
        .map(|(name, text)| (*name, text.as_bytes()))
        .chain(extra.iter().copied());
    for (name, bytes) in all {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn open(bytes: Vec<u8>, limits: XlsxLimits) -> Result<XlsxBook<Cursor<Vec<u8>>>, XlsxError> {
    XlsxBook::open(Cursor::new(bytes), limits)
}

const ROWS: &str = r#"<row r="2"><c r="B2" t="s"><v>0</v></c><c r="C2" t="s"><v>1</v></c></row><row r="3"><c r="B3" t="inlineStr"><is><t>Beans</t></is></c><c r="C3"><v>0.30000000000000004</v></c></row><row r="5"><c r="B5" s="1"><v>46355</v></c><c r="C5"><f>C3*2</f><v>0.6</v></c></row>"#;

#[test]
fn reads_values_dates_formulas_and_a_table() {
    let mut book = open(workbook(&sheet(ROWS), STRINGS, &[]), XlsxLimits::default()).unwrap();
    assert_eq!(book.sheet_names(), ["Stock"]);
    let cells = book.read_sheet("Stock").unwrap().cells;
    assert_eq!(cells.len(), 6);
    assert_eq!(cells[4].value, XlsxValue::Date("2026-11-29".into()));
    assert_eq!(cells[5].formula.as_deref(), Some("C3*2"));

    let table = book.read_table("Stock").unwrap();
    assert_eq!(table.column_names(), ["Item", "Price"]);
    assert_eq!(table.row_count(), 3, "the empty row 4 is kept");
    assert_eq!(table.cell(0, 1), Some("0.3"));
    assert_eq!(table.cell(1, 0), Some(""));
    assert_eq!(table.cell(2, 0), Some("2026-11-29"));
}

#[test]
fn reports_what_will_not_be_kept() {
    let extra: &[(&str, &[u8])] = &[("xl/vbaProject.bin", b"\x00\x01"), ("xl/media/a.png", b"x")];
    let book = open(
        workbook(&sheet(ROWS), STRINGS, extra),
        XlsxLimits::default(),
    )
    .unwrap();
    assert!(book.contents().macros && book.contents().pictures);
    assert!(!book.contents().charts);
}

#[test]
fn refuses_numbers_that_would_size_huge_buffers() {
    let strings = STRINGS.replace(
        r#"uniqueCount="2""#,
        r#"uniqueCount="18446744073709551615""#,
    );
    let result = open(workbook(&sheet(ROWS), &strings, &[]), XlsxLimits::default());
    assert!(matches!(result, Err(XlsxError::TooLarge(_))));

    let shared =
        r#"<row r="1"><c r="A1"><f t="shared" ref="A1:A2" si="4000000000">1</f><v>1</v></c></row>"#;
    let result = open(
        workbook(&sheet(shared), STRINGS, &[]),
        XlsxLimits::default(),
    );
    assert!(matches!(result, Err(XlsxError::TooLarge(_))));
}

#[test]
fn refuses_cell_names_that_would_wrap_round() {
    for name in ["A4294967297", "ZZZZZZZZ1"] {
        let rows = format!(r#"<row r="1"><c r="{name}"><v>1</v></c></row>"#);
        let result = open(workbook(&sheet(&rows), STRINGS, &[]), XlsxLimits::default());
        assert!(matches!(result, Err(XlsxError::Damaged)), "{name}");
    }
}

#[test]
fn refuses_a_file_that_unpacks_to_too_much() {
    let big = vec![b' '; 4 << 20];
    let extra: &[(&str, &[u8])] = &[("xl/extra.xml", &big)];
    let limits = XlsxLimits {
        max_unpacked_bytes: 1 << 20,
        ..XlsxLimits::default()
    };
    let result = open(workbook(&sheet(ROWS), STRINGS, extra), limits);
    assert!(matches!(result, Err(XlsxError::TooLarge(_))));
}

#[test]
fn refuses_too_many_parts_cells_and_spread_out_tables() {
    let limits = XlsxLimits {
        max_entries: 3,
        ..XlsxLimits::default()
    };
    assert!(open(workbook(&sheet(ROWS), STRINGS, &[]), limits).is_err());

    let limits = XlsxLimits {
        max_cells: 2,
        ..XlsxLimits::default()
    };
    let mut book = open(workbook(&sheet(ROWS), STRINGS, &[]), limits).unwrap();
    assert!(matches!(
        book.read_sheet("Stock"),
        Err(XlsxError::TooLarge(_))
    ));

    let far = r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="1048576"><c r="ZZ1048576"><v>1</v></c></row>"#;
    let mut book = open(workbook(&sheet(far), STRINGS, &[]), XlsxLimits::default()).unwrap();
    assert!(matches!(
        book.read_table("Stock"),
        Err(XlsxError::TooLarge(_))
    ));
}

#[test]
fn refuses_files_that_are_not_workbooks() {
    let result = open(b"name,price\n".to_vec(), XlsxLimits::default());
    assert!(matches!(result, Err(XlsxError::NotXlsx)));
    let mut book = open(workbook(&sheet(ROWS), STRINGS, &[]), XlsxLimits::default()).unwrap();
    assert!(matches!(
        book.read_sheet("Missing"),
        Err(XlsxError::NoSuchSheet)
    ));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn damaged_sheets_never_panic(
        at in 0usize..ROWS.len(),
        cut in 0usize..40,
        junk in "[<>/=\"A-Z0-9:a-z ]{0,12}",
    ) {
        let end = (at + cut).min(ROWS.len());
        let damaged = format!("{}{junk}{}", &ROWS[..at], &ROWS[end..]);
        if let Ok(mut book) = open(workbook(&sheet(&damaged), STRINGS, &[]), XlsxLimits::default()) {
            let _ = book.read_table("Stock");
        }
    }
}

#[test]
fn refuses_oversize_shared_strings_by_their_own_cap() {
    let text = "x".repeat(2 << 20);
    let strings = STRINGS.replace("<t>Item</t>", &format!("<t>{text}</t>"));
    let limits = XlsxLimits {
        max_shared_strings_bytes: 1 << 20,
        ..XlsxLimits::default()
    };
    let result = open(workbook(&sheet(ROWS), &strings, &[]), limits);
    assert!(matches!(result, Err(XlsxError::TooLarge(_))));
}

#[test]
fn one_budget_covers_every_sheet_read() {
    let limits = XlsxLimits {
        max_cells: 10,
        ..XlsxLimits::default()
    };
    let mut book = open(workbook(&sheet(ROWS), STRINGS, &[]), limits).unwrap();
    let mut budget = book.budget();
    assert!(book.read_sheet_within("Stock", &mut budget).is_ok());
    assert_eq!(budget.cells, 4);
    let mut tight = XlsxBudget { cells: 5, ..budget };
    assert!(book.read_sheet_within("Stock", &mut tight).is_err());
}
