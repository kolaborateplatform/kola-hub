//! What a writer needs to save the workbook.

use kh_calc::Value;

use crate::error::{MAX_FILLED_CELLS, SheetsError};
use crate::model::{ColumnWidth, Content, ExportCell, ExportValue, NumberFormat, SheetExport};
use crate::workbook::Workbook;

fn export_value(v: &Value) -> ExportValue {
    match v {
        Value::Empty => ExportValue::Empty,
        Value::Num(n) => ExportValue::Number(*n),
        Value::Text(t) => ExportValue::Text(t.clone()),
        Value::Bool(b) => ExportValue::Bool(*b),
        Value::Err(e) => ExportValue::Error(e.to_string()),
    }
}

impl Workbook {
    /// Every sheet with its cells, formulas as text next to their values, formats, column widths
    /// and frozen rows, for the Excel writer. A formula this engine cannot calculate comes back
    /// exactly as it was read, with the value the file saved for it.
    pub fn export(&self) -> Vec<SheetExport> {
        self.sheets
            .iter()
            .map(|s| {
                let mut cells: Vec<ExportCell> = s
                    .cells
                    .iter()
                    .map(|(&(col, row), c)| ExportCell {
                        col,
                        row,
                        formula: match &c.content {
                            Content::Formula(f) => Some(f.text.clone()),
                            Content::Literal => None,
                        },
                        value: export_value(&c.value),
                        format: c
                            .format
                            .as_deref()
                            .cloned()
                            .unwrap_or(NumberFormat::General),
                    })
                    .collect();
                cells.sort_unstable_by_key(|c| (c.row, c.col));
                SheetExport {
                    name: s.name.clone(),
                    cells,
                    column_widths: s
                        .widths
                        .iter()
                        .map(|(&col, &width)| ColumnWidth { col, width })
                        .collect(),
                    frozen_rows: s.frozen_rows,
                    charts: s.charts.clone(),
                }
            })
            .collect()
    }

    /// The sheet as rows of plain text for a CSV file: values as calculated, no number formats.
    /// Refused if the sheet is spread so widely that the rows would hold mostly nothing.
    pub fn csv_rows(&self, sheet: usize) -> Result<Vec<Vec<String>>, SheetsError> {
        self.sheet_ok(sheet)?;
        let s = &self.sheets[sheet];
        let (cols, rows) = (s.used_cols as usize, s.used_rows as usize);
        if cols.saturating_mul(rows) > MAX_FILLED_CELLS * 4 {
            return Err(SheetsError::TooManyCells);
        }
        let mut out = vec![vec![String::new(); cols]; rows];
        for (&(col, row), cell) in &s.cells {
            out[row as usize][col as usize] = cell.value.to_string();
        }
        Ok(out)
    }
}
