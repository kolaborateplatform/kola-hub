//! Each tile and chart value is compared with a total worked out by hand from `common::SALES`.
#![allow(missing_docs)]

mod common;

use common::{sales, table};
use kh_dash::*;

fn tile(aggregate: Aggregate, column: Option<&str>) -> Tile {
    Tile {
        title: "t".into(),
        aggregate,
        column: column.map(Into::into),
    }
}

fn chart(
    kind: ChartKind,
    by: GroupBy,
    column: &str,
    agg: Aggregate,
    measure: Option<&str>,
) -> Chart {
    Chart {
        title: "c".into(),
        kind,
        group: Some(Group {
            column: column.into(),
            by,
            order: Order::Label,
        }),
        measure: Some(Measure {
            aggregate: agg,
            column: measure.map(Into::into),
        }),
        stack: None,
        x: None,
        y: None,
    }
}

fn dash() -> Dashboard {
    Dashboard::new("Sales")
}

fn labels(c: &ChartResult) -> Vec<&str> {
    c.categories.iter().map(|c| c.label.as_str()).collect()
}

#[test]
fn tiles_match_hand_totals() {
    let mut d = dash();
    for (a, col) in [
        (Aggregate::Sum, Some("amount")),
        (Aggregate::Count, None),
        (Aggregate::Count, Some("amount")),
        (Aggregate::Average, Some("amount")),
        (Aggregate::Smallest, Some("amount")),
        (Aggregate::Largest, Some("amount")),
        (Aggregate::Middle, Some("amount")),
    ] {
        d.tiles.push(tile(a, col));
    }
    let e = evaluate(&d, &sales()).unwrap();
    let values: Vec<_> = e.tiles.iter().map(|t| t.value).collect();
    // 100+50+200.5+75+125+300+10+40+25+60 = 985.5 over 10 numbers. Sorted middle pair 60 and 75.
    assert_eq!(
        values,
        [
            Some(985.5),
            Some(12.0),
            Some(11.0),
            Some(98.55),
            Some(10.0),
            Some(300.0),
            Some(67.5)
        ]
    );
    assert_eq!(e.tiles[0].counted, 10);
    assert_eq!(
        e.tiles[0].skipped,
        Skipped {
            empty_cells: 1,
            not_numbers: 1,
            ..Skipped::default()
        }
    );
    assert_eq!(e.rows_in_source, 12);
    assert_eq!(e.rows_matched, 12);
}

#[test]
fn nothing_to_work_on_is_none_not_zero() {
    let t = table(&["a"], "x\ny");
    let mut d = dash();
    d.tiles.push(tile(Aggregate::Sum, Some("a")));
    d.tiles.push(tile(Aggregate::Count, Some("a")));
    let e = evaluate(&d, &t).unwrap();
    assert_eq!(e.tiles[0].value, None);
    assert_eq!(e.tiles[0].skipped.not_numbers, 2);
    assert_eq!(e.tiles[1].value, Some(2.0));
}

#[test]
fn group_by_value_sums_to_the_total() {
    let mut d = dash();
    d.charts.push(chart(
        ChartKind::Bar,
        GroupBy::Value,
        "market",
        Aggregate::Sum,
        Some("amount"),
    ));
    let c = &evaluate(&d, &sales()).unwrap().charts[0];
    // Kisenyi 100+200.5+125+10+60 = 495.5, Owino 50+75+300+25 = 450, empty market 40.
    assert_eq!(labels(c), ["Kisenyi", "Owino", "(empty)"]);
    assert_eq!(c.series[0].values, [Some(495.5), Some(450.0), Some(40.0)]);
    assert_eq!(c.categories[2].role, Role::Empty);
    assert_eq!(c.skipped.not_numbers, 1);
    assert_eq!(c.skipped.empty_cells, 1);
}

