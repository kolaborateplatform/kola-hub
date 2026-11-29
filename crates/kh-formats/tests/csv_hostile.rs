//! Hostile input and property tests for the CSV reader and writer.

use kh_core::TableBuilder;
use kh_formats::{CsvError, CsvLimits, CsvWriteOptions, neutralise_cell, read_csv, write_csv};
use proptest::prelude::*;

fn small() -> CsvLimits {
    CsvLimits {
        max_rows: None,
        max_cell_bytes: 64,
        max_columns: 8,
        max_record_bytes: 256,
        max_total_bytes: 4096,
    }
}

#[test]
fn unclosed_quote_is_refused_not_buffered() {
    let mut data = b"a,b\n\"never closed".to_vec();
    data.extend(std::iter::repeat_n(b'x', 10_000));
    let err = read_csv(&data[..], b',', &small()).unwrap_err();
    assert!(matches!(err, CsvError::RecordTooLong { .. }), "{err:?}");
}

#[test]
fn huge_single_record_is_refused() {
    let mut data = b"a,b\n".to_vec();
    data.extend(std::iter::repeat_n(b'y', 100_000));
    assert!(read_csv(&data[..], b',', &small()).is_err());
}

#[test]
fn long_cell_is_refused() {
    let data = format!("a,b\n{},1\n", "z".repeat(65));
    let err = read_csv(data.as_bytes(), b',', &small()).unwrap_err();
    assert!(matches!(err, CsvError::CellTooLong { row: 2 }), "{err:?}");
}

#[test]
fn too_many_columns_is_refused() {
    let header = (0..9)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(",");
    assert!(read_csv(header.as_bytes(), b',', &small()).is_err());
}

#[test]
fn too_many_cells_in_a_row_is_refused() {
    let err = read_csv(&b"a,b\n1,2,3\n"[..], b',', &small()).unwrap_err();
    assert!(
        matches!(
            err,
            CsvError::TooManyCells {
                row: 2,
                expected: 2,
                found: 3
            }
        ),
        "{err:?}"
    );
}

#[test]
fn total_size_limit_is_enforced() {
    let mut data = String::from("a\n");
    for _ in 0..2_000 {
        data.push_str("0123456789\n");
    }
    let err = read_csv(data.as_bytes(), b',', &small()).unwrap_err();
    assert!(matches!(err, CsvError::TooMuchData { .. }), "{err:?}");
}

#[test]
fn max_rows_stops_early() {
    let limits = CsvLimits {
        max_rows: Some(2),
        ..CsvLimits::default()
    };
    let (t, report) = read_csv(&b"a\n1\n2\n3\n4\n"[..], b',', &limits).unwrap();
    assert_eq!(t.row_count(), 2);
    assert!(report.stopped_early);
}

#[test]
fn empty_input_is_an_error() {
    assert!(matches!(
        read_csv(&b""[..], b',', &CsvLimits::default()),
        Err(CsvError::Empty)
    ));
}

#[test]
fn utf16_is_refused() {
    for bom in [[0xFF, 0xFE], [0xFE, 0xFF]] {
        let mut data = bom.to_vec();
        data.extend_from_slice(&[b'a', 0, b',', 0, b'b', 0, b'\n', 0]);
        let err = read_csv(&data[..], b',', &CsvLimits::default()).unwrap_err();
        assert!(matches!(err, CsvError::NotUtf8), "{err:?}");
    }
}

#[test]
fn nul_bytes_do_not_panic() {
    let data = b"a,b\n1\x002,\x00\n\x00,\x00\x00\n";
    let _ = read_csv(&data[..], b',', &CsvLimits::default());
}

#[test]
fn utf8_bom_does_not_break_reading() {
    let mut data = vec![0xEF, 0xBB, 0xBF];
    data.extend_from_slice(b"name,value\nx,1\n");
    let (t, _) = read_csv(&data[..], b',', &CsvLimits::default()).unwrap();
    assert_eq!(t.column_count(), 2);
    assert_eq!(t.row_count(), 1);
    assert_eq!(t.cell(0, 1), Some("1"));
}

#[test]
fn invalid_utf8_is_replaced_and_reported() {
    // 0x81 and 0x8D are not UTF-8 and mean nothing in Windows-1252 either.
    let (t, report) = read_csv(&b"a\n\x81\x8d\n"[..], b',', &CsvLimits::default()).unwrap();
    assert!(report.replaced_bad_bytes);
    assert!(t.cell(0, 0).unwrap().contains('\u{fffd}'));
}

#[test]
fn quotes_embedded_newlines_and_delimiters_survive() {
    let data = "a,b\n\"he said \"\"hi\"\"\",\"line1\nline2,x\"\n";
    let (t, _) = read_csv(data.as_bytes(), b',', &CsvLimits::default()).unwrap();
    assert_eq!(t.cell(0, 0), Some("he said \"hi\""));
    assert_eq!(t.cell(0, 1), Some("line1\nline2,x"));
}

#[test]
fn short_rows_are_padded_and_counted() {
    let (t, report) = read_csv(&b"a,b,c\n1\n1,2,3\n"[..], b',', &CsvLimits::default()).unwrap();
    assert_eq!(report.short_rows, 1);
    assert_eq!(t.cell(0, 2), Some(""));
}

#[test]
fn formula_guard_neutralises_dangerous_starts() {
    for bad in [
        "=1+1",
        "+1",
        "@x",
        "-x",
        " =1",
        "\t=1",
        "\r=1",
        "\u{ff1d}1",
        "-1+2",
    ] {
        assert!(
            neutralise_cell(bad).starts_with('\''),
            "not neutralised: {bad:?}"
        );
    }
    for ok in ["hello", "", "-5", "-2.50", "1=1", "a+b"] {
        assert_eq!(neutralise_cell(ok), ok);
    }
}

#[test]
fn writer_guards_unless_column_is_marked_formula() {
    let mut b = TableBuilder::new(&["f", "g"]).unwrap();
    b.push_row(&["=A1", "=B1"]).unwrap();
    let t = b.finish();
    let mut out = Vec::new();
    let opts = CsvWriteOptions {
        formula_columns: vec![1],
    };
    write_csv(&t, &mut out, &opts).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "f,g\n'=A1,=B1\n");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn write_then_read_round_trips_modulo_guard(
        rows in proptest::collection::vec(
            proptest::collection::vec("[ -~\n\t\u{e9}\u{4e2d}]{0,16}", 3),
            0..20,
        ),
    ) {
        let mut b = TableBuilder::new(&["one", "two", "three"]).unwrap();
        for r in &rows {
            b.push_row(r).unwrap();
        }
        let table = b.finish();
        let mut out = Vec::new();
        write_csv(&table, &mut out, &CsvWriteOptions::default()).unwrap();
        let (back, report) = read_csv(&out[..], b',', &CsvLimits::default()).unwrap();
        prop_assert_eq!(report.short_rows, 0);
        prop_assert_eq!(back.row_count(), rows.len());
        for (r, row) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let expected = neutralise_cell(cell);
                prop_assert_eq!(back.cell(r, c).unwrap(), expected.as_ref());
            }
        }
    }

    #[test]
    fn neutralised_cells_never_start_with_a_sign(cell in "\\PC{0,24}") {
        let safe = neutralise_cell(&cell);
        let start = safe.trim_start_matches(|c: char| c.is_whitespace() || c.is_control());
        prop_assert!(!start.starts_with(['=', '+', '@']));
    }
}
