//! Split, join, find and replace, fill, case, remove and move column, keep rows, flag a range.
#![allow(missing_docs, clippy::unwrap_used)]

use kh_clean::*;
use kh_formats::{CsvLimits, read_csv};

fn table(text: &str) -> kh_core::Table {
    read_csv(text.as_bytes(), b',', &CsvLimits::default())
        .unwrap()
        .0
}

fn cells(t: &kh_core::Table, col: usize) -> Vec<String> {
    (0..t.row_count())
        .map(|r| t.cell(r, col).unwrap().to_owned())
        .collect()
}

fn split() -> Step {
    Step::SplitColumn {
        column: "place".into(),
        separator: ";".into(),
        parts: 2,
    }
}

#[test]
fn split_and_join_make_columns_and_a_later_step_can_use_them() {
    let t = table("place,n\nGulu; North,1\nMbale,2\n");
    let mut steps = StepList::new();
    steps.push(split());
    steps.push(Step::RenameColumn {
        from: "place 1".into(),
        to: "town".into(),
    });
    steps.push(Step::JoinColumns {
        columns: vec!["town".into(), "n".into()],
        separator: "-".into(),
        name: "code".into(),
    });
    let out = replay(&t, &steps).unwrap();
    assert_eq!(
        out.table.column_names(),
        ["place", "town", "place 2", "n", "code"]
    );
    assert_eq!(cells(&out.table, 4), ["Gulu-1", "Mbale-2"]);
    assert_eq!(cells(&out.table, 2), ["North", ""]);
    assert_eq!(out.report.missing().len(), 0);
}

#[test]
fn a_split_on_a_file_without_the_column_stops_and_says_which() {
    let t = table("other\n1\n");
    let mut steps = StepList::new();
    steps.push(split());
    let Err(ReplayError::MissingColumns(r)) = replay(&t, &steps) else {
        panic!("expected missing columns");
    };
    assert_eq!(r.missing(), ["place"]);
}

#[test]
fn undo_and_redo_walk_over_the_new_steps() {
    let t = table("place,n\nGulu;North,1\n");
    let mut steps = StepList::new();
    steps.push(split());
    steps.push(Step::RemoveColumn { column: "n".into() });
    assert_eq!(replay(&t, &steps).unwrap().table.column_count(), 3);
    assert!(steps.undo());
    assert_eq!(replay(&t, &steps).unwrap().table.column_count(), 4);
    assert!(steps.redo());
    assert_eq!(replay(&t, &steps).unwrap().table.column_count(), 3);
}

#[test]
fn old_lists_load_and_new_lists_round_trip() {
    let old = r#"{"version":2,"steps":[{"name":"Trim spaces","enabled":true,
        "step":{"type":"removeEmptyRows"}}]}"#;
    assert!(StepList::from_json(old).is_ok());
    let mut steps = StepList::new();
    steps.push(split());
    steps.push(Step::KeepRows {
        column: "n".into(),
        test: RowTest::NumberRange {
            min: "1".into(),
            max: "".into(),
        },
    });
    steps.push(Step::MoveColumn {
        column: "n".into(),
        before: None,
    });
    steps.push(Step::ChangeCase {
        column: "place".into(),
        style: CaseStyle::Title,
    });
    let json = steps.to_json();
    assert!(json.contains("\"type\": \"splitColumn\""));
    assert!(json.contains("\"kind\": \"numberRange\""));
    assert_eq!(StepList::from_json(&json).unwrap(), steps);
}

#[test]
fn a_saved_list_asking_for_too_much_is_refused() {
    let many = r#"{"version":2,"steps":[{"name":"x","enabled":true,
        "step":{"type":"splitColumn","column":"a","separator":",","parts":5000}}]}"#;
    assert!(matches!(
        StepList::from_json(many),
        Err(StepListError::Unreadable(_))
    ));
}

