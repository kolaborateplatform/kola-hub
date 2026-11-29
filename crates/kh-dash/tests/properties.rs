//! Property tests: however the data looks, groups add up to the whole and nothing panics.
#![allow(missing_docs)]

mod common;

use common::table;
use kh_dash::*;
use proptest::prelude::*;

fn bar(by: GroupBy, col: &str, agg: Aggregate) -> Chart {
    Chart {
        title: "c".into(),
        kind: ChartKind::Bar,
        group: Some(Group {
            column: col.into(),
            by,
            order: Order::Label,
        }),
        measure: Some(Measure {
            aggregate: agg,
            column: Some("v".into()),
        }),
        stack: None,
        x: None,
        y: None,
    }
}

fn body(rows: &[(u8, u8, Option<i32>)]) -> String {
    rows.iter()
        .map(|(k, d, v)| {
            let value = v.map_or("n/a".to_string(), |v| v.to_string());
            format!(
                "k{},2026-{:02}-{:02},{}",
                k % 40,
                d % 12 + 1,
                d % 28 + 1,
                value
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

proptest! {
    #[test]
    fn group_sums_equal_the_total(rows in proptest::collection::vec((any::<u8>(), any::<u8>(), proptest::option::of(-1000i32..1000)), 1..200)) {
        let t = table(&["k", "d", "v"], &body(&rows));
        let mut d = Dashboard::new("p");
        d.tiles.push(Tile { title: "t".into(), aggregate: Aggregate::Sum, column: Some("v".into()) });
        d.charts.push(bar(GroupBy::Value, "k", Aggregate::Sum));
        d.charts.push(bar(GroupBy::Month, "d", Aggregate::Sum));
        d.charts.push(bar(GroupBy::Week, "d", Aggregate::Sum));
        let e = evaluate(&d, &t).unwrap();
        let total = e.tiles[0].value.unwrap_or(0.0);
        let expect: i64 = rows.iter().filter_map(|r| r.2).map(i64::from).sum();
        prop_assert_eq!(total, expect as f64);
        for c in &e.charts {
            let sum: f64 = c.series[0].values.iter().flatten().sum();
            prop_assert_eq!(sum, expect as f64);
        }
    }

    #[test]
    fn group_counts_equal_the_row_count(rows in proptest::collection::vec((any::<u8>(), any::<u8>(), proptest::option::of(-9i32..9)), 0..200)) {
        let t = table(&["k", "d", "v"], &body(&rows));
        let mut d = Dashboard::new("p");
        let mut c = bar(GroupBy::Value, "k", Aggregate::Count);
        c.measure = None;
        d.charts.push(c);
        let e = evaluate(&d, &t).unwrap();
        let sum: f64 = e.charts[0].series[0].values.iter().flatten().sum();
        prop_assert_eq!(sum, rows.len() as f64);
    }

    #[test]
    fn stacked_cells_equal_the_total(rows in proptest::collection::vec((any::<u8>(), any::<u8>(), proptest::option::of(-50i32..50)), 1..150)) {
        let t = table(&["k", "d", "v"], &body(&rows));
        let mut d = Dashboard::new("p");
        let mut c = bar(GroupBy::Month, "d", Aggregate::Sum);
        c.kind = ChartKind::StackedBar;
        c.stack = Some("k".into());
        d.charts.push(c);
        let e = evaluate(&d, &t).unwrap();
        let sum: f64 = e.charts[0].series.iter().flat_map(|s| s.values.iter().flatten()).sum();
        let expect: i64 = rows.iter().filter_map(|r| r.2).map(i64::from).sum();
        prop_assert_eq!(sum, expect as f64);
    }

    #[test]
    fn any_text_never_panics(cells in proptest::collection::vec("\\PC{0,12}", 1..60)) {
        let mut b = kh_core::TableBuilder::new(&["k", "d", "v"]).unwrap();
        for c in &cells {
            b.push_row(&[c.as_str(), c.as_str(), c.as_str()]).unwrap();
        }
        let t = b.finish();
        let mut d = Dashboard::new("p");
        for agg in [Aggregate::Sum, Aggregate::Average, Aggregate::Middle, Aggregate::Smallest, Aggregate::Largest, Aggregate::Count] {
            d.tiles.push(Tile { title: "t".into(), aggregate: agg, column: Some("v".into()) });
        }
        d.charts.push(bar(GroupBy::Week, "d", Aggregate::Middle));
        d.charts.push(bar(GroupBy::Value, "k", Aggregate::Average));
        d.filters.push(Filter { column: "v".into(), test: Test::Between { min: -5.0, max: 5.0 } });
        prop_assert!(evaluate(&d, &t).is_ok());
    }

    #[test]
    fn definitions_from_noise_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let _ = load_definition(bytes.as_slice());
    }
}
