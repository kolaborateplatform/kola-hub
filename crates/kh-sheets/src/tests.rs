//! Tests with invented workbooks and known answers.

use kh_core::TableBuilder;
use kh_formats::{XlsxCell, XlsxSheet, XlsxValue};

use crate::refs::{Axis, Shape, adjust_formula, shift_formula};
use crate::*;

mod charts;
mod find_sort;
mod props;
mod sheet_ops;

pub(crate) fn book(names: &[&str]) -> Workbook {
    let mut wb = Workbook::new();
    for n in names {
        assert!(wb.add_sheet(n).is_ok());
    }
    wb
}

pub(crate) fn put(wb: &mut Workbook, sheet: usize, at: &str, input: &str) {
    let (col, row) = kh_calc::parse_cell_ref(at).expect("a cell name");
    wb.set_cell(sheet, col, row, input).expect("edit works");
}

fn text(wb: &Workbook, sheet: usize, at: &str) -> String {
    let (col, row) = kh_calc::parse_cell_ref(at).expect("a cell name");
    wb.cell(sheet, col, row).text
}

fn formula(wb: &Workbook, sheet: usize, at: &str) -> String {
    let (col, row) = kh_calc::parse_cell_ref(at).expect("a cell name");
    wb.cell(sheet, col, row).formula.unwrap_or_default()
}

fn rng(a: &str) -> Range {
    let (a, b) = a.split_once(':').expect("a range");
    let (c0, r0) = kh_calc::parse_cell_ref(a).expect("cell");
    let (c1, r1) = kh_calc::parse_cell_ref(b).expect("cell");
    Range {
        col0: c0,
        row0: r0,
        col1: c1,
        row1: r1,
    }
}

#[test]
fn formulas_calculate_and_follow_edits() {
    let mut wb = book(&["Sales"]);
    put(&mut wb, 0, "A1", "10");
    put(&mut wb, 0, "A2", "32");
    put(&mut wb, 0, "A3", "=SUM(A1:A2)");
    put(&mut wb, 0, "B3", "=A3*2");
    assert_eq!(text(&wb, 0, "A3"), "42");
    assert_eq!(text(&wb, 0, "B3"), "84");
    put(&mut wb, 0, "A1", "8");
    assert_eq!(text(&wb, 0, "B3"), "80");
}

#[test]
fn formulas_read_other_sheets() {
    let mut wb = book(&["Prices", "Price list"]);
    put(&mut wb, 1, "A1", "7");
    put(&mut wb, 0, "A1", "=Prices!B1+'Price list'!A1");
    put(&mut wb, 0, "B1", "3");
    assert_eq!(text(&wb, 0, "A1"), "10");
    put(&mut wb, 1, "A1", "20");
    assert_eq!(text(&wb, 0, "A1"), "23");
}

#[test]
fn a_circle_shows_as_circular_and_clears_when_broken() {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "A1", "=B1+1");
    put(&mut wb, 0, "B1", "=A1+1");
    assert_eq!(text(&wb, 0, "A1"), "#CIRC!");
    put(&mut wb, 0, "B1", "5");
    assert_eq!(text(&wb, 0, "A1"), "6");
}

#[test]
fn fill_down_moves_relative_references_only() {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "A1", "1");
    put(&mut wb, 0, "A2", "2");
    put(&mut wb, 0, "A3", "3");
    put(&mut wb, 0, "D1", "10");
    put(&mut wb, 0, "B1", "=A1*$D$1+D1");
    wb.fill_down(0, rng("B1:B3")).expect("fill");
    assert_eq!(formula(&wb, 0, "B3"), "=A3*$D$1+D3");
    assert_eq!(text(&wb, 0, "B1"), "20");
    assert_eq!(text(&wb, 0, "B2"), "20");
    assert_eq!(text(&wb, 0, "B3"), "30");
}