#[test]
fn group_by_month_leaves_out_unreadable_dates() {
    let mut d = dash();
    d.charts.push(chart(
        ChartKind::Line,
        GroupBy::Month,
        "date",
        Aggregate::Sum,
        Some("amount"),
    ));
    let c = &evaluate(&d, &sales()).unwrap().charts[0];
    // Jan 350.5, Feb 75+125 = 200, Mar 300+40 = 340, Dec 25, next Jan 60. The 10 on "not a date" is out.
    assert_eq!(
        labels(c),
        ["2026-01", "2026-02", "2026-03", "2026-12", "2027-01"]
    );
    assert_eq!(
        c.series[0].values,
        [
            Some(350.5),
            Some(200.0),
            Some(340.0),
            Some(25.0),
            Some(60.0)
        ]
    );
    assert_eq!(c.skipped.unreadable_dates, 1);
}

#[test]
fn group_by_week_uses_iso_weeks_and_keeps_gaps() {
    let mut d = dash();
    d.charts.push(chart(
        ChartKind::Area,
        GroupBy::Week,
        "date",
        Aggregate::Sum,
        Some("amount"),
    ));
    let c = &evaluate(&d, &sales()).unwrap().charts[0];
    assert_eq!(
        labels(c),
        [
            "2026-W02", "2026-W04", "2026-W05", "2026-W07", "2026-W09", "2026-W10", "2026-W11",
            "2026-W12", "2026-W53"
        ]
    );
    // W04 is 19 to 25 Jan (50). 31 Jan and 1 Feb fall in W05 (26 Jan to 1 Feb): 200.5 + 75.
    // W09 holds only an empty cell and W10 only the word, so they have nothing to add up.
    // W53 holds 31 Dec 2026 and 1 Jan 2027: 25 + 60.
    assert_eq!(
        c.series[0].values,
        [
            Some(100.0),
            Some(50.0),
            Some(275.5),
            Some(125.0),
            None,
            None,
            Some(300.0),
            Some(40.0),
            Some(85.0)
        ]
    );
}

#[test]
fn counts_per_group_use_rows() {
    let mut d = dash();
    d.charts.push(chart(
        ChartKind::Bar,
        GroupBy::Value,
        "product",
        Aggregate::Count,
        None,
    ));
    let c = &evaluate(&d, &sales()).unwrap().charts[0];
    // Beans rows 1,2,5,6,9,10,12 = 7. Maize rows 3,4,7,8,11 = 5.
    assert_eq!(labels(c), ["Beans", "Maize"]);
    assert_eq!(c.series[0].values, [Some(7.0), Some(5.0)]);
}

#[test]
fn stacked_bars_split_by_a_second_column() {
    let mut d = dash();
    let mut c = chart(
        ChartKind::StackedBar,
        GroupBy::Month,
        "date",
        Aggregate::Sum,
        Some("amount"),
    );
    c.stack = Some("market".into());
    d.charts.push(c);
    let c = &evaluate(&d, &sales()).unwrap().charts[0];
    let names: Vec<_> = c.series.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Kisenyi", "Owino", "(empty)"]);
    // Months: 2026-01, 02, 03, 12, 2027-01.
    assert_eq!(
        c.series[0].values,
        [Some(300.5), Some(125.0), None, None, Some(60.0)]
    );
    assert_eq!(
        c.series[1].values,
        [Some(50.0), Some(75.0), Some(300.0), Some(25.0), None]
    );
    assert_eq!(c.series[2].values, [None, None, Some(40.0), None, None]);
}

