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

fn teams() -> Workbook {
    let mut wb = book(&["S"]);
    for (i, (team, pts)) in [
        ("Team", "Points"),
        ("B", "5"),
        ("A", "9"),
        ("B", "8"),
        ("A", "9"),
        ("A", "2"),
    ]
    .iter()
    .enumerate()
    {
        put(&mut wb, 0, &format!("A{}", i + 1), team);
        put(&mut wb, 0, &format!("B{}", i + 1), pts);
        put(&mut wb, 0, &format!("C{}", i + 1), &format!("r{}", i + 1));
    }
    wb
}

#[test]
fn sort_by_several_columns_breaks_ties_and_keeps_equal_rows_in_order() {
    let mut wb = teams();
    let keys = [
        SortKey {
            col: 0,
            descending: false,
        },
        SortKey {
            col: 1,
            descending: true,
        },
    ];
    wb.sort_rows_by(0, rng("A1:C6"), &keys, true)
        .expect("sorts");
    assert_eq!(column(&wb, 'A', 2..=6), ["A", "A", "A", "B", "B"]);
    assert_eq!(column(&wb, 'B', 2..=6), ["9", "9", "2", "8", "5"]);
    // The two rows that tie on both columns keep the order they had.
    assert_eq!(column(&wb, 'C', 2..=6), ["r3", "r5", "r6", "r4", "r2"]);
    assert!(wb.undo());
    assert_eq!(column(&wb, 'C', 2..=6), ["r2", "r3", "r4", "r5", "r6"]);
    assert!(wb.redo());
    replay_matches(&mut wb);
}

#[test]
fn sort_by_several_columns_refuses_bad_keys() {
    let mut wb = teams();
    let key = |col| SortKey {
        col,
        descending: false,
    };
    assert_eq!(
        wb.sort_rows_by(0, rng("A1:B6"), &[], true),
        Err(SheetsError::BadSortRange)
    );
    assert_eq!(
        wb.sort_rows_by(0, rng("A1:B6"), &[key(0), key(2)], true),
        Err(SheetsError::BadSortRange)
    );
    assert_eq!(
        wb.sort_rows_by(0, rng("A1:C6"), &[key(0); 6], true),
        Err(SheetsError::BadSortRange)
    );
}

fn query(rules: Vec<FilterRule>, header: bool) -> FilterQuery {
    FilterQuery {
        header,
        rules,
        offset: 0,
        count: 100,
        col0: 0,
        cols: 2,
    }
}

#[test]
fn filter_view_shows_matching_rows_and_changes_nothing() {
    let mut wb = book(&["S"]);
    for (cell, text) in [
        ("A1", "Item"),
        ("B1", "Cost"),
        ("A2", "Cat food"),
        ("B2", "5"),
        ("A3", "dog toy"),
        ("B3", "12"),
        ("A4", "CAT toy"),
        ("B4", "20"),
        ("A5", "fish"),
    ] {
        put(&mut wb, 0, cell, text);
    }
    wb.take_journal();
    let before = wb.export();
    let rule = |col, test| FilterRule { col, test };

    let cat = rule(0, FilterTest::Contains { text: "cat".into() });
    let page = wb
        .filter_view(0, &query(vec![cat.clone()], true))
        .expect("view");
    assert_eq!(page.matching, 2);
    assert_eq!(page.scanned, 4);
    assert_eq!(page.heading.as_ref().map(|h| h.row), Some(0));
    assert_eq!(page.rows.iter().map(|r| r.row).collect::<Vec<_>>(), [1, 3]);

    let dear = rule(1, FilterTest::Greater { number: 10.0 });
    let page = wb
        .filter_view(0, &query(vec![cat, dear], true))
        .expect("view");
    assert_eq!(page.rows.iter().map(|r| r.row).collect::<Vec<_>>(), [3]);

    let blank = rule(1, FilterTest::Blank);
    let page = wb.filter_view(0, &query(vec![blank], false)).expect("view");
    assert_eq!(page.rows.iter().map(|r| r.row).collect::<Vec<_>>(), [4]);

    assert!(wb.take_journal().is_empty());
    assert_eq!(wb.export(), before);
}

#[test]
fn filter_view_refuses_bad_rules() {
    let wb = book(&["S"]);
    let many = vec![
        FilterRule {
            col: 0,
            test: FilterTest::Blank
        };
        MAX_FILTER_RULES + 1
    ];
    assert_eq!(
        wb.filter_view(0, &query(many, false)),
        Err(SheetsError::BadFilter)
    );
    let far = FilterRule {
        col: u32::MAX,
        test: FilterTest::NotBlank,
    };
    assert_eq!(
        wb.filter_view(0, &query(vec![far], false)),
        Err(SheetsError::BadFilter)
    );
    assert!(wb.filter_view(9, &query(vec![], false)).is_err());
}