#[test]
fn fill_right_moves_columns() {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "A1", "1");
    put(&mut wb, 0, "B1", "2");
    put(&mut wb, 0, "C1", "3");
    put(&mut wb, 0, "A2", "=A1*10");
    wb.fill_right(0, rng("A2:C2")).expect("fill");
    assert_eq!(formula(&wb, 0, "C2"), "=C1*10");
    assert_eq!(text(&wb, 0, "C2"), "30");
}

#[test]
fn pasted_copies_move_references_and_outside_text_is_typed() {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "A1", "4");
    put(&mut wb, 0, "B1", "=A1+1");
    let block = wb.copy(0, rng("B1:B1")).expect("copy");
    wb.paste(0, 1, 4, block).expect("paste");
    assert_eq!(formula(&wb, 0, "B5"), "=A5+1");
    let rows = vec![vec![
        "12".to_string(),
        "=A1+B1".to_string(),
        "007x".to_string(),
    ]];
    wb.paste_text(0, 3, 9, &rows).expect("paste text");
    assert_eq!(text(&wb, 0, "D10"), "12");
    assert_eq!(text(&wb, 0, "E10"), "9");
    assert_eq!(text(&wb, 0, "F10"), "007x");
}

#[test]
fn deleting_a_row_rewrites_references_on_every_sheet() {
    let mut wb = book(&["A", "B"]);
    for (i, v) in ["1", "2", "3", "4"].iter().enumerate() {
        put(&mut wb, 0, &format!("A{}", i + 1), v);
    }
    put(&mut wb, 0, "C1", "=SUM(A1:A4)");
    put(&mut wb, 0, "D1", "=A2");
    put(&mut wb, 0, "D3", "=A4");
    put(&mut wb, 1, "A1", "=A!C1+A!A3");
    wb.delete_rows(0, 1, 1).expect("delete"); // row 2 goes
    assert_eq!(formula(&wb, 0, "C1"), "=SUM(A1:A3)");
    assert_eq!(text(&wb, 0, "C1"), "8");
    assert_eq!(text(&wb, 0, "D1"), "#REF!");
    assert_eq!(formula(&wb, 0, "D1"), "=#REF!");
    assert_eq!(formula(&wb, 0, "D2"), "=A3");
    assert_eq!(formula(&wb, 1, "A1"), "=A!C1+A!A2");
    assert_eq!(text(&wb, 1, "A1"), "11");
}

#[test]
fn inserting_rows_and_columns_moves_cells_and_references() {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "A1", "5");
    put(&mut wb, 0, "A2", "6");
    put(&mut wb, 0, "B1", "=SUM(A1:A2)");
    wb.insert_rows(0, 1, 2).expect("insert");
    assert_eq!(formula(&wb, 0, "B1"), "=SUM(A1:A4)");
    assert_eq!(text(&wb, 0, "A4"), "6");
    wb.insert_columns(0, 0, 1).expect("insert");
    assert_eq!(formula(&wb, 0, "C1"), "=SUM(B1:B4)");
    assert_eq!(text(&wb, 0, "C1"), "11");
}

#[test]
fn deleting_part_of_a_range_shrinks_it() {
    let mut wb = book(&["S"]);
    for r in 1..=5 {
        put(&mut wb, 0, &format!("A{r}"), &r.to_string());
    }
    put(&mut wb, 0, "B1", "=SUM(A2:A4)");
    wb.delete_rows(0, 2, 2).expect("delete"); // rows 3 and 4
    assert_eq!(formula(&wb, 0, "B1"), "=SUM(A2:A2)");
    assert_eq!(text(&wb, 0, "B1"), "2");
}

