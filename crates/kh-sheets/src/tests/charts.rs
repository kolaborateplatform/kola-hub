use super::{book, put};
use crate::{Range, SheetChartKind, SheetsError, Workbook, journal_header};

fn sample_sales() -> Workbook {
    let mut wb = book(&["Sales"]);
    put(&mut wb, 0, "A1", "Month");
    put(&mut wb, 0, "B1", "Revenue");
    put(&mut wb, 0, "C1", "Cost");
    put(&mut wb, 0, "A2", "Jan");
    put(&mut wb, 0, "B2", "100");
    put(&mut wb, 0, "C2", "60");
    put(&mut wb, 0, "A3", "Feb");
    put(&mut wb, 0, "B3", "=B2+40");
    put(&mut wb, 0, "C3", "70");
    wb
}

#[test]
fn chart_reads_live_values_and_formula_updates() {
    let mut wb = sample_sales();
    let range = Range {
        col0: 0,
        row0: 0,
        col1: 2,
        row1: 2,
    };
    let id = wb
        .add_chart(0, SheetChartKind::Bar, range, true, "Monthly")
        .expect("chart added");
    assert_eq!(wb.sheet_chart_count(0), 1);

    let charts = wb.sheet_charts(0).expect("charts");
    assert_eq!(charts.len(), 1);
    assert_eq!(charts[0].id, id);
    assert_eq!(charts[0].title, "Monthly");
    assert_eq!(charts[0].x_label.as_deref(), Some("Month"));
    assert_eq!(charts[0].categories, vec!["Jan", "Feb"]);
    assert_eq!(charts[0].series.len(), 2);
    assert_eq!(charts[0].series[0].name, "Revenue");
    assert_eq!(charts[0].series[0].values, vec![Some(100.0), Some(140.0)]);

    // Editing a cell updates the chart live, including dependent formulas.
    put(&mut wb, 0, "B2", "200");
    let updated = wb.sheet_charts(0).expect("updated");
    assert_eq!(updated[0].series[0].values, vec![Some(200.0), Some(240.0)]);
}

#[test]
fn chart_undo_redo_and_journal_replay() {
    let mut wb = sample_sales();
    drop(wb.take_journal());
    let range = Range {
        col0: 0,
        row0: 0,
        col1: 1,
        row1: 2,
    };
    let id = wb
        .add_chart(0, SheetChartKind::Line, range, true, "Trend")
        .expect("add");
    assert_eq!(wb.sheet_chart_count(0), 1);

    assert!(wb.undo());
    assert_eq!(wb.sheet_chart_count(0), 0);

    assert!(wb.redo());
    assert_eq!(wb.sheet_chart_count(0), 1);

    wb.remove_chart(0, id).expect("remove");
    assert_eq!(wb.sheet_chart_count(0), 0);

    assert!(wb.undo());
    assert_eq!(wb.sheet_chart_count(0), 1);

    let mut log = journal_header();
    for line in wb.take_journal() {
        log.push('\n');
        log.push_str(&line);
    }

    let mut replayed = sample_sales();
    replayed.replay_journal(&log).expect("replay");
    let charts = replayed.sheet_charts(0).expect("replayed charts");
    assert_eq!(charts.len(), 1);
    assert_eq!(charts[0].title, "Trend");
    assert_eq!(charts[0].kind, SheetChartKind::Line);
}

#[test]
fn chart_range_moves_when_rows_or_columns_are_inserted() {
    let mut wb = sample_sales();
    let range = Range {
        col0: 0,
        row0: 0,
        col1: 2,
        row1: 2,
    };
    wb.add_chart(0, SheetChartKind::Bar, range, true, "Sales")
        .expect("add");

    wb.insert_rows(0, 0, 2).expect("insert rows");
    let moved = wb.sheet_charts(0).expect("moved");
    assert_eq!(moved[0].range.row0, 2);
    assert_eq!(moved[0].range.row1, 4);
    assert_eq!(moved[0].categories, vec!["Jan", "Feb"]);

    wb.undo();
    let restored = wb.sheet_charts(0).expect("restored");
    assert_eq!(restored[0].range.row0, 0);
    assert_eq!(restored[0].range.row1, 2);
}

#[test]
fn chart_validation_and_scatter_points() {
    let mut wb = sample_sales();
    // Single column refused.
    let err = wb
        .add_chart(
            0,
            SheetChartKind::Bar,
            Range {
                col0: 0,
                row0: 0,
                col1: 0,
                row1: 2,
            },
            true,
            "",
        )
        .unwrap_err();
    assert!(matches!(err, SheetsError::BadChart(_)));

    // Scatter on text X column refused.
    let err = wb
        .add_chart(
            0,
            SheetChartKind::Scatter,
            Range {
                col0: 0,
                row0: 0,
                col1: 1,
                row1: 2,
            },
            true,
            "",
        )
        .unwrap_err();
    assert!(matches!(err, SheetsError::BadChart(_)));

    // Scatter on numeric X and Y columns works.
    wb.add_chart(
        0,
        SheetChartKind::Scatter,
        Range {
            col0: 1,
            row0: 0,
            col1: 2,
            row1: 2,
        },
        true,
        "Rev vs Cost",
    )
    .expect("scatter");
    let charts = wb.sheet_charts(0).expect("scatter charts");
    assert_eq!(
        charts[0].series[0].points,
        vec![[100.0, 60.0], [140.0, 70.0]]
    );
}