#[test]
fn filters_change_every_number() {
    let mut d = dash();
    d.tiles.push(tile(Aggregate::Sum, Some("amount")));
    d.filters.push(Filter {
        column: "market".into(),
        test: Test::Equals {
            value: "Kisenyi".into(),
        },
    });
    let e = evaluate(&d, &sales()).unwrap();
    // 100+200.5+125+10+60 over 6 rows, the word in one.
    assert_eq!((e.tiles[0].value, e.rows_matched), (Some(495.5), 6));

    d.filters[0] = Filter {
        column: "amount".into(),
        test: Test::AtLeast { value: 100.0 },
    };
    let e = evaluate(&d, &sales()).unwrap();
    // 100, 200.5, 125, 300 pass. The empty and the word could not be judged.
    assert_eq!((e.tiles[0].value, e.rows_matched), (Some(725.5), 4));
    assert_eq!(
        e.filters[0],
        FilterResult {
            empty: 1,
            unreadable: 1,
            ambiguous: 0
        }
    );

    d.filters[0] = Filter {
        column: "date".into(),
        test: Test::DateBetween {
            from: Some("2026-02-01".into()),
            to: Some("2026-03-02".into()),
        },
    };
    let e = evaluate(&d, &sales()).unwrap();
    // Rows 4,5,6,7 pass: 75+125. The row with a word for a date is counted.
    assert_eq!((e.tiles[0].value, e.rows_matched), (Some(200.0), 4));
    assert_eq!(e.filters[0].unreadable, 1);
}

#[test]
fn text_filters() {
    let mut d = dash();
    d.tiles.push(tile(Aggregate::Count, None));
    for (test, want) in [
        (
            Test::NotEquals {
                value: "Owino".into(),
            },
            7.0,
        ),
        (
            Test::OneOf {
                values: vec!["Owino".into(), "Kisenyi".into()],
            },
            11.0,
        ),
        (
            Test::Contains {
                text: "ISEN".into(),
            },
            6.0,
        ),
        (Test::AtMost { value: 50.0 }, 4.0),
        (
            Test::Between {
                min: 50.0,
                max: 100.0,
            },
            4.0,
        ),
    ] {
        let column = if matches!(test, Test::AtMost { .. } | Test::Between { .. }) {
            "amount"
        } else {
            "market"
        };
        d.filters = vec![Filter {
            column: column.into(),
            test,
        }];
        assert_eq!(evaluate(&d, &sales()).unwrap().tiles[0].value, Some(want));
    }
}

#[test]
fn pie_keeps_slices_and_drops_negative_ones() {
    let t = table(&["k", "v"], "a,5\nb,-2\nc,7");
    let mut d = dash();
    d.charts.push(chart(
        ChartKind::Donut,
        GroupBy::Value,
        "k",
        Aggregate::Sum,
        Some("v"),
    ));
    let c = &evaluate(&d, &t).unwrap().charts[0];
    assert_eq!(labels(c), ["a", "c"]);
    assert_eq!(c.series[0].values, [Some(5.0), Some(7.0)]);
    assert_eq!(c.negative_dropped, 1);
}

#[test]
fn scatter_counts_rows_it_cannot_plot() {
    let t = table(&["x", "y"], "1,2\n3,\n4,z\n5,6");
    let mut d = dash();
    d.charts.push(Chart {
        title: "s".into(),
        kind: ChartKind::Scatter,
        group: None,
        measure: None,
        stack: None,
        x: Some("x".into()),
        y: Some("y".into()),
    });
    let c = &evaluate(&d, &t).unwrap().charts[0];
    assert_eq!(c.series[0].points, [[1.0, 2.0], [5.0, 6.0]]);
    assert_eq!((c.skipped.empty_cells, c.skipped.not_numbers), (1, 1));
}

#[test]
fn scatter_is_thinned_evenly() {
    let mut b = kh_core::TableBuilder::new(&["x", "y"]).unwrap();
    for i in 0..(MAX_POINTS * 2) {
        b.push_row(&[i.to_string(), i.to_string()]).unwrap();
    }
    let mut d = dash();
    d.charts.push(Chart {
        title: "s".into(),
        kind: ChartKind::Scatter,
        group: None,
        measure: None,
        stack: None,
        x: Some("x".into()),
        y: Some("y".into()),
    });
    let c = &evaluate(&d, &b.finish()).unwrap().charts[0];
    assert_eq!(
        (c.points_total, c.points_shown),
        (MAX_POINTS * 2, MAX_POINTS)
    );
    assert_eq!(c.series[0].points[1], [2.0, 2.0]);
}