#[test]
fn find_fill_and_case_change_cells_and_a_pattern_is_plain_text() {
    let t = table("name,n\nlira ROAD,\n.*,5\n");
    let mut steps = StepList::new();
    steps.push(Step::FindReplace {
        column: "name".into(),
        find: ".*".into(),
        replace: "star".into(),
        match_case: true,
    });
    steps.push(Step::ChangeCase {
        column: "name".into(),
        style: CaseStyle::Title,
    });
    steps.push(Step::FillEmpty {
        column: "n".into(),
        value: "0".into(),
    });
    let out = replay(&t, &steps).unwrap();
    assert_eq!(cells(&out.table, 0), ["Lira Road", "Star"]);
    assert_eq!(cells(&out.table, 1), ["0", "5"]);
}

#[test]
fn keep_rows_and_flags_use_source_rows() {
    let t = table("kind,n\na,5\nb,500\na,x\na,50\n");
    let mut steps = StepList::new();
    steps.push(Step::KeepRows {
        column: "kind".into(),
        test: RowTest::Equals {
            text: "a".into(),
            match_case: false,
        },
    });
    steps.push(Step::FlagOutsideRange {
        column: "n".into(),
        min: "0".into(),
        max: "10".into(),
    });
    let out = replay(&t, &steps).unwrap();
    assert_eq!(out.table.row_count(), 3);
    assert_eq!(out.summary.rows_needing_person, 1);
    assert_eq!(out.needs_person[0].source_row, 3);
    assert_eq!(out.needs_person[0].value, "50");
    assert_eq!(
        out.table.cell(2, 1),
        Some("50"),
        "the number is left as it was"
    );
}

#[test]
fn the_preview_shows_removed_columns_pieces_and_removed_rows() {
    let t = table("place,n\nGulu;North,1\nMbale,2\n");
    let before = StepList::new();
    let p = preview(&t, &before, &split(), 0, 10).unwrap();
    assert_eq!(p.new_columns, ["place", "place 1", "place 2", "n"]);
    assert_eq!(p.rows[0].cells[0].new, "Gulu | North");
    let p = preview(
        &t,
        &before,
        &Step::RemoveColumn {
            column: "place".into(),
        },
        0,
        10,
    )
    .unwrap();
    assert!(p.rows[0].cells[0].changed);
    assert_eq!(p.rows[0].cells[1].new, "1");
    let keep = Step::KeepRows {
        column: "n".into(),
        test: RowTest::Equals {
            text: "2".into(),
            match_case: true,
        },
    };
    let p = preview(&t, &before, &keep, 0, 10).unwrap();
    assert!(p.rows[0].removed && !p.rows[1].removed);
}

#[test]
fn bad_steps_fail_without_panicking() {
    let t = table("a,b\n1,2\n");
    for step in [
        Step::SplitColumn {
            column: "a".into(),
            separator: "".into(),
            parts: 2,
        },
        Step::JoinColumns {
            columns: vec!["a".into(), "a".into()],
            separator: "".into(),
            name: "z".into(),
        },
        Step::JoinColumns {
            columns: vec!["a".into(), "b".into()],
            separator: "".into(),
            name: "a".into(),
        },
        Step::FindReplace {
            column: "a".into(),
            find: "".into(),
            replace: "x".into(),
            match_case: true,
        },
        Step::MoveColumn {
            column: "a".into(),
            before: Some("a".into()),
        },
        Step::MoveColumn {
            column: "a".into(),
            before: Some("nope".into()),
        },
        Step::KeepRows {
            column: "a".into(),
            test: RowTest::NumberRange {
                min: "9".into(),
                max: "1".into(),
            },
        },
    ] {
        let mut steps = StepList::new();
        steps.push(step);
        assert!(replay(&t, &steps).is_err());
    }
    let mut steps = StepList::new();
    steps.push(Step::RemoveColumn { column: "a".into() });
    steps.push(Step::RemoveColumn { column: "b".into() });
    assert!(replay(&t, &steps).is_err(), "the last column cannot go");
}