#[test]
fn undo_and_redo_restore_cells_and_structure() {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "A1", "1");
    put(&mut wb, 0, "A2", "=A1+1");
    let start = wb.export();
    wb.delete_rows(0, 0, 1).expect("delete");
    assert_eq!(text(&wb, 0, "A1"), "#REF!");
    assert!(wb.undo());
    assert_eq!(wb.export(), start);
    assert_eq!(text(&wb, 0, "A2"), "2");
    assert!(wb.redo());
    assert_eq!(text(&wb, 0, "A1"), "#REF!");
    assert!(wb.undo());
    put(&mut wb, 0, "A1", "10");
    assert!(!wb.can_redo());
    assert_eq!(text(&wb, 0, "A2"), "11");
    assert!(wb.undo());
    assert_eq!(text(&wb, 0, "A2"), "2");
}

fn saved_sheet() -> Vec<(String, XlsxSheet)> {
    let cell = |row, column, value, formula: Option<&str>| XlsxCell {
        row,
        column,
        value,
        formula: formula.map(str::to_string),
        format: Default::default(),
        date_serial: None,
    };
    vec![(
        "Stock".to_string(),
        XlsxSheet {
            cells: vec![
                cell(0, 0, XlsxValue::Number(4.0), None),
                cell(1, 0, XlsxValue::Number(9.0), Some("A1*2+1")),
                cell(2, 0, XlsxValue::Number(777.0), Some("OFFSET(A1:A2,0,0)")),
                cell(3, 0, XlsxValue::Empty, Some("TODAY()")),
                cell(4, 0, XlsxValue::Number(778.0), Some("A3+1")),
            ],
            ..Default::default()
        },
    )]
}

#[test]
fn a_formula_it_cannot_calculate_shows_the_saved_value_and_is_written_back_unchanged() {
    let wb = Workbook::from_xlsx_sheets(saved_sheet()).expect("opens");
    assert_eq!(text(&wb, 0, "A2"), "9");
    assert!(!wb.cell(0, 0, 1).saved);
    let c = wb.cell(0, 0, 2);
    assert_eq!((c.text.as_str(), c.saved), ("777", true));
    // No saved value and no way to calculate: an error, never a made up number.
    assert_eq!(text(&wb, 0, "A4"), "#NAME?");
    assert_eq!(text(&wb, 0, "A5"), "778");
    let out = &wb.export()[0];
    let f = |row: u32| {
        out.cells
            .iter()
            .find(|c| c.row == row)
            .and_then(|c| c.formula.clone())
    };
    assert_eq!(f(2).as_deref(), Some("OFFSET(A1:A2,0,0)"));
    assert_eq!(f(3).as_deref(), Some("TODAY()"));
}

#[test]
fn unsupported_formulas_follow_row_changes_but_keep_their_saved_value() {
    let mut wb = Workbook::from_xlsx_sheets(saved_sheet()).expect("opens");
    wb.insert_rows(0, 0, 1).expect("insert");
    assert_eq!(formula(&wb, 0, "A4"), "=OFFSET(A2:A3,0,0)");
    assert_eq!(text(&wb, 0, "A4"), "777");
    assert!(wb.cell(0, 0, 3).saved);
}

#[test]
fn text_starting_with_an_equals_sign_from_a_table_stays_text() {
    let mut b = TableBuilder::new(&["name", "code"]).expect("header");
    b.push_row(&["=1+1", "007"]).expect("row");
    b.push_row(&["12", "1250000"]).expect("row");
    let wb = Workbook::from_table("Imported", &b.finish()).expect("opens");
    assert_eq!(text(&wb, 0, "A2"), "=1+1");
    assert!(wb.cell(0, 0, 1).formula.is_none());
    assert_eq!(text(&wb, 0, "B2"), "007");
    assert_eq!(wb.cell(0, 0, 2).kind, ValueKind::Number);
}