#[test]
fn missing_and_repeated_columns_are_named() {
    let t = table(&["a", "b", "b"], "1,2,3");
    let mut d = dash();
    d.tiles.push(tile(Aggregate::Sum, Some("a")));
    d.tiles.push(tile(Aggregate::Sum, Some("gone")));
    d.tiles.push(tile(Aggregate::Sum, Some("b")));
    d.charts.push(chart(
        ChartKind::Bar,
        GroupBy::Value,
        "a",
        Aggregate::Sum,
        Some("gone"),
    ));
    let e = evaluate(&d, &t).unwrap();
    assert_eq!(e.tiles[0].value, Some(1.0));
    assert_eq!(e.tiles[1].blocked.as_ref().unwrap().missing, ["gone"]);
    assert_eq!(e.tiles[2].blocked.as_ref().unwrap().repeated, ["b"]);
    assert!(e.charts[0].blocked.is_some() && e.charts[0].series.is_empty());
    assert_eq!(
        (e.missing_columns, e.repeated_columns),
        (vec!["gone".to_string()], vec!["b".to_string()])
    );
    let p = check_columns(&d, &t);
    assert_eq!(
        (p.missing, p.repeated),
        (vec!["gone".to_string()], vec!["b".to_string()])
    );
}

#[test]
fn a_filter_on_a_missing_column_blocks_everything() {
    let mut d = dash();
    d.tiles.push(tile(Aggregate::Sum, Some("amount")));
    d.filters.push(Filter {
        column: "region".into(),
        test: Test::Equals { value: "x".into() },
    });
    let e = evaluate(&d, &sales()).unwrap();
    assert_eq!(e.tiles[0].value, None);
    assert_eq!(e.tiles[0].blocked.as_ref().unwrap().missing, ["region"]);
    assert_eq!(e.missing_columns, ["region"]);
}

#[test]
fn too_many_groups_are_combined_into_other() {
    let mut b = kh_core::TableBuilder::new(&["k", "v"]).unwrap();
    for i in 0..(MAX_GROUPS + 50) {
        b.push_row(&[format!("g{i:04}"), "1".to_string()]).unwrap();
    }
    let mut d = dash();
    d.charts.push(chart(
        ChartKind::Bar,
        GroupBy::Value,
        "k",
        Aggregate::Sum,
        Some("v"),
    ));
    let c = &evaluate(&d, &b.finish()).unwrap().charts[0];
    assert_eq!(c.categories.len(), MAX_GROUPS);
    assert_eq!(c.categories.last().unwrap().role, Role::Other);
    assert_eq!(c.groups_combined, 51);
    assert_eq!(c.series[0].values.last(), Some(&Some(51.0)));
    let total: f64 = c.series[0].values.iter().flatten().sum();
    assert_eq!(total, (MAX_GROUPS + 50) as f64);
}

#[test]
fn too_many_series_are_combined_into_other() {
    let mut b = kh_core::TableBuilder::new(&["g", "s", "v"]).unwrap();
    for i in 0..(MAX_SERIES + 5) {
        b.push_row(&["x".to_string(), format!("s{i:02}"), "2".to_string()])
            .unwrap();
    }
    let mut d = dash();
    let mut c = chart(
        ChartKind::StackedBar,
        GroupBy::Value,
        "g",
        Aggregate::Sum,
        Some("v"),
    );
    c.stack = Some("s".into());
    d.charts.push(c);
    let c = &evaluate(&d, &b.finish()).unwrap().charts[0];
    assert_eq!(c.series.len(), MAX_SERIES);
    assert_eq!(c.series_combined, 6);
    assert_eq!(c.series.last().unwrap().values, [Some(12.0)]);
}

