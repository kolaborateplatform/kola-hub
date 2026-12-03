//! Renaming, deleting and moving sheets: formulas follow, or say honestly that they cannot.

use super::*;

fn linked() -> Workbook {
    let mut wb = book(&["Prices", "Totals", "Notes"]);
    put(&mut wb, 0, "A1", "10");
    put(&mut wb, 0, "A2", "5");
    put(&mut wb, 1, "A1", "=SUM(Prices!A1:A2)");
    put(&mut wb, 1, "A2", "=Prices!A1*2");
    put(&mut wb, 2, "A1", "=Totals!A1+1");
    wb
}

#[test]
fn rename_rewrites_references_and_undoes() {
    let mut wb = linked();
    wb.rename_sheet(0, "Price list").expect("renamed");
    assert_eq!(wb.sheet_name(0), Some("Price list"));
    assert_eq!(formula(&wb, 1, "A1"), "=SUM('Price list'!A1:A2)");
    assert_eq!(text(&wb, 1, "A1"), "15");
    assert_eq!(text(&wb, 2, "A1"), "16");
    assert!(wb.undo());
    assert_eq!(wb.sheet_name(0), Some("Prices"));
    assert_eq!(formula(&wb, 1, "A1"), "=SUM(Prices!A1:A2)");
    assert_eq!(text(&wb, 1, "A1"), "15");
    assert!(wb.redo());
    assert_eq!(formula(&wb, 1, "A2"), "='Price list'!A1*2");
    assert_eq!(text(&wb, 1, "A2"), "20");
}

#[test]
fn rename_refuses_a_taken_or_empty_name() {
    let mut wb = linked();
    assert_eq!(wb.rename_sheet(0, "totals"), Err(SheetsError::BadSheetName));
    assert_eq!(wb.rename_sheet(0, "  "), Err(SheetsError::BadSheetName));
    assert!(wb.rename_sheet(0, "PRICES").is_ok());
}

#[test]
fn delete_shows_broken_references_and_undo_restores() {
    let mut wb = linked();
    wb.delete_sheet(0).expect("deleted");
    assert_eq!(wb.sheet_count(), 2);
    assert_eq!(wb.sheet_name(0), Some("Totals"));
    assert_eq!(text(&wb, 0, "A1"), "#REF!");
    assert_eq!(formula(&wb, 0, "A1"), "=SUM(#REF!)");
    assert_eq!(text(&wb, 1, "A1"), "#REF!");
    assert!(wb.undo());
    assert_eq!(wb.sheet_count(), 3);
    assert_eq!(wb.sheet_name(0), Some("Prices"));
    assert_eq!(text(&wb, 0, "A1"), "10");
    assert_eq!(text(&wb, 1, "A1"), "15");
    assert_eq!(text(&wb, 2, "A1"), "16");
    assert!(wb.redo());
    assert_eq!(text(&wb, 0, "A1"), "#REF!");
}

#[test]
fn the_last_sheet_cannot_be_deleted() {
    let mut wb = book(&["Only"]);
    assert_eq!(wb.delete_sheet(0), Err(SheetsError::LastSheet));
}

#[test]
fn moving_a_sheet_keeps_formulas_reading_the_same_sheet() {
    let mut wb = linked();
    wb.move_sheet(0, 2).expect("moved");
    assert_eq!(wb.sheet_name(2), Some("Prices"));
    assert_eq!(text(&wb, 0, "A1"), "15");
    assert_eq!(text(&wb, 1, "A1"), "16");
    put(&mut wb, 2, "A1", "20");
    assert_eq!(text(&wb, 0, "A1"), "25");
    assert!(wb.undo());
    assert!(wb.undo());
    assert_eq!(wb.sheet_name(0), Some("Prices"));
    assert_eq!(text(&wb, 1, "A1"), "15");
}

#[test]
fn sheet_changes_replay_from_the_journal() {
    let mut a = linked();
    a.rename_sheet(0, "Cost's").expect("renamed");
    a.move_sheet(0, 1).expect("moved");
    a.delete_sheet(2).expect("deleted");
    let mut log = journal_header();
    for line in a.take_journal() {
        log.push('\n');
        log.push_str(&line);
    }
    let mut b = Workbook::new();
    assert!(b.replay_journal(&log).is_ok(), "{log}");
    assert_eq!(a.export(), b.export());
}
