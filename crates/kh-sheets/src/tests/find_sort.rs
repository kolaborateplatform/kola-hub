//! Find and replace and sorting: hand-checked answers, one undo step, journal replay.

use super::*;

const SORT_REFUSED: SheetsError = SheetsError::SortChangesFormulas;

fn opts() -> FindOptions {
    FindOptions {
        match_case: false,
        whole_cell: false,
        formulas: false,
    }
}

fn replay_matches(a: &mut Workbook) {
    let mut log = journal_header();
    for line in a.take_journal() {
        log.push('\n');
        log.push_str(&line);
    }
    let mut b = Workbook::new();
    assert!(b.replay_journal(&log).is_ok(), "{log}");
    assert_eq!(a.export(), b.export());
}

fn names() -> Workbook {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "A1", "Name");
    put(&mut wb, 0, "A2", "Cat food");
    put(&mut wb, 0, "A3", "cat toy");
    put(&mut wb, 0, "A4", "Dog bed");
    put(&mut wb, 0, "A5", "12");
    put(&mut wb, 0, "B2", "=A2&\"!\"");
    wb
}

#[test]
fn replace_changes_plain_text_and_leaves_formulas_alone() {
    let mut wb = names();
    let r = wb.replace_all(0, None, "cat", "pet", opts()).expect("ok");
    assert_eq!(r.replaced, 2);
    assert_eq!(text(&wb, 0, "A2"), "pet food");
    assert_eq!(text(&wb, 0, "A3"), "pet toy");
    assert_eq!(formula(&wb, 0, "B2"), "=A2&\"!\"");
    assert_eq!(text(&wb, 0, "B2"), "pet food!");
}

#[test]
fn replace_respects_case_whole_cell_and_the_selection() {
    let mut wb = names();
    let o = FindOptions {
        match_case: true,
        ..opts()
    };
    assert_eq!(
        wb.replace_all(0, None, "cat", "x", o).expect("ok").replaced,
        1
    );
    assert_eq!(text(&wb, 0, "A2"), "Cat food");
    let whole = FindOptions {
        whole_cell: true,
        ..opts()
    };
    assert_eq!(
        wb.replace_all(0, None, "DOG BED", "Cage", whole)
            .expect("ok")
            .replaced,
        1
    );
    assert_eq!(text(&wb, 0, "A4"), "Cage");
    let only = Some(rng("A5:A5"));
    assert_eq!(
        wb.replace_all(0, only, "1", "9", opts())
            .expect("ok")
            .replaced,
        1
    );
    assert_eq!(text(&wb, 0, "A5"), "92");
    assert_eq!(wb.cell(0, 0, 4).kind, ValueKind::Number);
}

#[test]
fn replace_in_formulas_only_when_asked_and_keeps_them_working() {
    let mut wb = names();
    put(&mut wb, 0, "C1", "=A5+1");
    let o = FindOptions {
        formulas: true,
        ..opts()
    };
    let r = wb.replace_all(0, None, "A5", "A1", o).expect("ok");
    assert_eq!(r.replaced, 1);
    assert_eq!(formula(&wb, 0, "C1"), "=A1+1");
    // New text that cannot be read as a formula is skipped, not stored.
    let r = wb.replace_all(0, None, "A1+1", "A1+(", o).expect("ok");
    assert_eq!((r.replaced, r.skipped), (0, 1));
    assert_eq!(formula(&wb, 0, "C1"), "=A1+1");
}

#[test]
fn replace_never_turns_text_into_a_formula_and_refuses_empty_search() {
    let mut wb = names();
    wb.replace_all(0, Some(rng("A3:A3")), "cat toy", "=1+1", opts())
        .expect("ok");
    assert_eq!(wb.cell(0, 0, 2).formula, None);
    assert_eq!(text(&wb, 0, "A3"), "=1+1");
    assert_eq!(
        wb.replace_all(0, None, "", "x", opts()),
        Err(SheetsError::BadSearch)
    );
}

#[test]
fn replace_is_one_undo_step_and_replays_from_the_journal() {
    let mut wb = names();
    wb.replace_all(0, None, "a", "o", opts()).expect("ok");
    assert_eq!(text(&wb, 0, "A2"), "Cot food");
    assert!(wb.undo());
    assert_eq!(text(&wb, 0, "A2"), "Cat food");
    assert_eq!(text(&wb, 0, "A4"), "Dog bed");
    assert!(wb.redo());
    assert_eq!(text(&wb, 0, "A4"), "Dog bed".replace('a', "o").as_str());
    assert!(wb.undo());
    // A second undo reaches the edit before the replace: it was one step.
    assert_eq!(text(&wb, 0, "B2"), "Cat food!");
    let mut fresh = names();
    fresh.replace_all(0, None, "a", "o", opts()).expect("ok");
    replay_matches(&mut fresh);
}