#[test]
fn largest_first_order() {
    let mut d = dash();
    let mut c = chart(
        ChartKind::Bar,
        GroupBy::Value,
        "market",
        Aggregate::Sum,
        Some("amount"),
    );
    c.group.as_mut().unwrap().order = Order::Largest;
    d.charts.push(c);
    let c = &evaluate(&d, &sales()).unwrap().charts[0];
    assert_eq!(labels(c), ["Kisenyi", "Owino", "(empty)"]);
}

#[test]
fn definition_round_trips_and_refuses_newer_versions() {
    let mut d = dash();
    d.tiles.push(tile(Aggregate::Middle, Some("amount")));
    d.filters.push(Filter {
        column: "market".into(),
        test: Test::OneOf {
            values: vec!["a".into()],
        },
    });
    d.charts.push(chart(
        ChartKind::Pie,
        GroupBy::Value,
        "market",
        Aggregate::Count,
        None,
    ));
    let mut bytes = Vec::new();
    save_definition(&d, &mut bytes).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("\"stackedBar\"") || text.contains("\"pie\""));
    assert!(text.contains("\"op\": \"oneOf\""));
    assert_eq!(load_definition(bytes.as_slice()).unwrap(), d);

    let newer = text.replace("\"version\": 1", "\"version\": 2");
    assert_eq!(
        load_definition(newer.as_bytes()),
        Err(DashError::TooNew {
            found: 2,
            supported: 1
        })
    );
}

#[test]
fn hostile_definitions_are_refused() {
    for bad in [
        "",
        "[]",
        "{}",
        "{\"version\": 1, \"name\": \"x\", \"surprise\": 1}",
        "{\"version\": 1, \"name\": \"x\", \"tiles\": [{\"title\": \"t\", \"aggregate\": \"sum\"}]}",
        "{\"version\": 1, \"name\": \"x\", \"charts\": [{\"title\": \"t\", \"kind\": \"stackedBar\", \"group\": {\"column\": \"a\", \"by\": \"value\"}}]}",
        "{\"version\": 1, \"name\": \"x\", \"filters\": [{\"column\": \"a\", \"test\": {\"op\": \"dateBetween\", \"from\": \"13/11/2026\"}}]}",
        "{\"version\": 0, \"name\": \"x\"}",
    ] {
        assert!(load_definition(bad.as_bytes()).is_err(), "{bad}");
    }
    let deep = "[".repeat(100_000);
    assert!(load_definition(deep.as_bytes()).is_err());
    let big = vec![b' '; MAX_DEFINITION_BYTES as usize + 1];
    assert_eq!(load_definition(big.as_slice()), Err(DashError::TooLarge));
    let mut many = dash();
    for _ in 0..=MAX_TILES {
        many.tiles.push(tile(Aggregate::Count, None));
    }
    assert!(many.validate().is_err());
}

#[test]
fn middle_of_two_huge_numbers_does_not_overflow() {
    let mut d = dash();
    d.tiles.push(tile(Aggregate::Middle, Some("v")));
    let big = "1".to_string() + &"0".repeat(308);
    let t2 = table(&["v"], &format!("{big}\n-{big}\n{big}\n{big}"));
    // 1e308 written out in full is a plain number; the two middle values are both 1e308.
    let r = evaluate(&d, &t2).unwrap();
    assert_eq!(r.tiles[0].value, Some(1e308));
    let mixed = table(&["v"], &format!("{big}\n-{big}"));
    assert_eq!(evaluate(&d, &mixed).unwrap().tiles[0].value, Some(0.0));
}

