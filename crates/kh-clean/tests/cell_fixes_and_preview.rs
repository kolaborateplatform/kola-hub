//! Typed cell fixes that follow their row, and duplicate marking that sees the whole table.
#![allow(missing_docs, clippy::unwrap_used)]

use kh_clean::*;
use kh_formats::{CsvLimits, read_csv};

fn table(text: &str) -> kh_core::Table {
    read_csv(text.as_bytes(), b',', &CsvLimits::default())
        .unwrap()
        .0
}

fn fix(row: usize, value: &str) -> Step {
    Step::SetCell {
        source_row: row,
        column: "price".into(),
        value: value.into(),
    }
}

#[test]
fn a_cell_fix_stays_with_its_row_when_rows_are_removed_before_it() {
    let t = table("market,price\nOwino,100\nOwino,100\nKisenyi,x\n");
    let mut steps = StepList::new();
    steps.push(Step::RemoveDuplicateRows);
    steps.push(fix(2, "250"));
    let out = replay(&t, &steps).unwrap();
    assert_eq!(out.table.row_count(), 2);
    assert_eq!(out.table.cell(1, 1), Some("250"));
    // Taking the first step out leaves the fix on the same source row.
    steps.remove(0);
    let out = replay(&t, &steps).unwrap();
    assert_eq!(out.table.cell(2, 1), Some("250"));
    assert_eq!(out.table.cell(1, 1), Some("100"));
}

#[test]
fn a_fix_for_a_removed_row_does_nothing_and_a_fix_settles_a_flag() {
    let t = table("market,price\nOwino,\nOwino,\nKisenyi,x\n");
    let mut steps = StepList::new();
    steps.push(Step::TextToNumbers {
        column: "price".into(),
    });
    steps.push(Step::RemoveDuplicateRows);
    steps.push(fix(1, "7"));
    steps.push(fix(2, "900"));
    let out = replay(&t, &steps).unwrap();
    assert_eq!(out.table.row_count(), 2);
    assert_eq!(out.table.cell(0, 1), Some(""));
    assert_eq!(out.table.cell(1, 1), Some("900"));
    assert_eq!(out.needs_person.len(), 1);
    assert_eq!(out.needs_person[0].source_row, 0);
}

#[test]
fn a_fix_for_a_missing_column_fails_in_plain_words() {
    let t = table("market\nOwino\n");
    let mut steps = StepList::new();
    steps.push(fix(0, "1"));
    assert!(matches!(
        replay(&t, &steps),
        Err(ReplayError::MissingColumns(_))
    ));
}

#[test]
fn preview_marks_a_duplicate_whose_twin_is_outside_the_window() {
    let t = table("a,b\n1,2\n3,4\n5,6\n1,2\n7,8\n");
    let p = preview(&t, &StepList::new(), &Step::RemoveDuplicateRows, 3, 2).unwrap();
    assert_eq!(p.rows.len(), 2);
    assert_eq!(p.rows[0].source_row, 3);
    assert!(p.rows[0].removed);
    assert!(!p.rows[1].removed);
}

#[test]
fn preview_after_a_duplicate_step_returns_only_the_window() {
    let t = table("a\n1\n1\n2\n3\n3\n");
    let mut before = StepList::new();
    before.push(Step::RemoveDuplicateRows);
    let p = preview(&t, &before, &Step::TrimSpaces { columns: None }, 2, 3).unwrap();
    let rows: Vec<usize> = p.rows.iter().map(|r| r.source_row).collect();
    assert_eq!(rows, [2, 3]);
}

#[test]
fn preview_of_a_cell_fix_shows_the_change() {
    let t = table("market,price\nOwino,x\n");
    let p = preview(&t, &StepList::new(), &fix(0, "5"), 0, 10).unwrap();
    assert!(p.rows[0].cells[1].changed);
    assert_eq!(p.rows[0].cells[1].new, "5");
}
