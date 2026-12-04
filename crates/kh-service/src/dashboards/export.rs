//! Save as Excel: a new workbook with a summary sheet, one sheet per chart and a native chart where the
//! writer can draw the kind. The sheets hold the numbers as the screen shows them, with the same notes
//! in plain words. Text is always written as text, so a cell that starts with `=` never becomes a formula.

use kh_dash::{
    Aggregate, Chart, ChartKind as DashKind, ChartResult, Dashboard, Evaluation, GroupBy, Problems,
    Role, Skipped, TileResult,
};
use kh_formats::{
    ChartKind, MAX_SERIES, MAX_SHEET_NAME_CHARS, WriteBook, WriteCell, WriteChart, WriteSheet,
    write_xlsx,
};

use crate::error::{AppError, AppResult};

const SUMMARY_SHEET: &str = "Summary";
/// Names Excel keeps for itself.
const RESERVED_SHEET: &str = "History";
/// Most data rows the writer draws in one chart.
const MAX_CHART_ROWS: usize = 2_000;
const SUMMARY_WIDTHS: [f64; 4] = [30.0, 16.0, 26.0, 60.0];

/// Builds the workbook bytes. `source` is the table's file name, `sheet` the sheet read from it.
pub(super) fn build(
    dashboard: &Dashboard,
    evaluation: &Evaluation,
    source: &str,
    sheet: Option<&str>,
) -> AppResult<Vec<u8>> {
    let mut used = vec![SUMMARY_SHEET.to_lowercase()];
    let mut sheets = vec![summary_sheet(dashboard, evaluation, source, sheet)];
    let mut charts = Vec::new();
    for (n, (def, result)) in dashboard.charts.iter().zip(&evaluation.charts).enumerate() {
        let name = unique_sheet_name(&result.title, n + 1, &mut used);
        let (sheet, chart) = chart_sheet(def, result, name, sheets.len());
        sheets.push(sheet);
        charts.extend(chart);
    }
    write_xlsx(&WriteBook { sheets, charts })
        .map_err(|e| AppError::new("io", format!("The Excel file could not be made: {e}.")))
}

fn unique_sheet_name(title: &str, number: usize, used: &mut Vec<String>) -> String {
    let plain: String = title
        .chars()
        .filter(|c| !c.is_control() && !"[]:*?/\\\u{fffe}\u{ffff}".contains(*c))
        .take(MAX_SHEET_NAME_CHARS)
        .collect();
    // Trimmed after the cut, so a shortened name cannot end in a quote mark.
    let plain = plain.trim().trim_matches('\'').trim();
    let base: String = if plain.is_empty() || plain.eq_ignore_ascii_case(RESERVED_SHEET) {
        format!("Chart {number}")
    } else {
        plain.to_owned()
    };
    let mut candidate = base.clone();
    let mut n = 1;
    while used.contains(&candidate.to_lowercase()) {
        n += 1;
        let suffix = format!(" {n}");
        let keep = MAX_SHEET_NAME_CHARS - suffix.chars().count();
        candidate = format!("{}{suffix}", base.chars().take(keep).collect::<String>());
    }
    used.push(candidate.to_lowercase());
    candidate
}

fn text_row(cells: &[&str]) -> Vec<WriteCell> {
    cells.iter().map(|c| WriteCell::text(*c)).collect()
}

fn count_words(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn skipped_notes(skipped: &Skipped) -> Vec<String> {
    let mut notes = Vec::new();
    let mut add = |n: usize, one: &str, many: &str| {
        if n > 0 {
            notes.push(format!("{} skipped", count_words(n, one, many)));
        }
    };
    add(skipped.empty_cells, "empty cell", "empty cells");
    add(skipped.not_numbers, "non-number", "non-numbers");
    add(skipped.empty_dates, "empty date", "empty dates");
    add(
        skipped.unreadable_dates,
        "unreadable date",
        "unreadable dates",
    );
    add(
        skipped.ambiguous_dates,
        "date with unclear day and month order",
        "dates with unclear day and month order",
    );
    if skipped.decimal_commas > 0 {
        notes.push(format!(
            "{} may use a comma as a decimal point",
            count_words(skipped.decimal_commas, "number", "numbers")
        ));
    }
    notes
}

fn problem_note(problems: &Problems) -> String {
    let mut parts = Vec::new();
    if !problems.missing.is_empty() {
        parts.push(format!("missing column: {}", problems.missing.join(", ")));
    }
    if !problems.repeated.is_empty() {
        parts.push(format!(
            "column used more than once: {}",
            problems.repeated.join(", ")
        ));
    }
    format!("Not worked out ({})", parts.join("; "))
}

fn aggregate_name(a: Aggregate) -> &'static str {
    match a {
        Aggregate::Sum => "Sum",
        Aggregate::Count => "Count",
        Aggregate::Average => "Average",
        Aggregate::Smallest => "Smallest",
        Aggregate::Largest => "Largest",
        Aggregate::Middle => "Middle value",
    }
}