#[test]
fn spaces_only_cells_join_the_empty_group() {
    let t = table(&["k"], "a\n\n  \n \na");
    let mut d = dash();
    d.charts.push(chart(
        ChartKind::Bar,
        GroupBy::Value,
        "k",
        Aggregate::Count,
        None,
    ));
    let c = &evaluate(&d, &t).unwrap().charts[0];
    assert_eq!(labels(c), ["a", "(empty)"]);
    assert_eq!(c.series[0].values, [Some(2.0), Some(3.0)]);
}

#[test]
fn a_busy_group_that_appears_late_is_kept_and_totals_stay_exact() {
    let mut b = kh_core::TableBuilder::new(&["k", "v"]).unwrap();
    for i in 0..(MAX_GROUPS * 3) {
        b.push_row(&[format!("one{i:05}"), "1".to_string()])
            .unwrap();
    }
    for _ in 0..5 {
        b.push_row(&["late".to_string(), "10".to_string()]).unwrap();
    }
    let mut d = dash();
    d.charts.push(chart(
        ChartKind::Bar,
        GroupBy::Value,
        "k",
        Aggregate::Sum,
        Some("v"),
    ));
    let c = &evaluate(&d, &b.finish()).unwrap().charts[0];
    assert_eq!(c.categories.len(), MAX_GROUPS);
    let at = c.categories.iter().position(|c| c.label == "late").unwrap();
    assert_eq!(c.series[0].values[at], Some(50.0));
    assert_eq!(c.groups_combined, MAX_GROUPS * 3 + 1 - (MAX_GROUPS - 1));
    let total: f64 = c.series[0].values.iter().flatten().sum();
    assert_eq!(total, (MAX_GROUPS * 3) as f64 + 50.0);
}

#[test]
fn thinned_scatter_keeps_the_same_even_dots() {
    let n = MAX_POINTS * 3 + 7;
    let mut b = kh_core::TableBuilder::new(&["x", "y"]).unwrap();
    for i in 0..n {
        b.push_row(&[i.to_string(), "1".to_string()]).unwrap();
    }
    let mut d = dash();
    d.charts.push(Chart {
        title: "s".into(),
        kind: ChartKind::Scatter,
        group: None,
        measure: None,
        stack: None,
        x: Some("x".into()),
        y: Some("y".into()),
    });
    let c = &evaluate(&d, &b.finish()).unwrap().charts[0];
    let pts = &c.series[0].points;
    assert_eq!(pts.len(), MAX_POINTS);
    for (i, p) in pts.iter().enumerate() {
        assert_eq!(p[0], (i * n / MAX_POINTS) as f64);
    }
}

#[test]
fn too_many_months_keep_the_newest_in_time_order() {
    // 600 months from 1990-01 to 2039-12, one row of 1 each, plus an extra row of 4 in 1990-01.
    // The 499 newest months (from 1998-06 on) stay. The 101 earlier months hold 101 + 4 = 105.
    let mut b = kh_core::TableBuilder::new(&["when", "v"]).unwrap();
    b.push_row(&["1990-01-15".to_string(), "4".to_string()])
        .unwrap();
    for m in 0..600 {
        let date = format!("{}-{:02}-01", 1990 + m / 12, m % 12 + 1);
        b.push_row(&[date, "1".to_string()]).unwrap();
    }
    let mut d = dash();
    d.charts.push(chart(
        ChartKind::Bar,
        GroupBy::Month,
        "when",
        Aggregate::Sum,
        Some("v"),
    ));
    let c = &evaluate(&d, &b.finish()).unwrap().charts[0];
    assert_eq!(c.categories.len(), MAX_GROUPS);
    assert_eq!(c.categories[0].role, Role::Other);
    assert_eq!(c.groups_combined, 101);
    let values = &c.series[0].values;
    assert_eq!(values[0], Some(105.0));
    assert!(values[1..].iter().all(|v| *v == Some(1.0)));
    assert_eq!(labels(c)[1], "1998-06");
    assert_eq!(labels(c).last(), Some(&"2039-12"));
    let rest = &labels(c)[1..];
    assert!(rest.windows(2).all(|w| w[0] < w[1]), "not in time order");
    let total: f64 = values.iter().flatten().sum();
    assert_eq!(total, 604.0);
}

