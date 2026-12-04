//! What an evaluation hands to the screens.

use crate::definition::{Aggregate, ChartKind};
use serde::Serialize;

/// Columns a dashboard names that the table cannot give.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problems {
    /// Names the table does not have.
    pub missing: Vec<String>,
    /// Names the table has more than once, so there is no telling which is meant.
    pub repeated: Vec<String>,
}

impl Problems {
    /// True when nothing is wrong.
    pub fn is_empty(&self) -> bool {
        self.missing.is_empty() && self.repeated.is_empty()
    }

    pub(crate) fn merge(&mut self, other: &Problems) {
        for n in &other.missing {
            push_new(&mut self.missing, n);
        }
        for n in &other.repeated {
            push_new(&mut self.repeated, n);
        }
    }
}

pub(crate) fn push_new(list: &mut Vec<String>, name: &str) {
    if !list.iter().any(|n| n == name) {
        list.push(name.to_owned());
    }
}

/// Cells that took no part in a result, counted so nobody has to wonder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skipped {
    /// Empty cells in a number column.
    pub empty_cells: usize,
    /// Cells in a number column that are not numbers. Never counted as zero.
    pub not_numbers: usize,
    /// Empty cells in a date column used for grouping.
    pub empty_dates: usize,
    /// Cells in a date column that are not a real date. Never guessed.
    pub unreadable_dates: usize,
    /// Dates that fit day first and month first, with nothing in the column to say which.
    pub ambiguous_dates: usize,
    /// Cells in a number column whose comma may be a decimal mark, as in `12,50`. Left as read: a
    /// cell like `12,50` is not a number here, and `12,500` is twelve thousand five hundred. Counted
    /// so a person can check the column. Cells counted here may also be counted above.
    pub decimal_commas: usize,
}

/// What one filter dropped because it could not read the cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterResult {
    /// Rows with an empty cell that a number or date rule could not judge.
    pub empty: usize,
    /// Rows with a cell that is not a number or date, which a number or date rule could not judge.
    pub unreadable: usize,
    /// Rows whose date fits day first and month first, with nothing in the column to say which.
    pub ambiguous: usize,
}

/// The answer for one number tile.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TileResult {
    /// Title from the definition.
    pub title: String,
    /// How the column was boiled down.
    pub aggregate: Aggregate,
    /// Column from the definition.
    pub column: Option<String>,
    /// The number. `None` when there was nothing to work on, which is not the same as zero.
    pub value: Option<f64>,
    /// Numbers that went into it (rows or filled cells for a count).
    pub counted: usize,
    /// Cells left out.
    pub skipped: Skipped,
    /// Set when a column is missing or repeated. Then `value` is `None`.
    pub blocked: Option<Problems>,
}

/// What a group or series is, so the screen can name it in the person's language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// A real value from the table.
    Normal,
    /// Rows whose cell was empty.
    Empty,
    /// Groups combined because there were too many.
    Other,
}

/// One group on a chart's across axis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    /// Cell text, `YYYY-MM` or `YYYY-Www`. For other roles an English fallback.
    pub label: String,
    /// What it stands for.
    pub role: Role,
}

/// One set of values on a chart.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Series {
    /// Split value, or a plain name for single series charts.
    pub name: String,
    /// What it stands for.
    pub role: Role,
    /// One value per category. `None` means nothing to add up there.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<Option<f64>>,
    /// Scatter only: `[across, up]` pairs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 2]>,
}

/// The data for one chart, ready to draw.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartResult {
    /// Title from the definition.
    pub title: String,
    /// Kind from the definition.
    pub kind: ChartKind,
    /// Groups across the axis, in drawing order. Empty for scatter.
    pub categories: Vec<Category>,
    /// Values to draw.
    pub series: Vec<Series>,
    /// Groups folded into Other because of the cap.
    pub groups_combined: usize,
    /// Series folded into Other because of the cap.
    pub series_combined: usize,
    /// Scatter: dots in the table. Zero for other kinds.
    pub points_total: usize,
    /// Scatter: dots in `series`.
    pub points_shown: usize,
    /// Pie and donut: groups left out because their total was below zero.
    pub negative_dropped: usize,
    /// Cells left out.
    pub skipped: Skipped,
    /// Set when a column is missing or repeated. Then there is no data.
    pub blocked: Option<Problems>,
}

/// Everything a refresh produces.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluation {
    /// Rows in the table.
    pub rows_in_source: usize,
    /// Rows that passed every filter.
    pub rows_matched: usize,
    /// Every column the dashboard names that the table lacks.
    pub missing_columns: Vec<String>,
    /// Every column the dashboard names that the table has twice or more.
    pub repeated_columns: Vec<String>,
    /// One entry per filter, in order.
    pub filters: Vec<FilterResult>,
    /// One entry per tile, in order.
    pub tiles: Vec<TileResult>,
    /// One entry per chart, in order.
    pub charts: Vec<ChartResult>,
}
