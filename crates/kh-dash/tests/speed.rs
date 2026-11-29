//! Release-only: refreshing a 100,000 row dashboard must take under a second.
#![cfg(not(debug_assertions))]
#![allow(missing_docs)]

use kh_dash::*;
use std::time::{Duration, Instant};

#[test]
fn hundred_thousand_rows_refresh_in_under_a_second() {
    let mut b = kh_core::TableBuilder::new(&["date", "market", "product", "amount"]).unwrap();
    for i in 0..100_000u32 {
        let date = format!("2026-{:02}-{:02}", i % 12 + 1, i % 28 + 1);
        let amount = format!("{}.{}", i % 977, i % 10);
        b.push_row(&[
            date,
            format!("market {}", i % 37),
            format!("item {}", i % 5),
            amount,
        ])
        .unwrap();
    }
    let table = b.finish();

    let mut d = Dashboard::new("Speed");
    for aggregate in [
        Aggregate::Sum,
        Aggregate::Average,
        Aggregate::Smallest,
        Aggregate::Largest,
        Aggregate::Middle,
    ] {
        d.tiles.push(Tile {
            title: "t".into(),
            aggregate,
            column: Some("amount".into()),
        });
    }
    d.filters.push(Filter {
        column: "amount".into(),
        test: Test::AtLeast { value: 1.0 },
    });
    let group = |by, column: &str| Group {
        column: column.into(),
        by,
        order: Order::Label,
    };
    let measure = Some(Measure {
        aggregate: Aggregate::Sum,
        column: Some("amount".into()),
    });
    for (kind, by, col) in [
        (ChartKind::Bar, GroupBy::Value, "market"),
        (ChartKind::Line, GroupBy::Month, "date"),
        (ChartKind::Area, GroupBy::Week, "date"),
        (ChartKind::Pie, GroupBy::Value, "product"),
    ] {
        d.charts.push(Chart {
            title: "c".into(),
            kind,
            group: Some(group(by, col)),
            measure: measure.clone(),
            stack: None,
            x: None,
            y: None,
        });
    }
    d.charts.push(Chart {
        title: "s".into(),
        kind: ChartKind::Scatter,
        group: None,
        measure: None,
        stack: None,
        x: Some("amount".into()),
        y: Some("amount".into()),
    });
    let mut stacked = d.charts[0].clone();
    stacked.kind = ChartKind::StackedBar;
    stacked.stack = Some("product".into());
    d.charts.push(stacked);

    let start = Instant::now();
    let e = evaluate(&d, &table).unwrap();
    let took = start.elapsed();
    assert!(e.rows_matched > 90_000);
    assert!(took < Duration::from_secs(1), "refresh took {took:?}");
}