fn messy(rows: &[[&str; 2]]) -> kh_core::Table {
    let mut b = kh_core::TableBuilder::new(&["date", "amount"]).expect("names");
    for r in rows {
        b.push_row(r).expect("row");
    }
    b.finish()
}

#[test]
fn money_and_date_shapes_read_and_ambiguity_is_counted() {
    let t = messy(&[
        ["25/03/2026", "UGX 1,200"],
        ["03/12/2026", "2,000"],
        ["14 Nov 2026", "oops"],
        ["Nov 2026", "5"],
    ]);
    let mut d = dash();
    d.tiles.push(tile(Aggregate::Sum, Some("amount")));
    d.charts.push(chart(
        ChartKind::Bar,
        GroupBy::Month,
        "date",
        Aggregate::Sum,
        Some("amount"),
    ));
    d.filters.push(Filter {
        column: "date".into(),
        test: Test::DateBetween {
            from: Some("2026-12-01".into()),
            to: None,
        },
    });
    // The 25th proves day first, so 03/12/2026 is 3 December and passes the filter with 14 Nov out.
    let e = evaluate(&d, &t).unwrap();
    assert_eq!((e.tiles[0].value, e.rows_matched), (Some(2000.0), 1));
    assert_eq!(e.filters[0].unreadable, 1);
    assert_eq!(e.filters[0].ambiguous, 0);

    d.filters.clear();
    let e = evaluate(&d, &t).unwrap();
    assert_eq!(e.tiles[0].value, Some(3205.0));
    assert_eq!(e.tiles[0].skipped.not_numbers, 1);
    assert_eq!(labels(&e.charts[0]), ["2026-03", "2026-11", "2026-12"]);
    assert_eq!(e.charts[0].skipped.unreadable_dates, 1);

    // With no day over 12 anywhere, 03/12/2026 cannot be told apart and is left out.
    let t = messy(&[
        ["03/12/2026", "1"],
        ["04/05/2026", "2"],
        ["2026-01-02", "3"],
    ]);
    let e = evaluate(&d, &t).unwrap();
    assert_eq!(labels(&e.charts[0]), ["2026-01"]);
    assert_eq!(e.charts[0].skipped.ambiguous_dates, 2);
}

#[test]
fn decimal_commas_are_counted_and_values_stay_as_read() {
    let t = messy(&[
        ["a", "12,50"],
        ["b", "12,500"],
        ["c", "3"],
        ["d", "UGX 0,5"],
    ]);
    let mut d = dash();
    d.tiles.push(tile(Aggregate::Sum, Some("amount")));
    d.tiles.push(tile(Aggregate::Count, Some("amount")));
    d.charts.push(chart(
        ChartKind::Bar,
        GroupBy::Value,
        "date",
        Aggregate::Sum,
        Some("amount"),
    ));
    let e = evaluate(&d, &t).unwrap();
    // 12,500 is still 12500 and the two decimal looking cells are still not numbers.
    assert_eq!(e.tiles[0].value, Some(12503.0));
    assert_eq!(e.tiles[0].skipped.not_numbers, 2);
    assert_eq!(e.tiles[0].skipped.decimal_commas, 3);
    // A count does not read numbers, so there is nothing to warn about.
    assert_eq!(e.tiles[1].skipped.decimal_commas, 0);
    assert_eq!(e.charts[0].skipped.decimal_commas, 3);

    // A column of ordinary thousands is not flagged.
    let t = messy(&[["a", "3,500"], ["b", "1,234,567"], ["c", "12,500"]]);
    let e = evaluate(&d, &t).unwrap();
    assert_eq!(e.tiles[0].value, Some(1_250_567.0));
    assert_eq!(e.tiles[0].skipped.decimal_commas, 0);
}
