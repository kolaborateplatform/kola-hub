//! A filter view: the rows of a sheet that match some tests, read without changing anything.
//!
//! Nothing here edits a cell, writes to the edit log, or reaches a saved file. It reads the sheet
//! as it is now each time it is asked.

use kh_calc::{MAX_COLUMNS, Value};
use serde::{Deserialize, Serialize};

use crate::error::SheetsError;
use crate::format::display;
use crate::model::{Cell, CellView};
use crate::workbook::{Workbook, view};

/// Most tests one filter view may use.
pub const MAX_FILTER_RULES: usize = 5;
/// Most rows one page of a filter view returns.
const MAX_PAGE_ROWS: usize = 500;
/// Most columns one page of a filter view returns.
const MAX_PAGE_COLUMNS: u32 = 256;
/// Longest text a test may look for.
const MAX_FILTER_TEXT: usize = 255;

/// What a cell has to be to stay in view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "test", rename_all = "camelCase")]
pub enum FilterTest {
    /// The shown text has these letters in it, capital or small.
    Contains {
        /// The text to look for.
        text: String,
    },
    /// The shown text is exactly this, capital or small.
    Equals {
        /// The text to match.
        text: String,
    },
    /// A number above this one. Text and blanks never match.
    Greater {
        /// The limit.
        number: f64,
    },
    /// A number below this one. Text and blanks never match.
    Less {
        /// The limit.
        number: f64,
    },
    /// Nothing in the cell.
    Blank,
    /// Something in the cell.
    NotBlank,
}

/// One test on one column. A row stays in view when it passes every test.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterRule {
    /// The column to look at.
    pub col: u32,
    /// What it has to be.
    pub test: FilterTest,
}

/// What to show of a filter view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterQuery {
    /// The first row is a heading: show it always, never filter it.
    pub header: bool,
    /// The tests. A row stays in view when it passes all of them.
    pub rules: Vec<FilterRule>,
    /// How many matching rows to skip.
    pub offset: usize,
    /// How many matching rows to return, up to 500.
    pub count: usize,
    /// First column to return.
    pub col0: u32,
    /// How many columns to return, up to 256.
    pub cols: u32,
}

/// One row that stayed in view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterRow {
    /// Its place in the sheet, counting from 0.
    pub row: u32,
    /// Its cells from the first column asked for.
    pub cells: Vec<CellView>,
}

/// A page of a filter view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterPage {
    /// First column in each row.
    pub col0: u32,
    /// How many rows pass, all pages together.
    pub matching: usize,
    /// How many rows were looked at.
    pub scanned: usize,
    /// Where this page starts among the matching rows.
    pub offset: usize,
    /// The heading row, when the first row is a heading.
    pub heading: Option<FilterRow>,
    /// The rows of this page.
    pub rows: Vec<FilterRow>,
}

fn passes(cell: Option<&Cell>, test: &FilterTest) -> bool {
    let value = cell.map_or(&Value::Empty, |c| &c.value);
    let shown = || cell.map_or(String::new(), |c| display(&c.value, c.format.as_deref()));
    match test {
        FilterTest::Contains { text } => shown().to_lowercase().contains(&text.to_lowercase()),
        FilterTest::Equals { text } => {
            let want = text.trim().to_lowercase();
            shown().trim().to_lowercase() == want || value.to_string().trim().to_lowercase() == want
        }
        FilterTest::Greater { number } => matches!(value, Value::Num(n) if n > number),
        FilterTest::Less { number } => matches!(value, Value::Num(n) if n < number),
        FilterTest::Blank => shown().trim().is_empty(),
        FilterTest::NotBlank => !shown().trim().is_empty(),
    }
}

impl Workbook {
    /// The rows of a sheet that pass every rule, `count` of them starting at the `offset`th. With
    /// `header` set, the first row is shown on its own and never filtered out. Changes nothing.
    pub fn filter_view(&self, sheet: usize, ask: &FilterQuery) -> Result<FilterPage, SheetsError> {
        self.sheet_ok(sheet)?;
        let FilterQuery {
            header,
            rules,
            offset,
            count,
            col0,
            cols,
        } = ask;
        let (header, offset, col0) = (*header, *offset, *col0);
        let bad_rule = |r: &FilterRule| {
            let long = matches!(&r.test, FilterTest::Contains { text } | FilterTest::Equals { text }
                if text.chars().count() > MAX_FILTER_TEXT);
            let nan = matches!(&r.test, FilterTest::Greater { number } | FilterTest::Less { number }
                if !number.is_finite());
            r.col >= MAX_COLUMNS || long || nan
        };
        if rules.len() > MAX_FILTER_RULES || rules.iter().any(bad_rule) {
            return Err(SheetsError::BadFilter);
        }
        let data = &self.sheets[sheet];
        let cols = (*cols)
            .min(MAX_PAGE_COLUMNS)
            .min(MAX_COLUMNS.saturating_sub(col0));
        let count = (*count).min(MAX_PAGE_ROWS);
        let row_of = |row: u32| FilterRow {
            row,
            cells: (col0..col0 + cols)
                .map(|c| view(data.cells.get(&(c, row))))
                .collect(),
        };
        let first = u32::from(header);
        let mut matching = 0;
        let mut rows = Vec::new();
        for row in first..data.used_rows {
            let keep = rules
                .iter()
                .all(|r| passes(data.cells.get(&(r.col, row)), &r.test));
            if !keep {
                continue;
            }
            if matching >= offset && rows.len() < count {
                rows.push(row_of(row));
            }
            matching += 1;
        }
        Ok(FilterPage {
            col0,
            matching,
            scanned: data.used_rows.saturating_sub(first) as usize,
            offset,
            heading: (header && data.used_rows > 0).then(|| row_of(0)),
            rows,
        })
    }
}
