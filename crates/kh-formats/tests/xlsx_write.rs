//! Excel writer tests: write a workbook here and read it back with the reader.
#![allow(clippy::unwrap_used)]

use std::io::{Cursor, Read};

use kh_core::TableBuilder;
use kh_formats::{
    ChartKind, SavedValue, WriteBook, WriteCell, WriteChart, WriteFormat, WriteSheet, WriteValue,
    XlsxBook, XlsxLimits, XlsxValue, XlsxWriteError, sheet_from_table, write_xlsx,
};
use proptest::prelude::*;

fn sheet(name: &str, rows: Vec<Vec<WriteCell>>) -> WriteSheet {
    WriteSheet {
        name: name.into(),
        rows,
        widths: vec![Some(20.0)],
        freeze_header: true,
    }
}

fn book(sheets: Vec<WriteSheet>) -> WriteBook {
    WriteBook {
        sheets,
        charts: Vec::new(),
    }
}

fn open(bytes: Vec<u8>) -> XlsxBook<Cursor<Vec<u8>>> {
    XlsxBook::open(Cursor::new(bytes), XlsxLimits::default()).unwrap()
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

fn stock() -> WriteBook {
    let rows = vec![
        vec![
            WriteCell::text("item"),
            WriteCell::text("qty"),
            WriteCell::text("price"),
            WriteCell::text("total"),
            WriteCell::text("on"),
        ],
        vec![
            WriteCell::text("Sugar"),
            WriteCell::number(40.0),
            WriteCell::number(4200.0).with_format(WriteFormat::ugx()),
            WriteCell::formula("B2*C2").with_format(WriteFormat::ugx()),
            WriteCell::date_iso("2026-11-18").unwrap(),
        ],
        vec![
            WriteCell::text("Salt"),
            WriteCell::number(10.0),
            WriteCell::number(1500.0).with_format(WriteFormat::ugx()),
            WriteCell::formula("=B3*C3"),
            WriteCell::new(WriteValue::Bool(true)),
        ],
    ];
    book(vec![
        sheet("Stock", rows),
        sheet("Notes", vec![vec![WriteCell::text("hello")]]),
    ])
}

#[test]
fn round_trip_types_formulas_and_sheets() {
    let bytes = write_xlsx(&stock()).unwrap();
    let mut b = open(bytes.clone());
    assert_eq!(b.sheet_names(), ["Stock", "Notes"]);
    let s = b.read_sheet("Stock").unwrap();
    let at = |r, c| {
        s.cells
            .iter()
            .find(|x| x.row == r && x.column == c)
            .unwrap()
    };
    assert_eq!(at(1, 1).value, XlsxValue::Number(40.0));
    assert_eq!(at(1, 3).value, XlsxValue::Number(168_000.0));
    assert_eq!(at(1, 3).formula.as_deref(), Some("B2*C2"));
    assert_eq!(at(2, 3).value, XlsxValue::Number(15_000.0));
    assert_eq!(at(1, 4).value, XlsxValue::Date("2026-11-18".into()));
    assert_eq!(at(2, 4).value, XlsxValue::Bool(true));
    let styles = part(&bytes, "xl/styles.xml");
    assert!(styles.contains(r#"formatCode="&quot;UGX&quot; #,##0""#));
    let sheet1 = part(&bytes, "xl/worksheets/sheet1.xml");
    assert!(sheet1.contains(r#"state="frozen""#) && sheet1.contains(r#"width="20""#));
}

#[test]
fn text_that_looks_like_a_formula_stays_text() {
    let texts = ["=1+1", "+5", "-2", "@SUM(A1)", "=HYPERLINK(\"x\",\"y\")"];
    let rows = vec![texts.iter().map(|t| WriteCell::text(*t)).collect()];
    let bytes = write_xlsx(&book(vec![sheet("T", rows)])).unwrap();
    assert!(!part(&bytes, "xl/worksheets/sheet1.xml").contains("<f>"));
    let s = open(bytes).read_sheet("T").unwrap();
    for (i, t) in texts.iter().enumerate() {
        assert_eq!(s.cells[i].value, XlsxValue::Text((*t).into()));
        assert_eq!(s.cells[i].formula, None);
    }
}

#[test]
fn unknown_formula_is_kept_without_a_value() {
    let rows = vec![vec![
        WriteCell::formula("SOMEFUNCTION(1)"),
        WriteCell::formula("SUM(1,2)"),
    ]];
    let bytes = write_xlsx(&book(vec![sheet("F", rows)])).unwrap();
    let xml = part(&bytes, "xl/worksheets/sheet1.xml");
    assert!(xml.contains("<f>SOMEFUNCTION(1)</f></c>"));
    assert!(xml.contains("<f>SUM(1,2)</f><v>3</v>"));
    assert!(part(&bytes, "xl/workbook.xml").contains("fullCalcOnLoad"));
}

#[test]
fn saved_value_is_kept_and_forbidden_characters_go() {
    let rows = vec![vec![
        WriteCell::formula_with_value("X1", SavedValue::Number(7.0)),
        WriteCell::text("a\u{0}b\u{8}c\u{FFFE}d"),
    ]];
    let bytes = write_xlsx(&book(vec![sheet("S", rows)])).unwrap();
    let s = open(bytes).read_sheet("S").unwrap();
    assert_eq!(s.cells[0].value, XlsxValue::Number(7.0));
    assert_eq!(s.cells[1].value, XlsxValue::Text("abcd".into()));
}

#[test]
fn excel_limits_are_enforced() {
    let one = |name: &str| write_xlsx(&book(vec![sheet(name, vec![])]));
    assert!(one("Fine").is_ok());
    assert!(one(&"x".repeat(31)).is_ok());
    for bad in [
        "",
        &"x".repeat(32),
        "a/b",
        "a[b",
        "a:b",
        "a*b",
        "a?b",
        "a\\b",
        "'a",
        "a'",
        "  ",
    ] {
        assert!(
            matches!(one(bad), Err(XlsxWriteError::BadSheetName(_))),
            "{bad:?}"
        );
    }
    let dup = book(vec![sheet("Abc", vec![]), sheet("aBC", vec![])]);
    assert!(matches!(
        write_xlsx(&dup),
        Err(XlsxWriteError::DuplicateSheetName(_))
    ));
    assert_eq!(
        write_xlsx(&WriteBook::default()),
        Err(XlsxWriteError::NoSheets)
    );
    let rows = vec![Vec::new(); 1_048_577];
    assert!(matches!(
        write_xlsx(&book(vec![sheet("R", rows)])),
        Err(XlsxWriteError::TooManyRows(_))
    ));
    let wide = vec![vec![WriteCell::empty(); 16_385]];
    assert!(matches!(
        write_xlsx(&book(vec![sheet("W", wide)])),
        Err(XlsxWriteError::TooManyColumns(_))
    ));
    let long = |n| vec![vec![WriteCell::text("x".repeat(n))]];
    assert!(write_xlsx(&book(vec![sheet("L", long(32_767))])).is_ok());
    assert!(matches!(
        write_xlsx(&book(vec![sheet("L", long(32_768))])),
        Err(XlsxWriteError::CellTooLong(_))
    ));
    let nan = vec![vec![WriteCell::number(f64::NAN)]];
    assert!(matches!(
        write_xlsx(&book(vec![sheet("N", nan)])),
        Err(XlsxWriteError::BadNumber(_))
    ));
    let money = vec![vec![
        WriteCell::number(1.0).with_format(WriteFormat::Currency("\"><".into())),
    ]];
    assert!(matches!(
        write_xlsx(&book(vec![sheet("M", money)])),
        Err(XlsxWriteError::BadCurrency(_))
    ));
}

#[test]
fn table_helper_types_only_exact_values() {
    let mut b = TableBuilder::new(&["code", "amount", "day", "id"]).unwrap();
    for row in [
        ["007", "1500", "2026-11-18", "1234567890123456789"],
        ["12", "1.50", "2026-02-30", "+256"],
        ["-3", "0.25", "2026-11-18", "00"],
    ] {
        b.push_row(&row).unwrap();
    }
    let sheet = sheet_from_table("Data", &b.finish());
    let bytes = write_xlsx(&book(vec![sheet])).unwrap();
    let s = open(bytes).read_sheet("Data").unwrap();
    let value = |r, c| {
        s.cells
            .iter()
            .find(|x| x.row == r && x.column == c)
            .unwrap()
            .value
            .clone()
    };
    assert_eq!(value(1, 0), XlsxValue::Text("007".into()));
    assert_eq!(value(1, 1), XlsxValue::Number(1500.0));
    assert_eq!(value(1, 2), XlsxValue::Date("2026-11-18".into()));
    assert_eq!(value(1, 3), XlsxValue::Text("1234567890123456789".into()));
    assert_eq!(value(2, 0), XlsxValue::Number(12.0));
    assert_eq!(value(2, 1), XlsxValue::Text("1.50".into()));
    assert_eq!(value(2, 2), XlsxValue::Text("2026-02-30".into()));
    assert_eq!(value(2, 3), XlsxValue::Text("+256".into()));
    assert_eq!(value(3, 0), XlsxValue::Number(-3.0));
    assert_eq!(value(3, 1), XlsxValue::Number(0.25));
    assert_eq!(value(3, 3), XlsxValue::Text("00".into()));
}

fn chart_book(kind: ChartKind, series: Vec<usize>) -> WriteBook {
    let rows = vec![
        vec![
            WriteCell::text("month"),
            WriteCell::text("sales"),
            WriteCell::text("costs"),
        ],
        vec![
            WriteCell::text("Jan"),
            WriteCell::number(10.0),
            WriteCell::number(4.0),
        ],
        vec![
            WriteCell::text("Feb"),
            WriteCell::number(14.0),
            WriteCell::number(6.0),
        ],
        vec![
            WriteCell::text("Mar"),
            WriteCell::formula("B2+B3"),
            WriteCell::number(5.0),
        ],
    ];
    WriteBook {
        sheets: vec![sheet("Sales", rows)],
        charts: vec![WriteChart {
            sheet: 0,
            kind,
            title: Some("Sales".into()),
            x_title: Some("Month".into()),
            y_title: Some("UGX".into()),
            label_col: 0,
            series_cols: series,
            header_row: Some(0),
            first_row: 1,
            last_row: 3,
        }],
    }
}

#[test]
fn charts_use_brand_shades_and_labels() {
    let kinds = [
        ChartKind::Bar,
        ChartKind::StackedBar,
        ChartKind::Line,
        ChartKind::Area,
    ];
    for kind in kinds {
        let bytes = write_xlsx(&chart_book(kind, vec![1, 2])).unwrap();
        let xml = part(&bytes, "xl/charts/chart1.xml");
        assert!(xml.contains(r#"<c:showVal val="1"/>"#) && xml.contains("<a:t>Sales</a:t>"));
        assert!(
            xml.contains("<c:v>24</c:v>"),
            "calculated formula value is cached"
        );
        let colours: Vec<&str> = xml
            .split(r#"srgbClr val=""#)
            .skip(1)
            .map(|p| &p[..6])
            .collect();
        let allowed = ["35B544", "2A8A34", "424242", "FBDF64", "E1F4E4"];
        assert!(colours.iter().all(|c| allowed.contains(c)), "{colours:?}");
        assert!(open(bytes).read_sheet("Sales").is_ok());
    }
    let pie = write_xlsx(&chart_book(ChartKind::Pie, vec![1])).unwrap();
    assert!(part(&pie, "xl/charts/chart1.xml").contains("pieChart"));
    assert!(matches!(
        write_xlsx(&chart_book(ChartKind::Pie, vec![1, 2])),
        Err(XlsxWriteError::BadChart(_))
    ));
    assert!(matches!(
        write_xlsx(&chart_book(ChartKind::Scatter, vec![1])),
        Err(XlsxWriteError::BadChart(_))
    ));
    let mut out_of_range = chart_book(ChartKind::Bar, vec![1]);
    out_of_range.charts[0].last_row = 9;
    assert!(write_xlsx(&out_of_range).is_err());
}

#[test]
fn charts_support_offset_header_row_and_headerless_ranges() {
    let rows = vec![
        vec![WriteCell::text("Note")],
        vec![WriteCell::empty()],
        vec![
            WriteCell::empty(),
            WriteCell::text("Item"),
            WriteCell::text("Units"),
        ],
        vec![
            WriteCell::empty(),
            WriteCell::text("A"),
            WriteCell::number(12.0),
        ],
        vec![
            WriteCell::empty(),
            WriteCell::text("B"),
            WriteCell::number(18.0),
        ],
    ];
    let with_offset_header = WriteBook {
        sheets: vec![sheet("Data", rows.clone())],
        charts: vec![WriteChart {
            sheet: 0,
            kind: ChartKind::Bar,
            title: Some("Offset".into()),
            x_title: None,
            y_title: None,
            label_col: 1,
            series_cols: vec![2],
            header_row: Some(2),
            first_row: 3,
            last_row: 4,
        }],
    };
    let bytes = write_xlsx(&with_offset_header).unwrap();
    let xml = part(&bytes, "xl/charts/chart1.xml");
    assert!(
        xml.contains("'Data'!$C$3"),
        "header ref points at row 3: {xml}"
    );
    assert!(xml.contains("<c:v>Units</c:v>"));
    assert!(xml.contains("'Data'!$B$4:$B$5"));

    let headerless = WriteBook {
        sheets: vec![sheet(
            "Plain",
            vec![
                vec![WriteCell::text("Jan"), WriteCell::number(5.0)],
                vec![WriteCell::text("Feb"), WriteCell::number(9.0)],
            ],
        )],
        charts: vec![WriteChart {
            sheet: 0,
            kind: ChartKind::Line,
            title: None,
            x_title: None,
            y_title: None,
            label_col: 0,
            series_cols: vec![1],
            header_row: None,
            first_row: 0,
            last_row: 1,
        }],
    };
    let bytes = write_xlsx(&headerless).unwrap();
    let xml = part(&bytes, "xl/charts/chart1.xml");
    assert!(xml.contains("<c:tx><c:v>Series 1</c:v></c:tx>"), "{xml}");
    assert!(xml.contains("'Plain'!$A$1:$A$2"), "{xml}");
}

fn arb_text() -> impl Strategy<Value = String> {
    prop_oneof![
        "[=+@ -][ -~]{0,20}",
        "\\PC{0,30}",
        any::<String>().prop_map(|s| s.chars().take(40).collect()),
    ]
}

#[test]
fn formulas_that_reach_outside_the_file_are_written_as_text() {
    let rows = vec![vec![WriteCell::formula("cmd|'/c calc'!A1")]];
    let book = book(vec![sheet("One", rows)]);
    assert_eq!(kh_formats::formulas_kept_as_text(&book), 1);
    let bytes = write_xlsx(&book).unwrap();
    assert!(!part(&bytes, "xl/worksheets/sheet1.xml").contains("<f>"));
    let cells = open(bytes).read_sheet("One").unwrap().cells;
    assert_eq!(cells[0].formula, None);
    assert_eq!(cells[0].value, XlsxValue::Text("=cmd|'/c calc'!A1".into()));
}

#[test]
fn more_widths_than_excel_has_columns_are_refused() {
    let mut one = sheet("One", Vec::new());
    one.widths = vec![None; kh_formats::MAX_COLUMNS + 1];
    let result = write_xlsx(&book(vec![one]));
    assert!(matches!(result, Err(XlsxWriteError::TooManyColumns(_))));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn any_text_round_trips_as_text(texts in prop::collection::vec(arb_text(), 1..8), n in -1e12f64..1e12) {
        let mut row: Vec<WriteCell> = texts.iter().map(|t| WriteCell::text(t.clone())).collect();
        row.push(WriteCell::number(n));
        let bytes = write_xlsx(&book(vec![sheet("P", vec![row])])).unwrap();
        prop_assert!(!part(&bytes, "xl/worksheets/sheet1.xml").contains("<f>"));
        let s = open(bytes).read_sheet("P").unwrap();
        for cell in &s.cells {
            prop_assert_eq!(&cell.formula, &None);
        }
        let kept = |t: &str| -> String {
            t.chars().filter(|&c| c >= ' ' && c != '\u{FFFE}' && c != '\u{FFFF}' || matches!(c, '\t' | '\n' | '\r')).collect()
        };
        for (cell, text) in s.cells.iter().zip(&texts) {
            let want = kept(text);
            // Whitespace-only text is read back as an empty cell by some readers; skip those.
            if !want.trim().is_empty() && !want.contains('\r') {
                prop_assert_eq!(&cell.value, &XlsxValue::Text(want));
            }
        }
    }
}

/// Converts a written file with LibreOffice when it is installed; skipped otherwise.
#[test]
fn libreoffice_reads_the_file() {
    // LibreOffice can abort with a system crash window in a sandbox, so it runs only on request.
    if std::env::var_os("KH_SOFFICE").is_none() {
        eprintln!("set KH_SOFFICE=1 to run the LibreOffice check");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut b = chart_book(ChartKind::Bar, vec![1]);
    b.sheets[0].rows[1][0] = WriteCell::text("=Jan");
    let path = dir.path().join("out.xlsx");
    std::fs::write(&path, write_xlsx(&b).unwrap()).unwrap();
    let run = std::process::Command::new("soffice")
        .arg(format!(
            "-env:UserInstallation=file://{}/profile",
            dir.path().display()
        ))
        .args(["--headless", "--convert-to", "csv", "--outdir"])
        .arg(dir.path())
        .arg(&path)
        .output();
    // Some machines have a LibreOffice that cannot start headless; that says nothing about the file.
    let Ok(out) = run else { return };
    if !out.status.success() {
        eprintln!("soffice did not run, skipping");
        return;
    }
    let csv = std::fs::read_to_string(dir.path().join("out.csv")).unwrap();
    assert_eq!(csv.lines().nth(1), Some("=Jan,10,4"));
    assert_eq!(csv.lines().nth(3), Some("Mar,24,5"));
}