fn tile_note(tile: &TileResult) -> String {
    if let Some(problems) = &tile.blocked {
        return problem_note(problems);
    }
    let mut notes = skipped_notes(&tile.skipped);
    if tile.value.is_none() {
        notes.insert(0, "Nothing to work out".to_owned());
    }
    notes.join("; ")
}

fn summary_sheet(
    dashboard: &Dashboard,
    evaluation: &Evaluation,
    source: &str,
    sheet: Option<&str>,
) -> WriteSheet {
    let table = match sheet {
        Some(s) => format!("{source}, sheet {s}"),
        None => source.to_owned(),
    };
    let mut rows = vec![
        text_row(&["Dashboard", &dashboard.name]),
        text_row(&["Table", &table]),
        vec![
            WriteCell::text("Rows in the table"),
            WriteCell::number(evaluation.rows_in_source as f64),
        ],
        vec![
            WriteCell::text("Rows used after the filters"),
            WriteCell::number(evaluation.rows_matched as f64),
        ],
        Vec::new(),
        text_row(&["Number", "Value", "Calculation", "Notes"]),
    ];
    for tile in &evaluation.tiles {
        let calculation = match &tile.column {
            Some(c) => format!("{} of {c}", aggregate_name(tile.aggregate)),
            None => format!("{} of rows", aggregate_name(tile.aggregate)),
        };
        rows.push(vec![
            WriteCell::text(&tile.title),
            tile.value.map_or_else(WriteCell::empty, WriteCell::number),
            WriteCell::text(calculation),
            WriteCell::text(tile_note(tile)),
        ]);
    }
    if evaluation.tiles.is_empty() {
        rows.push(text_row(&["No number tiles on this dashboard"]));
    }
    WriteSheet {
        name: SUMMARY_SHEET.to_owned(),
        rows,
        widths: SUMMARY_WIDTHS.iter().map(|w| Some(*w)).collect(),
        freeze_header: false,
    }
}

fn kind_of(kind: DashKind) -> ChartKind {
    match kind {
        DashKind::Bar => ChartKind::Bar,
        DashKind::StackedBar => ChartKind::StackedBar,
        DashKind::Line => ChartKind::Line,
        DashKind::Area => ChartKind::Area,
        DashKind::Pie => ChartKind::Pie,
        DashKind::Donut => ChartKind::Donut,
        DashKind::Scatter => ChartKind::Scatter,
    }
}

fn role_label(label: &str, role: Role, dated: bool) -> String {
    match role {
        Role::Normal => label.to_owned(),
        Role::Empty => "(Empty)".to_owned(),
        Role::Other if dated => "Earlier".to_owned(),
        Role::Other => "Other".to_owned(),
    }
}

fn combined_notes(def: &Chart, result: &ChartResult, dated: bool) -> Vec<String> {
    let mut notes = Vec::new();
    if result.groups_combined > 0 {
        let target = if dated { "Earlier" } else { "Other" };
        notes.push(format!(
            "{} combined into one row called {target}",
            count_words(result.groups_combined, "smaller group", "smaller groups")
        ));
    }
    if result.series_combined > 0 {
        notes.push(format!(
            "{} combined into one column called Other",
            count_words(result.series_combined, "smaller series", "smaller series")
        ));
    }
    if result.negative_dropped > 0 {
        notes.push(format!(
            "{} left out of the {}",
            count_words(result.negative_dropped, "negative group", "negative groups"),
            if def.kind == DashKind::Donut {
                "ring"
            } else {
                "pie"
            }
        ));
    }
    if result.points_total > result.points_shown {
        notes.push(format!(
            "Showing {} of {} dots",
            result.points_shown, result.points_total
        ));
    }
    notes.extend(skipped_notes(&result.skipped));
    notes
}

