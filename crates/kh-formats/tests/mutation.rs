//! Seeded mutation tests: no CSV or XLSX file may make a reader panic or hang.
//! `KH_MUTATIONS=100000 cargo test -p kh-formats --release --test mutation` runs the long pass.
#![allow(clippy::unwrap_used)]
mod mutate;

use std::io::{Cursor, Read, Write};

use kh_formats::{
    CsvLimits, WriteBook, WriteCell, WriteSheet, XlsxBook, XlsxLimits, read_csv, sniff_delimiter,
    write_xlsx,
};
use mutate::{Rng, mutate, report, run};

const CSV_SEED: &[u8] =
    b"id,name,price,note\n1,Ana,10.5,\"a, b\"\n2,Ben,7,\"line\nbreak\"\n3,\"Q\"\"x\",,=1+1\n";
const SEED_BASE: u64 = 0xC0FFEE;

fn read_book(bytes: &[u8]) {
    let Ok(mut book) = XlsxBook::open(Cursor::new(bytes.to_vec()), XlsxLimits::default()) else {
        return;
    };
    let _ = book.contents();
    for name in book.sheet_names() {
        let _ = book.read_sheet(&name);
        let _ = book.read_table(&name);
    }
}

fn sample_book() -> Vec<u8> {
    let row = |cells: Vec<WriteCell>| cells;
    let sheet = WriteSheet {
        name: "Stock".into(),
        rows: vec![
            row(vec![
                WriteCell::text("Item"),
                WriteCell::text("Price"),
                WriteCell::text("Day"),
            ]),
            row(vec![
                WriteCell::text("Bread"),
                WriteCell::number(2.5),
                WriteCell::date_iso("2024-03-01").unwrap(),
            ]),
            row(vec![
                WriteCell::text("Tea"),
                WriteCell::formula("B2*2"),
                WriteCell::empty(),
            ]),
        ],
        widths: vec![],
        freeze_header: true,
    };
    write_xlsx(&WriteBook {
        sheets: vec![sheet],
        charts: vec![],
    })
    .unwrap()
}

fn parts(zip_bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(zip_bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut f = zip.by_index(i).unwrap();
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            (f.name().map(|n| n.into_owned()).unwrap_or_default(), data)
        })
        .collect()
}

fn rezip(parts: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in parts {
        zip.start_file(name.as_str(), opts).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn csv_mutations_never_panic() {
    let limits = CsvLimits {
        max_rows: Some(1000),
        max_cell_bytes: 4096,
        max_columns: 64,
        max_record_bytes: 8192,
        max_total_bytes: 1 << 20,
    };
    report(run("csv", SEED_BASE, CSV_SEED, |data| {
        let _ = sniff_delimiter(data);
        for d in *b",;\t" {
            let _ = read_csv(data, d, &limits);
        }
        let _ = read_csv(data, sniff_delimiter(data), &CsvLimits::default());
    }));
}

#[test]
fn xlsx_zip_byte_mutations_never_panic() {
    let seed = sample_book();
    report(run("xlsx-zip", SEED_BASE + 1, &seed, read_book));
}

#[test]
fn xlsx_part_mutations_never_panic() {
    let seed = parts(&sample_book());
    let mut bad = Vec::new();
    for i in 0..mutate::mutations() {
        let mut rng = Rng((SEED_BASE + 2 + i).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut book = seed.clone();
        let which = rng.below(book.len());
        let (data, what) = mutate(&book[which].1, &mut rng);
        let name = book[which].0.clone();
        book[which].1 = data;
        let zipped = rezip(&book);
        let start = std::time::Instant::now();
        let r = std::panic::catch_unwind(|| read_book(&zipped));
        if r.is_err() {
            bad.push(format!("xlsx-part: PANIC case={i} part={name}: {what}"));
        } else if start.elapsed().as_secs() >= 5 {
            bad.push(format!(
                "xlsx-part: SLOW {:?} case={i} part={name}: {what}",
                start.elapsed()
            ));
        }
    }
    report(bad);
}
