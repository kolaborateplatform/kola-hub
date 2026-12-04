//! Refreshing a dashboard from a table.

use crate::agg::Acc;
use crate::chart;
use crate::definition::{Aggregate, DashError, Dashboard, Tile};
use crate::filter::Compiled;
use crate::result::{Evaluation, FilterResult, Problems, Skipped, TileResult, push_new};
use crate::values::{Cell, CommaWatch, DateReader, classify};
use kh_core::Table;
use std::collections::HashMap;

/// Column lookup by name that notices names the table repeats.
pub(crate) struct Cols<'a> {
    table: &'a Table,
    index: HashMap<&'a str, Vec<usize>>,
}

impl<'a> Cols<'a> {
    fn new(table: &'a Table) -> Self {
        let mut index: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, name) in table.column_names().iter().enumerate() {
            index.entry(name.as_str()).or_default().push(i);
        }
        Self { table, index }
    }

    /// The column, or `None` after noting in `problems` why not.
    pub(crate) fn need(&self, name: &str, problems: &mut Problems) -> Option<usize> {
        match self.index.get(name).map(Vec::as_slice) {
            Some([one]) => Some(*one),
            Some(_) => {
                push_new(&mut problems.repeated, name);
                None
            }
            None => {
                push_new(&mut problems.missing, name);
                None
            }
        }
    }

    pub(crate) fn cell(&self, column: usize, row: usize) -> &str {
        self.table.cell(row, column).unwrap_or("")
    }

    /// A reader for a date column, with the day and month order taken from the whole column.
    pub(crate) fn date_reader(&self, column: usize) -> DateReader {
        DateReader::for_column((0..self.table.row_count()).map(|r| self.cell(column, r)))
    }

    /// Watches a number column for commas that may be decimal marks, judged over the whole column.
    pub(crate) fn comma_watch(&self, column: usize) -> CommaWatch {
        CommaWatch::for_column((0..self.table.row_count()).map(|r| self.cell(column, r)))
    }
}

/// Which of a dashboard's column names the table can give, without evaluating anything. Lets a
/// screen warn before it draws.
pub fn check_columns(dashboard: &Dashboard, table: &Table) -> Problems {
    let cols = Cols::new(table);
    let mut problems = Problems::default();
    let mut names: Vec<&str> = Vec::new();
    names.extend(dashboard.tiles.iter().filter_map(|t| t.column.as_deref()));
    names.extend(dashboard.filters.iter().map(|f| f.column.as_str()));
    for c in &dashboard.charts {
        names.extend(c.group.iter().map(|g| g.column.as_str()));
        names.extend(c.measure.iter().filter_map(|m| m.column.as_deref()));
        names.extend(c.stack.iter().chain(&c.x).chain(&c.y).map(String::as_str));
    }
    for n in names {
        cols.need(n, &mut problems);
    }
    problems
}

/// Works out every tile and chart of `dashboard` over `table`.
///
/// A column that is missing or repeated blocks only the items that use it, and is named in the
/// result. A filter on such a column blocks everything, because the numbers would be for the wrong
/// rows. The table is only read.
pub fn evaluate(dashboard: &Dashboard, table: &Table) -> Result<Evaluation, DashError> {
    dashboard.validate()?;
    let cols = Cols::new(table);
    let mut filter_problems = Problems::default();
    let compiled: Vec<Option<Compiled>> = dashboard
        .filters
        .iter()
        .map(|f| {
            cols.need(&f.column, &mut filter_problems)
                .map(|c| Compiled::new(c, &f.test, &cols))
        })
        .collect();
    let mut matched: Vec<usize> = Vec::new();
    let mut filters = vec![FilterResult::default(); dashboard.filters.len()];
    if filter_problems.is_empty() {
        matched = (0..table.row_count()).collect();
        for (slot, f) in filters.iter_mut().zip(compiled.iter().flatten()) {
            *slot = f.apply(table, &mut matched);
        }
    }
    let tiles: Vec<TileResult> = dashboard
        .tiles
        .iter()
        .map(|t| tile(t, &cols, &matched, &filter_problems))
        .collect();
    let charts: Vec<_> = dashboard
        .charts
        .iter()
        .map(|c| chart::build(c, &cols, &matched, &filter_problems))
        .collect();
    let mut all = filter_problems;
    let blocked = tiles
        .iter()
        .filter_map(|t| t.blocked.as_ref())
        .chain(charts.iter().filter_map(|c| c.blocked.as_ref()));
    for p in blocked {
        all.merge(p);
    }
    Ok(Evaluation {
        rows_in_source: table.row_count(),
        rows_matched: matched.len(),
        missing_columns: all.missing,
        repeated_columns: all.repeated,
        filters,
        tiles,
        charts,
    })
}

fn tile(t: &Tile, cols: &Cols, matched: &[usize], inherited: &Problems) -> TileResult {
    let mut problems = inherited.clone();
    let column = t
        .column
        .as_deref()
        .and_then(|n| cols.need(n, &mut problems));
    let mut out = TileResult {
        title: t.title.clone(),
        aggregate: t.aggregate,
        column: t.column.clone(),
        value: None,
        counted: 0,
        skipped: Skipped::default(),
        blocked: None,
    };
    if !problems.is_empty() {
        out.blocked = Some(problems);
        return out;
    }
    let mut acc = Acc::new(t.aggregate);
    let commas = column
        .filter(|_| t.aggregate != Aggregate::Count)
        .map(|c| cols.comma_watch(c));
    for &r in matched {
        let cell = column.map_or(Cell::Empty, |c| classify(cols.cell(c, r)));
        if let (Some(w), Some(c)) = (&commas, column) {
            out.skipped.decimal_commas += usize::from(w.doubts(cols.cell(c, r)));
        }
        if t.aggregate != Aggregate::Count {
            match cell {
                Cell::Empty => out.skipped.empty_cells += 1,
                Cell::Text => out.skipped.not_numbers += 1,
                Cell::Number(_) => {}
            }
        }
        acc.add(cell);
    }
    out.value = acc.value(t.aggregate, column.is_some());
    out.counted = match (t.aggregate, column) {
        (Aggregate::Count, None) => acc.rows,
        (Aggregate::Count, Some(_)) => acc.filled,
        _ => acc.numbers,
    };
    out
}