#[test]
fn shillings_show_with_the_currency_code() {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "A1", "1234567.4");
    put(&mut wb, 0, "A2", "-50");
    let fmt = NumberFormat::Currency {
        code: "ugx".into(),
        decimals: 0,
    };
    wb.set_format(0, rng("A1:A2"), fmt).expect("format");
    assert_eq!(text(&wb, 0, "A1"), "UGX 1,234,567");
    assert_eq!(text(&wb, 0, "A2"), "-UGX 50");
    let bad = NumberFormat::Currency {
        code: "U G".into(),
        decimals: 0,
    };
    assert_eq!(
        wb.set_format(0, rng("A1:A1"), bad),
        Err(SheetsError::BadFormat)
    );
    wb.set_format(0, rng("B1:B1"), NumberFormat::Percent { decimals: 1 })
        .expect("format");
    put(&mut wb, 0, "B1", "0.125");
    assert_eq!(text(&wb, 0, "B1"), "12.5%");
}

#[test]
fn windows_widths_and_frozen_rows() {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "B2", "x");
    wb.set_column_width(0, 1, 30.0).expect("width");
    wb.set_frozen_rows(0, 1).expect("freeze");
    let w = wb.window(0, 0, 0, 3, 3).expect("window");
    assert_eq!(w.rows[1][1].text, "x");
    assert_eq!(
        w.widths,
        vec![DEFAULT_COLUMN_WIDTH, 30.0, DEFAULT_COLUMN_WIDTH]
    );
    assert_eq!((w.frozen_rows, w.columns, w.total_rows), (1, 2, 2));
    assert!(wb.undo());
    assert_eq!(wb.window(0, 0, 0, 1, 1).expect("w").frozen_rows, 0);
    assert!(wb.undo());
    assert_eq!(
        wb.window(0, 0, 0, 1, 2).expect("w").widths[1],
        DEFAULT_COLUMN_WIDTH
    );
}

#[test]
fn too_many_cells_is_refused_in_plain_words_and_changes_nothing() {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "A1", "keep");
    let rows = vec![vec!["1".to_string(); 1000]; 999];
    wb.paste_text(0, 0, 1, &rows).expect("fits");
    assert_eq!(wb.filled_cells(), 999_001);
    let more = vec![vec!["1".to_string(); 1000]; 2];
    let err = wb.paste_text(0, 0, 1000, &more).expect_err("too big");
    assert_eq!(err, SheetsError::TooManyCells);
    assert!(err.to_string().contains("Clean"));
    assert_eq!(wb.filled_cells(), 999_001);
    put(&mut wb, 0, "Z2000", "one more fits");
    assert_eq!(wb.filled_cells(), 999_002);
}

#[test]
fn the_journal_replays_to_the_same_workbook() {
    let mut a = book(&["S", "T"]);
    put(&mut a, 0, "A1", "3");
    put(&mut a, 0, "A2", "=A1*2");
    a.fill_down(0, rng("A2:A5")).expect("fill");
    a.insert_rows(0, 0, 1).expect("insert");
    a.set_format(0, rng("A3:A3"), NumberFormat::Date)
        .expect("format");
    put(&mut a, 1, "A1", "=S!A3");
    assert!(a.undo());
    assert!(a.redo());
    let mut log = journal_header();
    for line in a.take_journal() {
        log.push('\n');
        log.push_str(&line);
    }
    let mut b = Workbook::new();
    assert_eq!(b.replay_journal(&log), Ok(10));
    assert_eq!(a.export(), b.export());
    assert!(a.take_journal().is_empty());
}

#[test]
fn a_torn_last_line_is_ignored_and_a_newer_log_is_refused() {
    let mut a = book(&["S"]);
    put(&mut a, 0, "A1", "1");
    put(&mut a, 0, "A2", "2");
    let lines = a.take_journal();
    let mut log = journal_header();
    for l in &lines {
        log.push('\n');
        log.push_str(l);
    }
    log.push_str("\n{\"op\":\"setCell\",\"sheet\":0,\"co");
    let mut b = Workbook::new();
    assert_eq!(b.replay_journal(&log), Ok(3));
    assert_eq!(text(&b, 0, "A2"), "2");

    let damaged = format!("{}\nnot json\n{}", journal_header(), lines[1]);
    assert_eq!(
        Workbook::new().replay_journal(&damaged),
        Err(SheetsError::JournalDamaged(2))
    );
    let newer = "{\"journal\":\"kh-sheets\",\"version\":99}";
    assert_eq!(
        Workbook::new().replay_journal(newer),
        Err(SheetsError::JournalVersion(99))
    );
}