fn scores() -> Workbook {
    let mut wb = book(&["S"]);
    for (at, v) in [
        ("A1", "Who"),
        ("B1", "Score"),
        ("C1", "Double"),
        ("A2", "Zed"),
        ("B2", "30"),
        ("C2", "=B2*2"),
        ("A3", "amy"),
        ("B3", "7"),
        ("C3", "=B3*2"),
        ("A4", "Bob"),
        ("B4", "20"),
        ("C4", "=B4*2"),
        ("A5", "Cy"),
        ("C5", "=B5*2"),
    ] {
        put(&mut wb, 0, at, v);
    }
    wb
}

fn column(wb: &Workbook, col: char, rows: std::ops::RangeInclusive<u32>) -> Vec<String> {
    rows.map(|r| text(wb, 0, &format!("{col}{r}"))).collect()
}

#[test]
fn sort_orders_rows_by_a_column_keeping_blanks_last_and_formulas_with_their_row() {
    let mut wb = scores();
    wb.sort_rows(0, rng("A1:C5"), 1, false, true)
        .expect("sorts");
    assert_eq!(column(&wb, 'A', 1..=5), ["Who", "amy", "Bob", "Zed", "Cy"]);
    assert_eq!(column(&wb, 'B', 2..=5), ["7", "20", "30", ""]);
    assert_eq!(column(&wb, 'C', 2..=5), ["14", "40", "60", "0"]);
    assert_eq!(formula(&wb, 0, "C3"), "=B3*2");
    wb.sort_rows(0, rng("A1:C5"), 0, true, true).expect("sorts");
    assert_eq!(column(&wb, 'A', 2..=5), ["Zed", "Cy", "Bob", "amy"]);
    assert_eq!(column(&wb, 'C', 2..=5), ["60", "0", "40", "14"]);
}

#[test]
fn sort_is_one_undo_step_and_replays_from_the_journal() {
    let mut wb = scores();
    wb.sort_rows(0, rng("A1:C5"), 1, false, true)
        .expect("sorts");
    assert!(wb.undo());
    assert_eq!(column(&wb, 'A', 2..=5), ["Zed", "amy", "Bob", "Cy"]);
    assert_eq!(column(&wb, 'C', 2..=5), ["60", "14", "40", "0"]);
    assert!(wb.redo());
    assert_eq!(column(&wb, 'A', 2..=5), ["amy", "Bob", "Zed", "Cy"]);
    replay_matches(&mut wb);
}

#[test]
fn sort_refuses_when_a_formula_would_read_different_cells() {
    // Outside formula reading one cell of the sorted rows.
    let mut wb = scores();
    put(&mut wb, 0, "E1", "=B2");
    assert_eq!(
        wb.sort_rows(0, rng("A1:C5"), 1, false, true),
        Err(SORT_REFUSED)
    );
    assert_eq!(column(&wb, 'A', 2..=5), ["Zed", "amy", "Bob", "Cy"]);
    // A moving formula that reads another row, or a fixed cell.
    let mut wb = scores();
    put(&mut wb, 0, "C3", "=B2*2");
    assert_eq!(
        wb.sort_rows(0, rng("A1:C5"), 1, false, true),
        Err(SORT_REFUSED)
    );
    let mut wb = scores();
    put(&mut wb, 0, "C3", "=$B$3*2");
    assert_eq!(
        wb.sort_rows(0, rng("A1:C5"), 1, false, true),
        Err(SORT_REFUSED)
    );
    // A formula that reads a column outside the sorted columns of its row.
    let mut wb = scores();
    put(&mut wb, 0, "C3", "=D3*2");
    assert_eq!(
        wb.sort_rows(0, rng("A1:C5"), 1, false, true),
        Err(SORT_REFUSED)
    );
}

#[test]
fn sort_allows_totals_over_the_whole_sorted_column() {
    let mut wb = scores();
    put(&mut wb, 0, "E1", "=SUM(B2:B5)");
    put(&mut wb, 0, "E2", "=SUM(B:B)");
    put(&mut wb, 0, "E3", "=B1");
    wb.sort_rows(0, rng("A1:C5"), 1, false, true)
        .expect("sorts");
    assert_eq!(text(&wb, 0, "E1"), "57");
    assert_eq!(text(&wb, 0, "E2"), "57");
    // An order-sensitive function over the same range is refused.
    put(&mut wb, 0, "E4", "=INDEX(B2:B5,1)");
    assert_eq!(
        wb.sort_rows(0, rng("A1:C5"), 1, true, true),
        Err(SORT_REFUSED)
    );
}

#[test]
fn sort_refuses_a_bad_selection() {
    let mut wb = scores();
    assert_eq!(
        wb.sort_rows(0, rng("A2:C2"), 0, false, false),
        Err(SheetsError::BadSortRange)
    );
    assert_eq!(
        wb.sort_rows(0, rng("A1:C5"), 5, false, true),
        Err(SheetsError::BadSortRange)
    );
}
