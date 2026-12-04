//! Charts built from a selection of cells on a sheet.
//!
//! A chart stores only its kind, cell range, heading flag and optional title. Its labels and
//! numbers are always read live from the current cell values, so edits and formula recalculations
//! update the chart immediately.

use kh_calc::Value;
use serde::{Deserialize, Serialize};

use crate::error::SheetsError;
use crate::format::display;
use crate::history::Edit;
use crate::journal::Entry;
use crate::model::{Cell, Range, SheetData};
use crate::workbook::{Workbook, check_cell};

/// Most charts one sheet may hold.
pub const MAX_CHARTS_PER_SHEET: usize = 20;
/// Most value columns one chart draws (matches the five brand shades).
pub const MAX_CHART_SERIES: usize = 5;
/// Most data rows one chart reads (matches the Excel chart writer).
pub const MAX_CHART_POINTS: usize = 2_000;
/// Longest chart title, in characters.
const MAX_CHART_TITLE_CHARS: usize = 200;

/// The kind of chart drawn from a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SheetChartKind {
    /// Upright bars.
    Bar,
    /// Bars piled on one another.
    StackedBar,
    /// Lines with points.
    Line,
    /// Filled areas.
    Area,
    /// A pie of one column of values.
    Pie,
    /// A ring of one column of values.
    Donut,
    /// Points placed by a number on each axis.
    Scatter,
}

/// A chart attached to one sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetChart {
    /// Stable id within this workbook.
    pub id: u64,
    /// The kind of chart.
    pub kind: SheetChartKind,
    /// Normalized inclusive cell range on the sheet.
    pub range: Range,
    /// True when the first row of `range` holds headings.
    pub header: bool,
    /// Optional title above the chart.
    pub title: String,
}

/// One column of values read for a chart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetChartSeries {
    /// Column heading, or `Series 1`, `Series 2`, ...
    pub name: String,
    /// Numbers for bar, stacked bar, line, area, pie and donut charts. Empty for scatter.
    pub values: Vec<Option<f64>>,
    /// `[x, y]` pairs for scatter charts. Empty for other kinds.
    pub points: Vec<[f64; 2]>,
}

/// A chart evaluated against the sheet's current cells, ready for the screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetChartData {
    /// Chart id.
    pub id: u64,
    /// Chart kind.
    pub kind: SheetChartKind,
    /// Cell range on the sheet.
    pub range: Range,
    /// True when the first row of `range` holds headings.
    pub header: bool,
    /// Title shown above the chart.
    pub title: String,
    /// Heading of the left (label / X) column, if `header` is true and non-empty.
    pub x_label: Option<String>,
    /// Heading of the value column when there is a single series, if `header` is true.
    pub y_label: Option<String>,
    /// Row labels from the leftmost column (empty for scatter charts).
    pub categories: Vec<String>,
    /// Up to [`MAX_CHART_SERIES`] value series (1 for pie and donut).
    pub series: Vec<SheetChartSeries>,
    /// Extra value columns in the selection that were left out beyond the limit.
    pub truncated_series: usize,
    /// Non-empty cells in numeric columns that were not numbers and were skipped.
    pub skipped_non_numbers: usize,
    /// Plain-language reason if the chart currently has nothing to draw.
    pub error: Option<String>,
}

fn cell_label(cell: Option<&Cell>) -> String {
    let Some(cell) = cell else {
        return String::new();
    };
    display(&cell.value, cell.format.as_deref())
}

fn cell_number(cell: Option<&Cell>) -> Option<f64> {
    match cell?.value {
        Value::Num(n) if n.is_finite() => Some(n),
        _ => None,
    }
}

fn is_non_empty(cell: Option<&Cell>) -> bool {
    cell.is_some_and(|c| !matches!(c.value, Value::Empty))
}