#[test]
fn reference_text_is_rewritten_without_touching_strings_or_names() {
    assert_eq!(shift_formula("A1+$B$2+C$3+$D4", 1, 1), "B2+$B$2+D$3+$D5");
    assert_eq!(
        shift_formula("SUM(A1:B2)&\"A1\"", 0, 2),
        "SUM(A3:B4)&\"A1\""
    );
    assert_eq!(
        shift_formula("LOG10(A1)+ATAN2(B2,1)", 0, 1),
        "LOG10(A2)+ATAN2(B3,1)"
    );
    assert_eq!(
        shift_formula("SUM(A:A)+Data!$B2", 2, 3),
        "SUM(C:C)+Data!$B5"
    );
    assert_eq!(shift_formula("'Price list'!B2", 1, 0), "'Price list'!C2");
    assert_eq!(shift_formula("A1", -1, 0), "#REF!");
    assert_eq!(shift_formula("1E5+A1", 0, 1), "1E5+A2");
}

#[test]
fn deleting_cells_under_a_reference_follows_the_spreadsheet_rules() {
    let names = ["s".to_string()];
    let resolve = |n: &str| names.iter().position(|x| x == n);
    let del = |f: &str, axis, at, count| {
        let shape = Shape {
            axis,
            at,
            count,
            insert: false,
        };
        adjust_formula(f, 0, 0, &shape, &resolve)
    };
    assert_eq!(del("A5", Axis::Row, 1, 2), "A3");
    assert_eq!(del("A2", Axis::Row, 1, 1), "#REF!");
    assert_eq!(del("A2:A6", Axis::Row, 0, 3), "A1:A3");
    assert_eq!(del("A2:A3", Axis::Row, 1, 2), "#REF!");
    assert_eq!(del("B1:D1", Axis::Column, 2, 5), "B1:B1");
    assert_eq!(del("A:C", Axis::Row, 0, 1), "A:C");
    assert_eq!(del("A:C", Axis::Column, 0, 1), "A:B");
}

#[test]
fn speed_of_one_hundred_thousand_formulas() {
    let rows: u32 = 50_000;
    let mut cells = Vec::new();
    for r in 0..rows {
        let n = XlsxValue::Number(f64::from(r));
        let at = |column, formula: Option<String>| XlsxCell {
            row: r,
            column,
            value: n.clone(),
            formula,
            format: Default::default(),
            date_serial: None,
        };
        cells.push(at(0, None));
        cells.push(at(1, Some(format!("A{}*2", r + 1))));
        cells.push(at(2, Some(format!("B{}+A{}", r + 1, r + 1))));
    }
    cells.push(XlsxCell {
        row: 0,
        column: 3,
        value: XlsxValue::Empty,
        formula: Some(format!("SUM(C1:C{rows})")),
        format: Default::default(),
        date_serial: None,
    });
    let sheets = vec![(
        "S".to_string(),
        XlsxSheet {
            cells,
            ..Default::default()
        },
    )];
    let mut wb = Workbook::from_xlsx_sheets(sheets).expect("opens");
    let start = std::time::Instant::now();
    wb.recalc_all();
    let full = start.elapsed();
    let start = std::time::Instant::now();
    put(&mut wb, 0, "A1", "100");
    let one = start.elapsed();
    let expected: f64 = (1..rows).map(|r| f64::from(r) * 3.0).sum::<f64>() + 300.0;
    assert_eq!(wb.cell(0, 3, 0).text, kh_calc::format_number(expected));
    eprintln!("recalculate 100,001 formulas: {full:?}; one edit: {one:?}");
    if !cfg!(debug_assertions) {
        assert!(full.as_millis() < 1000, "full recalculation took {full:?}");
        assert!(one.as_millis() < 100, "one edit took {one:?}");
    }
}

