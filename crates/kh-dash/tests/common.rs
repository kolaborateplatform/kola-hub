//! Shared invented data. Totals are worked out by hand in the comments of each test.
#![allow(dead_code, missing_docs)]

use kh_core::{Table, TableBuilder};

/// Twelve invented sales rows. Amount total of the numbers is 985.5 (10 numbers, 1 empty, 1 word).
pub const SALES: &str = "\
2026-01-05,Kisenyi,Beans,100
2026-01-20,Owino,Beans,50
2026-01-31,Kisenyi,Maize,200.5
2026-02-01,Owino,Maize,75
2026-02-14,Kisenyi,Beans,125
2026-02-28,Owino,Beans,
2026-03-02,Kisenyi,Maize,abc
2026-03-15,Owino,Maize,300
not a date,Kisenyi,Beans,10
2026-03-16,,Beans,40
2026-12-31,Owino,Maize,25
2027-01-01,Kisenyi,Beans,60";

pub fn table(names: &[&str], body: &str) -> Table {
    let mut b = TableBuilder::new(names).expect("names");
    for line in body.lines() {
        let cells: Vec<&str> = line.split(',').collect();
        b.push_row(&cells).expect("row");
    }
    b.finish()
}

pub fn sales() -> Table {
    table(&["date", "market", "product", "amount"], SALES)
}
