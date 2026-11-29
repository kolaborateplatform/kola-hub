//! Running totals for one group or tile.

use crate::definition::Aggregate;
use crate::values::Cell;

/// Collects cells one at a time. Sums use compensated addition so a long column of cents does not
/// drift.
#[derive(Debug, Clone)]
pub(crate) struct Acc {
    /// Rows added.
    pub rows: usize,
    /// Rows whose cell was not empty.
    pub filled: usize,
    /// Rows whose cell was a number.
    pub numbers: usize,
    sum: f64,
    comp: f64,
    min: f64,
    max: f64,
    values: Vec<f64>,
    keep_values: bool,
}

impl Acc {
    pub(crate) fn new(aggregate: Aggregate) -> Self {
        Self {
            rows: 0,
            filled: 0,
            numbers: 0,
            sum: 0.0,
            comp: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            values: Vec::new(),
            keep_values: aggregate == Aggregate::Middle,
        }
    }

    fn add_to_sum(&mut self, x: f64) {
        let t = self.sum + x;
        self.comp += if self.sum.abs() >= x.abs() {
            (self.sum - t) + x
        } else {
            (x - t) + self.sum
        };
        self.sum = t;
    }

    pub(crate) fn add(&mut self, cell: Cell) {
        self.rows += 1;
        match cell {
            Cell::Empty => {}
            Cell::Text => self.filled += 1,
            Cell::Number(n) => {
                self.filled += 1;
                self.numbers += 1;
                self.add_to_sum(n);
                self.min = self.min.min(n);
                self.max = self.max.max(n);
                if self.keep_values {
                    self.values.push(n);
                }
            }
        }
    }

    pub(crate) fn merge(&mut self, other: Acc) {
        self.rows += other.rows;
        self.filled += other.filled;
        self.numbers += other.numbers;
        self.add_to_sum(other.sum);
        self.add_to_sum(other.comp);
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
        self.values.extend(other.values);
    }

    /// The answer. A count always has one. Everything else is `None` when no number was seen, and
    /// when the result is too large to hold.
    pub(crate) fn value(&mut self, aggregate: Aggregate, has_column: bool) -> Option<f64> {
        let n = self.numbers;
        let out = match aggregate {
            Aggregate::Count => Some(if has_column { self.filled } else { self.rows } as f64),
            _ if n == 0 => None,
            Aggregate::Sum => Some(self.sum + self.comp),
            Aggregate::Average => Some((self.sum + self.comp) / n as f64),
            Aggregate::Smallest => Some(self.min),
            Aggregate::Largest => Some(self.max),
            Aggregate::Middle => {
                self.values.sort_unstable_by(f64::total_cmp);
                let mid = n / 2;
                if n % 2 == 1 {
                    self.values.get(mid).copied()
                } else {
                    let (a, b) = (self.values.get(mid - 1)?, self.values.get(mid)?);
                    // Halve first: a + b overflows for two huge values of either sign.
                    Some(a / 2.0 + b / 2.0)
                }
            }
        };
        out.filter(|v| v.is_finite())
    }
}
