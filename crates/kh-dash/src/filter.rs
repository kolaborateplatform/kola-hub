//! Filters: which rows take part.

use std::collections::HashSet;

use crate::definition::Test;
use crate::eval::Cols;
use crate::result::FilterResult;
use crate::values::{Cell, DateReader, Read, classify};
use kh_core::Table;

/// A filter ready to judge cells, with its text pre-lowered.
pub(crate) struct Compiled<'a> {
    pub column: usize,
    test: &'a Test,
    needle: String,
    any_of: HashSet<&'a str>,
    dates: Option<DateReader>,
}

enum Verdict {
    Keep,
    Drop,
    Empty,
    Unreadable,
    Ambiguous,
}

impl<'a> Compiled<'a> {
    pub(crate) fn new(column: usize, test: &'a Test, cols: &Cols) -> Self {
        let needle = match test {
            Test::Contains { text } => text.to_lowercase(),
            _ => String::new(),
        };
        let any_of = match test {
            Test::OneOf { values } => values.iter().map(String::as_str).collect(),
            _ => HashSet::new(),
        };
        let dates = matches!(test, Test::DateBetween { .. }).then(|| cols.date_reader(column));
        Self {
            column,
            test,
            needle,
            any_of,
            dates,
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
                let Some(dates) = &self.dates else {
                    return Verdict::Unreadable;
                };
                let d = match dates.read(cell) {
                    Read::Date(d) => d,
                    Read::Empty => return Verdict::Empty,
                    Read::Ambiguous => return Verdict::Ambiguous,
                    Read::Unreadable => return Verdict::Unreadable,
                };
                // A real date written as `YYYY-MM-DD` sorts as text in date order.
                let day = format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
                keep(
                    from.as_deref().is_none_or(|f| day.as_str() >= f)
                        && to.as_deref().is_none_or(|t| day.as_str() <= t),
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
                Verdict::Ambiguous => {
                    result.ambiguous += 1;
                    false
                }
            },
        );
        result
    }
}
