//! A slide that holds the numbers of one chart from a saved dashboard. The numbers are copied, so the
//! slide never changes when the dashboard or its table does.

use kh_dash::{ChartKind, ChartResult, Evaluation};
use kh_slides::{
    Command, Layout, MAX_CELL_CHARS, MAX_TABLE_COLS, MAX_TABLE_ROWS, MAX_TITLE_CHARS, Slide,
};
use kh_store::{FileId, ProjectId};
use serde::Serialize;

use super::{DeckState, with_deck};
use crate::dashboards::{dash_close, dash_open_saved_read_only, dash_refresh};
use crate::error::{AppError, AppResult};
use crate::shell::Shell;

/// Decimals kept when a number is written into a cell.
const DECIMALS: i32 = 2;
const CATEGORY_HEADER: &str = "Group";
const SCATTER_HEADERS: [&str; 2] = ["Across", "Up"];
const CUT_NOTICE: &str =
    "The table was cut to fit the slide. The chart has more numbers than a slide can hold.";

/// One chart of a saved dashboard that can be put on a slide.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartChoice {
    /// Position of the chart in the dashboard, counting from 0.
    pub index: usize,
    /// The chart title, or a plain name when it has none.
    pub title: String,
    /// False when the chart has no numbers, for example because a column is missing.
    pub usable: bool,
}

/// A deck after a chart slide was added.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartAdded {
    /// The deck, with the new slide chosen by the caller.
    pub state: DeckState,
    /// Plain words, set only when the table was cut to fit.
    pub notice: Option<String>,
}

fn number(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let scale = 10f64.powi(DECIMALS);
    let rounded = (value * scale).round() / scale;
    format!("{rounded}")
}

fn clip(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn usable(chart: &ChartResult) -> bool {
    chart.blocked.is_none()
        && if chart.kind == ChartKind::Scatter {
            chart.series.iter().any(|s| !s.points.is_empty())
        } else {
            !chart.categories.is_empty() && !chart.series.is_empty()
        }
}

/// The chart as rows of text, header first, and the number of rows and columns that did not fit.
fn rows_of(chart: &ChartResult) -> Vec<Vec<String>> {
    if chart.kind == ChartKind::Scatter {
        let mut rows = vec![SCATTER_HEADERS.map(str::to_owned).to_vec()];
        rows.extend(
            chart
                .series
                .iter()
                .flat_map(|s| s.points.iter())
                .take(MAX_TABLE_ROWS)
                .map(|p| vec![number(p[0]), number(p[1])]),
        );
        return rows;
    }
    let mut header = vec![CATEGORY_HEADER.to_owned()];
    header.extend(chart.series.iter().map(|s| s.name.clone()));
    let mut rows = vec![header];
    for (i, category) in chart.categories.iter().enumerate() {
        let mut row = vec![category.label.clone()];
        row.extend(chart.series.iter().map(|s| {
            s.values
                .get(i)
                .copied()
                .flatten()
                .map(number)
                .unwrap_or_default()
        }));
        rows.push(row);
    }
    rows
}

/// Cuts the rows to the slide table limits. Returns true when anything was dropped or shortened.
fn fit(rows: &mut Vec<Vec<String>>) -> bool {
    let mut cut = rows.len() > MAX_TABLE_ROWS;
    rows.truncate(MAX_TABLE_ROWS);
    for row in rows.iter_mut() {
        cut |= row.len() > MAX_TABLE_COLS;
        row.truncate(MAX_TABLE_COLS);
        for cell in row.iter_mut() {
            if cell.chars().count() > MAX_CELL_CHARS {
                cut = true;
                *cell = clip(cell, MAX_CELL_CHARS);
            }
        }
    }
    cut
}

/// The numbers of every chart in a saved dashboard, worked out from its table as it is now.
fn evaluated(shell: &Shell, project: &ProjectId, file: &FileId) -> AppResult<(String, Evaluation)> {
    // Read only: a slide copies the saved dashboard and leaves any unsaved work on it alone.
    let session = dash_open_saved_read_only(shell, project, file)?;
    let id = session.session_id.clone();
    let result = dash_refresh(shell, &id);
    let _ = dash_close(shell, &id);
    Ok((session.state.dashboard.name, result?))
}

/// The charts of a saved dashboard, so a person can pick one.
pub fn slides_dashboard_charts(
    shell: &Shell,
    project: &ProjectId,
    file: &FileId,
) -> AppResult<Vec<ChartChoice>> {
    let (_, evaluation) = evaluated(shell, project, file)?;
    Ok(evaluation
        .charts
        .iter()
        .enumerate()
        .map(|(index, chart)| ChartChoice {
            index,
            title: if chart.title.trim().is_empty() {
                format!("Chart {}", index + 1)
            } else {
                chart.title.clone()
            },
            usable: usable(chart),
        })
        .collect())
}

/// Adds a table slide after slide `after` holding a copy of one chart's numbers.
pub fn slides_add_chart(
    shell: &Shell,
    session: &str,
    project: &ProjectId,
    file: &FileId,
    chart: usize,
    after: usize,
) -> AppResult<ChartAdded> {
    let (dashboard, evaluation) = evaluated(shell, project, file)?;
    let chart = evaluation
        .charts
        .get(chart)
        .ok_or_else(AppError::not_found)?;
    if !usable(chart) {
        return Err(AppError::new(
            "chart-empty",
            "That chart has no numbers to show. Open the dashboard to see why.",
        ));
    }
    let mut table = rows_of(chart);
    let cut = fit(&mut table);
    let title = if chart.title.trim().is_empty() {
        dashboard
    } else {
        chart.title.clone()
    };
    let slide = Slide {
        layout: Layout::Table,
        title: clip(&title, MAX_TITLE_CHARS),
        table,
        ..Slide::default()
    };
    let state = with_deck(shell, session, |s| {
        let index = Some(after.saturating_add(1));
        s.editor
            .apply(Command::InsertSlide { index, slide })
            .map_err(super::deck_failure)?;
        Ok(s.changed())
    })?;
    Ok(ChartAdded {
        state,
        notice: cut.then(|| CUT_NOTICE.to_owned()),
    })
}