/// Reads a chart's live data from `sheet`.
pub(crate) fn evaluate_chart(sheet: &SheetData, chart: &SheetChart) -> SheetChartData {
    let r = chart.range.norm();
    let label_col = r.col0;
    let total_value_cols = r.col1.saturating_sub(r.col0) as usize;
    let max_series = match chart.kind {
        SheetChartKind::Pie | SheetChartKind::Donut => 1,
        _ => MAX_CHART_SERIES,
    };
    let used_value_cols = total_value_cols.min(max_series);
    let truncated_series = total_value_cols.saturating_sub(used_value_cols);

    let first_data_row = if chart.header {
        r.row0.saturating_add(1)
    } else {
        r.row0
    };
    let header_at = |col: u32| -> Option<String> {
        if !chart.header {
            return None;
        }
        let text = cell_label(sheet.cells.get(&(col, r.row0)));
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    };

    let x_label = header_at(label_col);
    let y_label = if used_value_cols == 1 {
        header_at(label_col + 1)
    } else {
        None
    };

    if used_value_cols == 0 || first_data_row > r.row1 {
        return SheetChartData {
            id: chart.id,
            kind: chart.kind,
            range: r,
            header: chart.header,
            title: chart.title.clone(),
            x_label,
            y_label,
            categories: Vec::new(),
            series: Vec::new(),
            truncated_series,
            skipped_non_numbers: 0,
            error: Some(
                "Select at least two columns and one row of values to draw a chart.".to_owned(),
            ),
        };
    }

    let mut skipped_non_numbers = 0usize;
    let mut series = Vec::with_capacity(used_value_cols);

    if chart.kind == SheetChartKind::Scatter {
        for idx in 0..used_value_cols {
            let col = label_col + 1 + idx as u32;
            let name = header_at(col).unwrap_or_else(|| format!("Series {}", idx + 1));
            let mut points = Vec::new();
            for row in first_data_row..=r.row1 {
                let x_cell = sheet.cells.get(&(label_col, row));
                let y_cell = sheet.cells.get(&(col, row));
                match (cell_number(x_cell), cell_number(y_cell)) {
                    (Some(x), Some(y)) => points.push([x, y]),
                    _ => {
                        if is_non_empty(x_cell) || is_non_empty(y_cell) {
                            skipped_non_numbers += 1;
                        }
                    }
                }
            }
            series.push(SheetChartSeries {
                name,
                values: Vec::new(),
                points,
            });
        }
        let has_points = series.iter().any(|s| !s.points.is_empty());
        return SheetChartData {
            id: chart.id,
            kind: chart.kind,
            range: r,
            header: chart.header,
            title: chart.title.clone(),
            x_label,
            y_label,
            categories: Vec::new(),
            series,
            truncated_series,
            skipped_non_numbers,
            error: (!has_points).then(|| {
                "A scatter chart needs numbers in both the left column and a value column."
                    .to_owned()
            }),
        };
    }

    let row_count = (r.row1 - first_data_row + 1) as usize;
    let mut categories = Vec::with_capacity(row_count);
    for row in first_data_row..=r.row1 {
        categories.push(cell_label(sheet.cells.get(&(label_col, row))));
    }

    let mut has_any_number = false;
    for idx in 0..used_value_cols {
        let col = label_col + 1 + idx as u32;
        let name = header_at(col).unwrap_or_else(|| format!("Series {}", idx + 1));
        let mut values = Vec::with_capacity(row_count);
        for row in first_data_row..=r.row1 {
            let cell = sheet.cells.get(&(col, row));
            let num = cell_number(cell);
            if num.is_some() {
                has_any_number = true;
            } else if is_non_empty(cell) {
                skipped_non_numbers += 1;
            }
            values.push(num);
        }
        series.push(SheetChartSeries {
            name,
            values,
            points: Vec::new(),
        });
    }

    let error = if !has_any_number {
        Some("The selected value columns hold no numbers.".to_owned())
    } else if matches!(chart.kind, SheetChartKind::Pie | SheetChartKind::Donut)
        && !series[0].values.iter().any(|v| v.is_some_and(|n| n > 0.0))
    {
        Some("A pie or donut chart needs at least one positive number.".to_owned())
    } else {
        None
    };

    SheetChartData {
        id: chart.id,
        kind: chart.kind,
        range: r,
        header: chart.header,
        title: chart.title.clone(),
        x_label,
        y_label,
        categories,
        series,
        truncated_series,
        skipped_non_numbers,
        error,
    }
}

impl Workbook {
    /// How many charts are attached to `sheet`.
    pub fn sheet_chart_count(&self, sheet: usize) -> usize {
        self.sheets.get(sheet).map_or(0, |s| s.charts.len())
    }

    /// Evaluates every chart on `sheet` against the current cell values.
    pub fn sheet_charts(&self, sheet: usize) -> Result<Vec<SheetChartData>, SheetsError> {
        self.sheet_ok(sheet)?;
        let data = &self.sheets[sheet];
        Ok(data
            .charts
            .iter()
            .map(|c| evaluate_chart(data, c))
            .collect())
    }