/// The sheet for one chart, and the native chart over it when the writer can draw it.
fn chart_sheet(
    def: &Chart,
    result: &ChartResult,
    name: String,
    index: usize,
) -> (WriteSheet, Option<WriteChart>) {
    let mut sheet = WriteSheet {
        name,
        rows: Vec::new(),
        widths: Vec::new(),
        freeze_header: true,
    };
    if let Some(problems) = &result.blocked {
        sheet.rows.push(text_row(&[&result.title]));
        sheet
            .rows
            .push(vec![WriteCell::text(problem_note(problems))]);
        return (sheet, None);
    }
    let dated = def
        .group
        .as_ref()
        .is_some_and(|g| matches!(g.by, GroupBy::Month | GroupBy::Week));
    let scatter = def.kind == DashKind::Scatter;
    let (data_rows, series_cols) = if scatter {
        scatter_rows(def, result, &mut sheet)
    } else {
        grouped_rows(def, result, dated, &mut sheet)
    };
    let mut notes = combined_notes(def, result, dated);
    let mut chart = None;
    if data_rows == 0 {
        notes.push("There is nothing to show".to_owned());
    } else if data_rows > MAX_CHART_ROWS {
        notes.push(
            "There are too many rows for a chart here, so only the numbers are given".to_owned(),
        );
    } else if series_cols == 0 || (scatter && result.series.len() != 1) {
        notes.push("No chart is drawn for this one, only the numbers are given".to_owned());
    } else {
        if series_cols > MAX_SERIES {
            notes.push(format!("The chart draws the first {MAX_SERIES} columns"));
        }
        chart = Some(WriteChart {
            sheet: index,
            kind: kind_of(def.kind),
            title: Some(result.title.clone()),
            x_title: def
                .group
                .as_ref()
                .map(|g| g.column.clone())
                .or(def.x.clone()),
            y_title: def.y.clone(),
            label_col: 0,
            series_cols: (1..=series_cols.min(MAX_SERIES)).collect(),
            header_row: Some(0),
            first_row: 1,
            last_row: data_rows,
        });
    }
    if !notes.is_empty() {
        sheet.rows.push(Vec::new());
        sheet.rows.push(text_row(&["Notes"]));
        for note in notes {
            sheet.rows.push(vec![WriteCell::text(note)]);
        }
    }
    (sheet, chart)
}

/// Header and one row per group. Returns the data rows and the value columns written.
fn grouped_rows(
    def: &Chart,
    result: &ChartResult,
    dated: bool,
    sheet: &mut WriteSheet,
) -> (usize, usize) {
    let across = def
        .group
        .as_ref()
        .map_or("Group", |g| g.column.as_str())
        .to_owned();
    let mut header = vec![WriteCell::text(across)];
    for s in &result.series {
        header.push(WriteCell::text(role_label(&s.name, s.role, false)));
    }
    sheet.rows.push(header);
    for (i, cat) in result.categories.iter().enumerate() {
        let mut row = vec![WriteCell::text(role_label(&cat.label, cat.role, dated))];
        for s in &result.series {
            row.push(
                s.values
                    .get(i)
                    .copied()
                    .flatten()
                    .map_or_else(WriteCell::empty, WriteCell::number),
            );
        }
        sheet.rows.push(row);
    }
    (result.categories.len(), result.series.len())
}

fn scatter_rows(def: &Chart, result: &ChartResult, sheet: &mut WriteSheet) -> (usize, usize) {
    let x = def.x.as_deref().unwrap_or("Across");
    let y = def.y.as_deref().unwrap_or("Up");
    sheet.rows.push(text_row(&[x, y]));
    let mut count = 0;
    for series in &result.series {
        for [a, b] in &series.points {
            sheet
                .rows
                .push(vec![WriteCell::number(*a), WriteCell::number(*b)]);
            count += 1;
        }
    }
    (count, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_names_stay_ones_excel_accepts() {
        let long = format!("{}' tail", "a".repeat(MAX_SHEET_NAME_CHARS - 1));
        for title in [
            "\u{fffe}x\u{ffff}",
            "'quoted'",
            "History",
            "a/b:c",
            long.as_str(),
        ] {
            let name = unique_sheet_name(title, 1, &mut Vec::new());
            assert!(!name.contains(['\u{fffe}', '\u{ffff}', '/', ':']), "{name}");
            assert!(!name.starts_with('\'') && !name.ends_with('\''), "{name}");
            assert!(name != RESERVED_SHEET && name.chars().count() <= MAX_SHEET_NAME_CHARS);
        }
    }
}
