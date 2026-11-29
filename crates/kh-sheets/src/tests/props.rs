//! Property tests: undo and redo are exact, and insert then delete round-trips.

use proptest::prelude::*;

use super::{book, put};
use crate::Range;

#[derive(Debug, Clone)]
enum Op {
    Set(u32, u32, String),
    InsertRows(u32, u32),
    DeleteRows(u32, u32),
    InsertColumns(u32, u32),
    DeleteColumns(u32, u32),
    FillDown(u32),
}

fn op() -> impl Strategy<Value = Op> {
    let input = prop_oneof![
        (0u32..50).prop_map(|n| n.to_string()),
        (0u32..4, 0u32..6).prop_map(|(c, r)| format!("={}{}+1", (b'A' + c as u8) as char, r + 1)),
        (0u32..4, 0u32..6).prop_map(|(c, r)| format!(
            "=SUM({}{}:{}{})",
            (b'A' + c as u8) as char,
            r + 1,
            (b'A' + c as u8) as char,
            r + 3
        )),
    ];
    prop_oneof![
        (0u32..4, 0u32..6, input).prop_map(|(c, r, s)| Op::Set(c, r, s)),
        (0u32..6, 1u32..3).prop_map(|(a, n)| Op::InsertRows(a, n)),
        (0u32..6, 1u32..3).prop_map(|(a, n)| Op::DeleteRows(a, n)),
        (0u32..4, 1u32..3).prop_map(|(a, n)| Op::InsertColumns(a, n)),
        (0u32..4, 1u32..3).prop_map(|(a, n)| Op::DeleteColumns(a, n)),
        (1u32..5).prop_map(Op::FillDown),
    ]
}

fn run(wb: &mut crate::Workbook, op: &Op) -> bool {
    match op {
        Op::Set(c, r, s) => wb.set_cell(0, *c, *r, s).is_ok(),
        Op::InsertRows(a, n) => wb.insert_rows(0, *a, *n).is_ok(),
        Op::DeleteRows(a, n) => wb.delete_rows(0, *a, *n).is_ok(),
        Op::InsertColumns(a, n) => wb.insert_columns(0, *a, *n).is_ok(),
        Op::DeleteColumns(a, n) => wb.delete_columns(0, *a, *n).is_ok(),
        Op::FillDown(n) => wb
            .fill_down(
                0,
                Range {
                    col0: 0,
                    row0: 0,
                    col1: 3,
                    row1: *n,
                },
            )
            .is_ok(),
    }
}

fn seeded() -> crate::Workbook {
    let mut wb = book(&["S"]);
    put(&mut wb, 0, "A1", "1");
    put(&mut wb, 0, "B1", "=A1*2");
    put(&mut wb, 0, "C2", "=SUM(A1:B3)");
    wb
}

proptest! {
    #[test]
    fn undo_all_then_redo_all_is_exact(ops in proptest::collection::vec(op(), 1..25)) {
        let mut wb = seeded();
        let start = wb.export();
        let mut done = 0;
        for o in &ops {
            if run(&mut wb, o) {
                done += 1;
            }
        }
        let end = wb.export();
        for _ in 0..done {
            prop_assert!(wb.undo());
        }
        prop_assert_eq!(wb.export(), start);
        for _ in 0..done {
            prop_assert!(wb.redo());
        }
        prop_assert_eq!(wb.export(), end);
    }

    #[test]
    fn insert_then_delete_restores_references(at in 0u32..6, n in 1u32..4) {
        let mut wb = seeded();
        let start = wb.export();
        wb.insert_rows(0, at, n).expect("insert");
        wb.delete_rows(0, at, n).expect("delete");
        prop_assert_eq!(wb.export(), start);
    }
}