    /// Adds a chart built from `range` on `sheet`. Undoable and journaled.
    pub fn add_chart(
        &mut self,
        sheet: usize,
        kind: SheetChartKind,
        range: Range,
        header: bool,
        title: &str,
    ) -> Result<u64, SheetsError> {
        let range = range.norm();
        self.validate_new_chart(sheet, kind, range, header, title)?;
        let id = self.next_chart_id;
        let entry = Entry::AddChart {
            sheet,
            id,
            kind,
            range,
            header,
            title: title.trim().to_owned(),
        };
        self.run(entry)?;
        Ok(id)
    }

    /// Removes one chart from `sheet`. Undoable and journaled.
    pub fn remove_chart(&mut self, sheet: usize, id: u64) -> Result<(), SheetsError> {
        self.run(Entry::RemoveChart { sheet, id })
    }

    fn validate_new_chart(
        &self,
        sheet: usize,
        kind: SheetChartKind,
        range: Range,
        header: bool,
        title: &str,
    ) -> Result<(), SheetsError> {
        self.sheet_ok(sheet)?;
        check_cell(range.col1, range.row1)?;
        if self.sheets[sheet].charts.len() >= MAX_CHARTS_PER_SHEET {
            return Err(SheetsError::BadChart(format!(
                "A sheet can hold up to {MAX_CHARTS_PER_SHEET} charts."
            )));
        }
        if title.trim().chars().count() > MAX_CHART_TITLE_CHARS {
            return Err(SheetsError::BadChart(format!(
                "Keep the chart title under {MAX_CHART_TITLE_CHARS} characters."
            )));
        }
        if range.col1 <= range.col0 {
            return Err(SheetsError::BadChart(
                "Select at least two columns: labels on the left and numbers to the right."
                    .to_owned(),
            ));
        }
        let first_row = if header {
            range.row0.saturating_add(1)
        } else {
            range.row0
        };
        if first_row > range.row1 {
            return Err(SheetsError::BadChart(if header {
                "Select a heading row and at least one row of values below it.".to_owned()
            } else {
                "Select at least one row of values.".to_owned()
            }));
        }
        let data_rows = (range.row1 - first_row + 1) as usize;
        if data_rows > MAX_CHART_POINTS {
            return Err(SheetsError::BadChart(format!(
                "Select at most {MAX_CHART_POINTS} rows of data for a chart."
            )));
        }
        let probe = SheetChart {
            id: 0,
            kind,
            range,
            header,
            title: title.trim().to_owned(),
        };
        let eval = evaluate_chart(&self.sheets[sheet], &probe);
        if let Some(reason) = eval.error {
            return Err(SheetsError::BadChart(reason));
        }
        Ok(())
    }

    pub(crate) fn exec_add_chart(
        &mut self,
        sheet: usize,
        id: u64,
        kind: SheetChartKind,
        range: Range,
        header: bool,
        title: &str,
    ) -> Result<(), SheetsError> {
        self.sheet_ok(sheet)?;
        let range = range.norm();
        check_cell(range.col1, range.row1)?;
        if self.sheets[sheet].charts.len() >= MAX_CHARTS_PER_SHEET {
            return Err(SheetsError::BadChart(format!(
                "A sheet can hold up to {MAX_CHARTS_PER_SHEET} charts."
            )));
        }
        let before = self.sheets[sheet].charts.clone();
        self.sheets[sheet].charts.push(SheetChart {
            id,
            kind,
            range,
            header,
            title: title.to_owned(),
        });
        self.next_chart_id = self.next_chart_id.max(id.saturating_add(1));
        self.history.push(Edit::Charts {
            sheet,
            charts: before,
        });
        Ok(())
    }

    pub(crate) fn exec_remove_chart(&mut self, sheet: usize, id: u64) -> Result<(), SheetsError> {
        self.sheet_ok(sheet)?;
        let Some(pos) = self.sheets[sheet].charts.iter().position(|c| c.id == id) else {
            return Err(SheetsError::BadChart(
                "That chart is no longer on this sheet.".to_owned(),
            ));
        };
        let before = self.sheets[sheet].charts.clone();
        self.sheets[sheet].charts.remove(pos);
        self.history.push(Edit::Charts {
            sheet,
            charts: before,
        });
        Ok(())
    }
}