#[test]
fn adding_a_sheet_can_be_undone_and_redone() {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "A1", "1");
    wb.add_sheet("T").expect("added");
    assert_eq!(wb.sheet_count(), 2);
    assert!(wb.undo());
    assert_eq!(wb.sheet_count(), 1);
    assert_eq!(text(&wb, 0, "A1"), "1");
    assert!(wb.redo());
    assert_eq!(wb.sheet_name(1), Some("T"));
    put(&mut wb, 1, "A1", "=S!A1+1");
    assert_eq!(text(&wb, 1, "A1"), "2");
}

#[test]
fn undo_and_redo_are_in_the_journal_so_a_replay_matches() {
    let mut a = book(&["S"]);
    put(&mut a, 0, "A1", "5");
    put(&mut a, 0, "A2", "=A1+1");
    a.add_sheet("T").expect("added");
    assert!(a.undo());
    assert!(a.undo());
    assert!(a.redo());
    put(&mut a, 0, "A3", "9");
    let mut log = vec![journal_header()];
    log.extend(a.take_journal());
    let mut b = Workbook::new();
    b.replay_journal(&log.join("\n")).expect("replays");
    assert_eq!(b.export(), a.export());
    assert_eq!(b.sheet_count(), a.sheet_count());
}

#[test]
fn a_paste_bigger_than_the_cell_limit_is_refused_before_anything_is_built() {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "A1", "keep");
    let mut rows = vec![vec![String::new()]; 2_000];
    rows[0] = vec!["x".to_string(); 1_000];
    let err = wb.paste_text(0, 0, 0, &rows).expect_err("too big");
    assert_eq!(err, SheetsError::TooManyCells);
    assert_eq!(text(&wb, 0, "A1"), "keep");
}

#[test]
fn undo_keeps_a_bounded_number_of_cells_and_always_the_newest_edit() {
    let mut wb = book(&["S"]);
    let rows = vec![vec!["1".to_string(); 400]; 500];
    for block in 0..3 {
        wb.paste_text(0, block * 400, 0, &rows).expect("fits");
    }
    assert!(wb.history_cells() <= 500_000);
    assert!(wb.undo());
    assert!(wb.undo());
    assert!(!wb.undo());
    assert_eq!(wb.filled_cells(), 200_000);
}

#[test]
fn opened_columns_fit_their_text_but_keep_saved_widths() {
    use kh_formats::{XlsxCell, XlsxFormat, XlsxSheet, XlsxValue};
    let mut table = kh_core::TableBuilder::new(&["when", "n"]).expect("table");
    table.push_row(&["2026-11-18 14:30:00", "1"]).expect("row");
    let wb = Workbook::from_table("S", &table.finish()).expect("book");
    let w = wb.window(0, 0, 0, 2, 2).expect("window");
    assert_eq!(w.widths, vec![21.0, DEFAULT_COLUMN_WIDTH]);

    let cell = |column, value| XlsxCell {
        row: 0,
        column,
        value,
        format: XlsxFormat::General,
        formula: None,
        date_serial: None,
    };
    let long = || XlsxValue::Text("a fairly long piece of text".to_owned());
    let sheet = XlsxSheet {
        cells: vec![cell(0, long()), cell(1, long())],
        column_widths: vec![(1, 9.0)],
        ..XlsxSheet::default()
    };
    let wb = Workbook::from_xlsx_sheets(vec![("S".to_owned(), sheet)]).expect("book");
    let w = wb.window(0, 0, 0, 1, 2).expect("window");
    assert_eq!(w.widths, vec![29.0, 9.0]);
}
