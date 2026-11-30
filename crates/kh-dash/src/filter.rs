//! Filters: which rows take part.

use std::collections::HashSet;

use crate::definition::Test;
use crate::result::FilterResult;
use crate::values::{Cell, classify, parse_iso_date};
use kh_core::Table;

/// A filter ready to judge cells, with its text pre-lowered.
pub(crate) struct Compiled<'a> {
    pub column: usize,
    test: &'a Test,
    needle: String,
    any_of: HashSet<&'a str>,
}

enum Verdict {
    Keep,
    Drop,
    Empty,
    Unreadable,
}

impl<'a> Compiled<'a> {
    pub(crate) fn new(column: usize, test: &'a Test) -> Self {
        let needle = match test {
            Test::Contains { text } => text.to_lowercase(),
            _ => String::new(),
        };
        let any_of = match test {
            Test::OneOf { values } => values.iter().map(String::as_str).collect(),
            _ => HashSet::new(),
        };
        Self {
            column,
            test,
            needle,
            any_of,
        }
    }

    fn judge(&self, cell: &str) -> Verdict {
        let keep = |b: bool| if b { Verdict::Keep } else { Verdict::Drop };
        let number = |f: &dyn Fn(f64) -> bool| match classify(cell) {
            Cell::Number(n) => keep(f(n)),
            Cell::Empty => Verdict::Empty,
            Cell::Text => Verdict::Unreadable,
        };
        match self.test {
            Test::Equals { value } => keep(cell == value),
            Test::NotEquals { value } => keep(cell != value),
            Test::OneOf { .. } => keep(self.any_of.contains(cell)),
            Test::Contains { .. } => keep(cell.to_lowercase().contains(&self.needle)),
            Test::AtLeast { value } => number(&|n| n >= *value),
            Test::AtMost { value } => number(&|n| n <= *value),
            Test::Between { min, max } => number(&|n| n >= *min && n <= *max),
            Test::DateBetween { from, to } => {
                if cell.trim().is_empty() {
                    return Verdict::Empty;
                }
                if parse_iso_date(cell).is_none() {
                    return Verdict::Unreadable;
                }
                // A real date in this shape sorts as text in date order.
                keep(
                    from.as_deref().is_none_or(|f| cell >= f)
                        && to.as_deref().is_none_or(|t| cell <= t),
                )
            }
        }
    }

    /// Keeps the rows that pass, and counts the ones it could not judge.
    pub(crate) fn apply(&self, table: &Table, rows: &mut Vec<usize>) -> FilterResult {
        let mut result = FilterResult::default();
        rows.retain(
            |&r| match self.judge(table.cell(r, self.column).unwrap_or("")) {
                Verdict::Keep => true,
                Verdict::Drop => false,
                Verdict::Empty => {
                    result.empty += 1;
                    false
                }
                Verdict::Unreadable => {
                    result.unreadable += 1;
                    false
                }
            },
        );
        result
    }
}
